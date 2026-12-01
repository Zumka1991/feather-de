use std::time::Instant;

use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
        GesturePinchUpdateEvent, GestureSwipeUpdateEvent, InputBackend, InputEvent, KeyState,
        KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    desktop::{find_popup_root_surface, PopupManager},
    input::{
        keyboard::{keysyms, FilterResult},
        pointer::{AxisFrame, ButtonEvent, CursorIcon, CursorImageStatus, MotionEvent},
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, SERIAL_COUNTER},
    wayland::compositor::get_parent,
};

use crate::{
    apps::BuiltinWindowKind,
    launchpad::LaunchpadHit,
    monitors::{Rect, Rotation},
    shell::{AppIcon, DockTarget, ShellClickAction},
    theme::{TITLEBAR_HEIGHT, TOP_BAR_HEIGHT},
    window::{Edges, ResizeAnchor, WindowBackend},
    DragOperation, DragSource, FeatherCompositor,
};

const BTN_LEFT: u32 = 0x110;
/// XKB keycode of Caps Lock (evdev 58)
const CAPS_KEYCODE: u32 = 58 + 8;
/// Holding Caps Lock this long turns on capitals, as on macOS; a shorter tap switches the language
pub const CAPS_HOLD_MS: u64 = 400;

/// A physical Caps Lock press while Caps Lock switches languages.
/// The keymap then keeps an ordinary Caps_Lock key; the compositor decides what a press means:
/// a tap switches the language, a hold (or any press while capitals are on) toggles Caps Lock.
/// So a stray Shift+Caps can no longer leave capitals on with Caps only switching languages.
pub struct CapsHold {
    /// Caps Lock was already toggled for this press; the release does nothing more
    done: bool,
    timer: Option<smithay::reexports::calloop::RegistrationToken>,
}
const BTN_RIGHT: u32 = 0x111;
const DOUBLE_CLICK_MS: u128 = 350;
const SWIPE_THRESHOLD: f64 = 48.0;
const SWIPE_AXIS_RATIO: f64 = 1.3;
const PINCH_IN_SCALE: f64 = 0.78;
const PINCH_OUT_SCALE: f64 = 1.28;

fn absolute_output_position(
    rect: Rect,
    rotation: Rotation,
    normalized: Point<f64, Logical>,
) -> Point<f64, Logical> {
    // Smithay renders the scene into the scanout using the inverse output transform.
    // The absolute device reports positions in that scanout, so map them back to the scene.
    let position = rotation
        .transform()
        .transform_point_in(normalized, &(1.0, 1.0).into());
    rect.clamp(
        f64::from(rect.x) + position.x * f64::from(rect.w),
        f64::from(rect.y) + position.y * f64::from(rect.h),
    )
    .into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GestureAction {
    /// Horizontal 3/4-finger swipe: switch desktop left (-1) or right (+1)
    SpaceStep(i32),
    /// Vertical 3/4-finger swipe up: open Mission Control (or close Launchpad first)
    OpenMission,
    /// Vertical 3/4-finger swipe down: close Mission Control
    CloseMission,
    /// 3/4-finger pinch inward: open Launchpad
    OpenLaunchpad,
    /// 3/4-finger pinch outward: close Launchpad
    CloseLaunchpad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GestureState {
    pub swipe_fingers: u32,
    pub swipe_dx: f64,
    pub swipe_dy: f64,
    pub swipe_fired: bool,
    pub pinch_fingers: u32,
    pub pinch_scale: f64,
    pub pinch_fired: bool,
}

impl GestureState {
    pub fn swipe_begin(&mut self, fingers: u32) {
        self.swipe_fingers = fingers;
        self.swipe_dx = 0.0;
        self.swipe_dy = 0.0;
        self.swipe_fired = false;
    }

    pub fn swipe_update(&mut self, dx: f64, dy: f64, natural: bool) -> Option<GestureAction> {
        if self.swipe_fingers < 3 || self.swipe_fired {
            return None;
        }
        self.swipe_dx += dx;
        self.swipe_dy += dy;
        let ax = self.swipe_dx.abs();
        let ay = self.swipe_dy.abs();
        if ax >= SWIPE_THRESHOLD && ax > ay * SWIPE_AXIS_RATIO {
            self.swipe_fired = true;
            // Natural touchpad: fingers moving left (dx < 0) pull the right desktop (+1) in
            let dir = if self.swipe_dx < 0.0 { 1 } else { -1 };
            Some(GestureAction::SpaceStep(if natural { dir } else { -dir }))
        } else if ay >= SWIPE_THRESHOLD && ay > ax * SWIPE_AXIS_RATIO {
            self.swipe_fired = true;
            if self.swipe_dy < 0.0 {
                Some(GestureAction::OpenMission)
            } else {
                Some(GestureAction::CloseMission)
            }
        } else {
            None
        }
    }

    pub fn swipe_end(&mut self) {
        self.swipe_fingers = 0;
        self.swipe_dx = 0.0;
        self.swipe_dy = 0.0;
        self.swipe_fired = false;
    }

    pub fn pinch_begin(&mut self, fingers: u32) {
        self.pinch_fingers = fingers;
        self.pinch_scale = 1.0;
        self.pinch_fired = false;
    }

    pub fn pinch_update(&mut self, scale: f64) -> Option<GestureAction> {
        if self.pinch_fingers < 3 || self.pinch_fired {
            return None;
        }
        self.pinch_scale = scale;
        if scale <= PINCH_IN_SCALE {
            self.pinch_fired = true;
            Some(GestureAction::OpenLaunchpad)
        } else if scale >= PINCH_OUT_SCALE {
            self.pinch_fired = true;
            Some(GestureAction::CloseLaunchpad)
        } else {
            None
        }
    }

    pub fn pinch_end(&mut self) {
        self.pinch_fingers = 0;
        self.pinch_scale = 1.0;
        self.pinch_fired = false;
    }
}

/// Actions decided inside the keyboard filter. They run after it returns, because changing
/// keyboard focus from inside `KeyboardHandle::input` would deadlock on the keyboard lock.
pub(crate) enum KeyAction {
    LarvisDesktop,
    Shell(ShellClickAction),
    CloseTop,
    MinimizeTop,
    ToggleFullscreenTop,
    /// Ctrl+Super+arrow: the front window to a half or quarter of the screen
    Tile(crate::tiling::Dir),
    /// Clipboard history or the emoji panel
    Picker(crate::shell::SpotlightMode),
    /// Super+S and Super+Shift+S
    ScratchToggle,
    ScratchMove,
    ScratchFocus(crate::tiling::Dir),
    ScratchSwap(crate::tiling::Dir),
    ScratchEqualize,
    /// Per-desktop layout modes (`Free` / `Tile` / `Tape`)
    SpaceModeCycle,
    SpaceLayoutFocus(crate::tiling::Dir),
    SpaceLayoutFocusEdge(bool),
    SpaceLayoutSwap(crate::tiling::Dir),
    SpaceLayoutEqualize,
    SpaceLayoutCycleWidth,
    DropShelfToggle,
    PipToggle,
    PipGhostToggle,
    /// Alt/Super+Tab: open the app switcher or move the selection
    SwitcherStep {
        reverse: bool,
    },
    SwitcherCommit,
    SwitcherCancel,
    /// Alt/Super+`: the next window of the frontmost app, without a panel
    CycleAppWindows {
        reverse: bool,
    },
    /// Ctrl+Alt+←/→ (Shift: take the front window along)
    Space {
        delta: i32,
        carry: bool,
    },
    /// Super+1…9 / Super+Shift+1…9: jump directly to desktop 1…9 (Shift carries the front window)
    SpaceJump {
        target: u32,
        carry: bool,
    },
    /// Ctrl+Alt+↑ toggles; Escape/Return while open
    Mission {
        focus_hover: bool,
        close_only: bool,
    },
    SwitchVt(i32),
    /// Print: screen, Shift+Print: region/window selection, Alt+Print: active window
    Screenshot {
        shift: bool,
        alt: bool,
    },
    /// Super+Alt+5 / Ctrl+Shift+Print: macOS-style Screen Capture & Video Recording HUD
    ScreenRecorder,
    ScreenRecorderStart,
    Auth(crate::auth_dialog::Cmd),
    Lock,
    Unlock,
    Audio(crate::controls::AudioKey),
    /// Клавиша при открытом кольце программ
    Ring(crate::ring::RingKey),
}

/// Delay before the Alt+Tab panel appears: short enough to feel instant when Alt is held,
/// long enough that a quick tap (switch to the previous app) doesn't flash the panel
/// Reorders a bottom-to-top stack for Alt+`: forward moves the lowest matching entry to
/// the top, reverse moves the top one just below the lowest matching. The top entry must
/// match (it is the frontmost app); false when fewer than two match.
fn cycle_stack<T>(stack: &mut Vec<T>, matches: impl Fn(&T) -> bool, reverse: bool) -> bool {
    let Some(lowest) = stack.iter().position(&matches) else {
        return false;
    };
    let Some(top) = stack.iter().rposition(&matches) else {
        return false;
    };
    if lowest == top {
        return false;
    }
    if reverse {
        let t = stack.remove(top);
        stack.insert(lowest, t);
    } else {
        let l = stack.remove(lowest);
        stack.insert(top, l);
    }
    true
}

/// Maps top-row keys 1…9 (evdev 2…10 on any layout, even with Shift or AZERTY/Russian) and
/// keypad `KP_1…KP_9` to 0-based desktop index `0..=8`. Key `0` is never matched here.
pub fn space_digit_index(keycode_raw: u32, raw_sym: u32, latin_sym: Option<u32>) -> Option<u32> {
    let evdev = keycode_raw.saturating_sub(8);
    if (2..=10).contains(&evdev) {
        return Some(evdev - 2);
    }
    for sym in [Some(raw_sym), latin_sym].into_iter().flatten() {
        if (keysyms::KEY_1..=keysyms::KEY_9).contains(&sym) {
            return Some(sym - keysyms::KEY_1);
        }
        if (keysyms::KEY_KP_1..=keysyms::KEY_KP_9).contains(&sym) {
            return Some(sym - keysyms::KEY_KP_1);
        }
    }
    None
}

#[cfg(test)]
mod cycle_tests {
    #[test]
    fn absolute_drm_input_follows_scanout_rotation_and_output_origin() {
        use super::{absolute_output_position, Rect, Rotation};
        let rect = Rect {
            x: -600,
            y: 120,
            w: 600,
            h: 800,
        };
        let point = (0.25, 0.125).into();
        for (rotation, expected) in Rotation::ALL.into_iter().zip([
            (-450.0, 220.0),
            (-75.0, 320.0),
            (-150.0, 820.0),
            (-525.0, 720.0),
        ]) {
            let position = absolute_output_position(rect, rotation, point);
            assert_eq!((position.x, position.y), expected);
        }
        let corner = absolute_output_position(rect, Rotation::Right, (1.0, 0.0).into());
        assert_eq!((corner.x, corner.y), (-1.0, 919.0));
    }

    #[test]
    fn space_digits_work_across_layouts_shift_symbols_and_keypad() {
        use smithay::input::keyboard::keysyms as k;
        // Physical top-row 1…9 (XKB = evdev + 8 = 10…18) even with Russian Shift symbols (! " № ; % : ? * ()
        assert_eq!(
            super::space_digit_index(10, k::KEY_exclam, Some(k::KEY_exclam)),
            Some(0)
        );
        assert_eq!(super::space_digit_index(11, k::KEY_quotedbl, None), Some(1));
        assert_eq!(super::space_digit_index(12, 0x06b0, None), Some(2)); // № in Russian layout
        assert_eq!(
            super::space_digit_index(14, k::KEY_percent, Some(k::KEY_percent)),
            Some(4)
        );
        assert_eq!(
            super::space_digit_index(18, k::KEY_parenleft, None),
            Some(8)
        );
        // Key 0 (evdev 11 -> XKB 19) is reserved for Cmd+0 layout equalize
        assert_eq!(super::space_digit_index(19, k::KEY_0, Some(k::KEY_0)), None);
        // Keypad 1…9 fallback
        assert_eq!(super::space_digit_index(87, k::KEY_KP_1, None), Some(0));
        assert_eq!(super::space_digit_index(81, k::KEY_KP_9, None), Some(8));
    }
    #[test]
    fn resized_extent_follows_the_grabbed_edge_within_limits() {
        assert_eq!(
            super::resized_extent(400, 30, false, true, 280, i32::MAX),
            430
        );
        assert_eq!(
            super::resized_extent(400, 30, true, false, 280, i32::MAX),
            370
        );
        assert_eq!(
            super::resized_extent(400, 300, true, false, 280, i32::MAX),
            280
        );
        assert_eq!(super::resized_extent(400, 300, false, true, 280, 600), 600);
        assert_eq!(super::resized_extent(400, 30, false, false, 280, 600), 400);
    }

    use super::{GestureAction, GestureState};

    #[test]
    fn alt_grave_walks_every_window_of_the_app_both_ways() {
        // Bottom → top; 'a' windows belong to the frontmost app, others stay in place
        let mut s: Vec<&str> = vec!["a1", "x", "a2", "y", "a3"];
        let a = |w: &&str| w.starts_with('a');
        let tops: Vec<_> = (0..3)
            .map(|_| {
                assert!(super::cycle_stack(&mut s, a, false));
                *s.iter().rev().find(|w| a(w)).unwrap()
            })
            .collect();
        assert_eq!(tops, ["a1", "a2", "a3"], "forward visits all, then returns");
        assert_eq!(
            s.iter().filter(|w| !a(w)).copied().collect::<Vec<_>>(),
            ["x", "y"]
        );
        assert!(super::cycle_stack(&mut s, a, true));
        assert_eq!(
            *s.iter().rev().find(|w| a(w)).unwrap(),
            "a2",
            "reverse goes back"
        );
        let mut one = vec!["x", "a1"];
        assert!(
            !super::cycle_stack(&mut one, a, false),
            "a single window does nothing"
        );
    }

    #[test]
    fn trackpad_three_and_four_finger_gestures_switch_spaces_mission_and_launchpad() {
        let mut g = GestureState::default();
        // 2-finger swipe is scrolling, not a desktop gesture
        g.swipe_begin(2);
        assert_eq!(g.swipe_update(-80.0, 0.0, true), None);
        g.swipe_end();

        // 3-finger horizontal swipe with natural touchpad: left (-dx) -> next space (+1)
        g.swipe_begin(3);
        assert_eq!(g.swipe_update(-20.0, 2.0, true), None);
        assert_eq!(
            g.swipe_update(-32.0, 1.0, true),
            Some(GestureAction::SpaceStep(1))
        );
        // Subsequent updates in the same swipe do not double-fire
        assert_eq!(g.swipe_update(-40.0, 0.0, true), None);
        g.swipe_end();

        // Non-natural touchpad reverses horizontal direction
        g.swipe_begin(4);
        assert_eq!(
            g.swipe_update(-55.0, 0.0, false),
            Some(GestureAction::SpaceStep(-1))
        );
        g.swipe_end();

        // 3-finger vertical swipe up (-dy) opens Mission Control; down (+dy) closes it
        g.swipe_begin(3);
        assert_eq!(
            g.swipe_update(3.0, -52.0, true),
            Some(GestureAction::OpenMission)
        );
        g.swipe_end();
        g.swipe_begin(4);
        assert_eq!(
            g.swipe_update(-2.0, 54.0, true),
            Some(GestureAction::CloseMission)
        );
        g.swipe_end();

        // 4-finger pinch in/out controls Launchpad
        g.pinch_begin(4);
        assert_eq!(g.pinch_update(0.90), None);
        assert_eq!(g.pinch_update(0.75), Some(GestureAction::OpenLaunchpad));
        assert_eq!(g.pinch_update(0.60), None);
        g.pinch_end();
        g.pinch_begin(3);
        assert_eq!(g.pinch_update(1.32), Some(GestureAction::CloseLaunchpad));
        g.pinch_end();
    }
}

/// New length of one window side dragged by `d` from the `start` or `end` edge
fn resized_extent(len: i32, d: i32, start: bool, end: bool, min: i32, max: i32) -> i32 {
    let len = if end {
        len + d
    } else if start {
        len - d
    } else {
        len
    };
    len.clamp(min, max)
}

const SWITCHER_SHOW_DELAY: std::time::Duration = std::time::Duration::from_millis(45);

pub(crate) fn cursor_for_edges(edges: Edges) -> CursorIcon {
    match (edges.left, edges.right, edges.top, edges.bottom) {
        (true, _, true, _) => CursorIcon::NwResize,
        (_, true, true, _) => CursorIcon::NeResize,
        (true, _, _, true) => CursorIcon::SwResize,
        (_, true, _, true) => CursorIcon::SeResize,
        (true, ..) | (_, true, ..) => CursorIcon::EwResize,
        _ => CursorIcon::NsResize,
    }
}

impl FeatherCompositor {
    /// Input from either backend (winit when nested, libinput on DRM)
    pub fn handle_input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        if matches!(
            &event,
            InputEvent::Keyboard { .. }
                | InputEvent::PointerButton { .. }
                | InputEvent::PointerAxis { .. }
                | InputEvent::GestureSwipeBegin { .. }
                | InputEvent::GesturePinchBegin { .. }
        ) {
            self.api_invalidate_view();
        }
        // The event which wakes a blank screen is consumed in full.
        let activity = matches!(
            &event,
            InputEvent::Keyboard { .. }
                | InputEvent::PointerMotion { .. }
                | InputEvent::PointerMotionAbsolute { .. }
                | InputEvent::PointerButton { .. }
                | InputEvent::PointerAxis { .. }
                | InputEvent::GestureSwipeBegin { .. }
                | InputEvent::GestureSwipeUpdate { .. }
                | InputEvent::GestureSwipeEnd { .. }
                | InputEvent::GesturePinchBegin { .. }
                | InputEvent::GesturePinchUpdate { .. }
                | InputEvent::GesturePinchEnd { .. }
        );
        if activity && self.activity() {
            return;
        }
        if activity {
            self.pointer_capture_suspended = false;
        }
        match event {
            InputEvent::Keyboard { event } => self.on_keyboard::<B>(event),
            InputEvent::PointerMotion { event } => {
                // Relative motion (mice/touchpads on DRM): libinput already applied acceleration
                let delta = event.delta();
                self.game_relative_motion(delta, event.delta_unaccel(), Event::time(&event));
                let p = crate::monitors::project(
                    &self.monitor_rects(),
                    (
                        self.pointer_location.x + delta.x,
                        self.pointer_location.y + delta.y,
                    ),
                );
                let pos = Point::from(p);
                self.on_pointer_motion(pos, Event::time_msec(&event));
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let monitor = self
                    .monitors
                    .iter()
                    .find(|m| self.preview_monitor.as_ref() == Some(&m.info.name))
                    .or_else(|| self.primary_monitor());
                let r = monitor.map_or_else(|| self.monitor_at(0.0, 0.0), |m| m.info.rect);
                let pos = match &self.backend {
                    crate::backend::Backend::Drm(_) => {
                        let rotation = monitor.map_or(Rotation::Normal, |m| m.info.rotation);
                        let normalized = event.position_transformed((1, 1).into());
                        absolute_output_position(r, rotation, normalized)
                    }
                    crate::backend::Backend::Winit(b) if self.virtual_displays.is_some() => {
                        let host = b.window_size();
                        let (viewport, scale) =
                            crate::monitors::virtual_viewport(r, (host.w, host.h));
                        let p = event.position_transformed((host.w, host.h).into());
                        let x = f64::from(r.x) + (p.x - f64::from(viewport.x)) / scale;
                        let y = f64::from(r.y) + (p.y - f64::from(viewport.y)) / scale;
                        r.clamp(x, y).into()
                    }
                    _ => {
                        let p = event.position_transformed((r.w, r.h).into());
                        (p.x + f64::from(r.x), p.y + f64::from(r.y)).into()
                    }
                };
                self.on_pointer_motion(pos, Event::time_msec(&event));
            }
            InputEvent::PointerButton { event } => {
                self.needs_redraw = true;
                self.on_pointer_button(
                    event.button_code(),
                    event.state(),
                    Event::time_msec(&event),
                );
                self.sync_modal_keyboard_focus();
            }
            InputEvent::PointerAxis { event } => self.on_pointer_axis::<B>(event),
            InputEvent::GestureSwipeBegin { event } => {
                self.super_tap.spoil();
                self.gestures.swipe_begin(event.fingers());
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let natural = self.pointer_config.natural_touchpad;
                if let Some(action) =
                    self.gestures
                        .swipe_update(event.delta_x(), event.delta_y(), natural)
                {
                    self.apply_gesture_action(action);
                }
            }
            InputEvent::GestureSwipeEnd { event: _ } => {
                self.gestures.swipe_end();
            }
            InputEvent::GesturePinchBegin { event } => {
                self.super_tap.spoil();
                self.gestures.pinch_begin(event.fingers());
            }
            InputEvent::GesturePinchUpdate { event } => {
                if let Some(action) = self.gestures.pinch_update(event.scale()) {
                    self.apply_gesture_action(action);
                }
            }
            InputEvent::GesturePinchEnd { event: _ } => {
                self.gestures.pinch_end();
            }
            _ => {}
        }
    }

    pub fn apply_gesture_action(&mut self, action: GestureAction) {
        if self.lock.active || self.auth.is_open() {
            return;
        }
        self.needs_redraw = true;
        self.close_ring();
        match action {
            GestureAction::SpaceStep(delta) => {
                if let Some(lp) = self.shell.launchpad.as_mut() {
                    if lp.scroll(delta as f64, true) {
                        self.needs_redraw = true;
                    }
                } else {
                    let moved = self.space_step(delta, false);
                    if self.mission_open() {
                        self.relayout_mission();
                    } else {
                        self.show_space_banner(moved);
                    }
                }
            }
            GestureAction::OpenMission => {
                if self.shell.launchpad.is_some() {
                    self.toggle_launchpad();
                } else if !self.mission_open() {
                    self.open_mission();
                }
            }
            GestureAction::CloseMission => {
                if self.mission_open() {
                    self.close_mission(None);
                }
            }
            GestureAction::OpenLaunchpad => {
                if self.mission_open() {
                    self.close_mission(None);
                }
                if self.shell.launchpad.is_none() {
                    self.toggle_launchpad();
                }
            }
            GestureAction::CloseLaunchpad => {
                if self.shell.launchpad.is_some() {
                    self.toggle_launchpad();
                }
            }
        }
    }

    fn on_keyboard<B: InputBackend>(&mut self, event: B::KeyboardKeyEvent) {
        let keycode = event.key_code();
        let key_state = event.state();
        self.process_keyboard_key(keycode, key_state, Event::time_msec(&event));
    }
}

struct DiscardKeyGrab {
    start_data: smithay::input::keyboard::GrabStartData<FeatherCompositor>,
}

impl smithay::input::keyboard::KeyboardGrab<FeatherCompositor> for DiscardKeyGrab {
    fn input(
        &mut self,
        _data: &mut FeatherCompositor,
        _handle: &mut smithay::input::keyboard::KeyboardInnerHandle<'_, FeatherCompositor>,
        _keycode: smithay::input::keyboard::Keycode,
        _state: KeyState,
        _modifiers: Option<smithay::input::keyboard::ModifiersState>,
        _serial: smithay::utils::Serial,
        _time: u32,
    ) {
    }
    fn set_focus(
        &mut self,
        data: &mut FeatherCompositor,
        handle: &mut smithay::input::keyboard::KeyboardInnerHandle<'_, FeatherCompositor>,
        focus: Option<WlSurface>,
        serial: smithay::utils::Serial,
    ) {
        handle.set_focus(data, focus, serial);
    }
    fn start_data(&self) -> &smithay::input::keyboard::GrabStartData<FeatherCompositor> {
        &self.start_data
    }
    fn unset(&mut self, _data: &mut FeatherCompositor) {}
}

impl FeatherCompositor {
    pub(crate) fn clear_forwarded_pressed_key(
        &mut self,
        keycode: smithay::input::keyboard::Keycode,
        serial: smithay::utils::Serial,
        time: u32,
        sync_mods: bool,
    ) {
        let keyboard = self.keyboard.clone();
        if !keyboard.is_grabbed() {
            keyboard.set_grab(
                self,
                DiscardKeyGrab {
                    start_data: smithay::input::keyboard::GrabStartData { focus: None },
                },
                serial,
            );
            keyboard.input_forward(self, keycode, KeyState::Released, serial, time, false);
            keyboard.unset_grab(self);
        }
        if sync_mods {
            if let Some(focus) = keyboard.current_focus() {
                let seat = self.seat.clone();
                smithay::input::keyboard::KeyboardTarget::modifiers(
                    &focus,
                    &seat,
                    self,
                    keyboard.modifier_state(),
                    serial,
                );
            }
        }
    }
    pub(crate) fn clear_all_forwarded_pressed_keys(&mut self) {
        let held: Vec<_> = self.keyboard.pressed_keys().into_iter().collect();
        for keycode in held {
            self.clear_forwarded_pressed_key(keycode, SERIAL_COUNTER.next_serial(), 0, false);
        }
    }
    pub(crate) fn consume_held_switcher_modifiers(&mut self) {
        let held = self.keyboard.pressed_keys();
        for evdev in [56u32, 100, 125, 126] {
            let code: smithay::input::keyboard::Keycode = (evdev + 8).into();
            if held.contains(&code) {
                self.shell.switcher_keys.insert(code);
                self.clear_forwarded_pressed_key(code, SERIAL_COUNTER.next_serial(), 0, false);
            }
        }
    }
    pub fn debug_keyboard_key(&mut self, evdev: u32, pressed: bool) {
        self.process_keyboard_key(
            (evdev + 8).into(),
            if pressed {
                KeyState::Pressed
            } else {
                KeyState::Released
            },
            self.start_time.elapsed().as_millis() as u32,
        );
    }
    pub fn is_modifier_keycode(keycode: smithay::input::keyboard::Keycode) -> bool {
        matches!(
            keycode.raw().saturating_sub(8),
            29 | 42 | 54 | 56 | 97 | 100 | 125 | 126
        )
    }
    pub fn release_latched_modifiers(&mut self, time: u32) {
        let to_release: Vec<_> = self
            .latched_modifiers
            .iter()
            .copied()
            .filter(|k| !self.physically_held_modifiers.contains(k))
            .collect();
        let keyboard = self.keyboard.clone();
        for mod_code in to_release {
            self.latched_modifiers.remove(&mod_code);
            let consumed = self.shell.switcher_keys.remove(&mod_code);
            let serial = SERIAL_COUNTER.next_serial();
            if keyboard
                .input::<(), _>(
                    self,
                    mod_code,
                    KeyState::Released,
                    serial,
                    time,
                    |_, _, _| {
                        if consumed {
                            FilterResult::Intercept(())
                        } else {
                            FilterResult::Forward
                        }
                    },
                )
                .is_some()
            {
                self.clear_forwarded_pressed_key(mod_code, serial, time, true);
            }
        }
    }
    /// Tap → next language, hold → capitals on, press with capitals on → capitals off.
    fn caps_switch_key(&mut self, key_state: KeyState, time: u32) {
        match key_state {
            KeyState::Pressed => {
                if self.caps_hold.is_some() {
                    return;
                }
                if self.keyboard.modifier_state().caps_lock {
                    self.toggle_caps_lock(time);
                    self.caps_hold = Some(CapsHold {
                        done: true,
                        timer: None,
                    });
                    return;
                }
                let timer = self
                    .loop_handle
                    .insert_source(
                        smithay::reexports::calloop::timer::Timer::from_duration(
                            std::time::Duration::from_millis(CAPS_HOLD_MS),
                        ),
                        |_, _, st| {
                            st.caps_held_long();
                            smithay::reexports::calloop::timer::TimeoutAction::Drop
                        },
                    )
                    .ok();
                self.caps_hold = Some(CapsHold { done: false, timer });
            }
            KeyState::Released => {
                let Some(hold) = self.caps_hold.take() else {
                    return;
                };
                if let Some(timer) = hold.timer {
                    self.loop_handle.remove(timer);
                }
                if !hold.done {
                    let count = self.keyboard_config.layouts.len().max(1);
                    self.select_input_source((self.active_layout_index + 1) % count);
                    if self.lock.active {
                        let caps = self.keyboard.modifier_state().caps_lock;
                        self.lock.status_changed(caps);
                    }
                    self.needs_redraw = true;
                }
            }
        }
    }
    pub fn caps_held_long(&mut self) {
        let Some(hold) = self.caps_hold.as_mut() else {
            return;
        };
        hold.timer = None;
        if !hold.done {
            hold.done = true;
            let time = self.start_time.elapsed().as_millis() as u32;
            self.toggle_caps_lock(time);
        }
    }
    /// An ordinary Caps_Lock press and release through XKB: the lock, the LEDs and the
    /// modifiers sent to the focused client stay consistent.
    fn toggle_caps_lock(&mut self, time: u32) {
        let keyboard = self.keyboard.clone();
        for state in [KeyState::Pressed, KeyState::Released] {
            keyboard.input::<(), _>(
                self,
                CAPS_KEYCODE.into(),
                state,
                SERIAL_COUNTER.next_serial(),
                time,
                |_, _, _| FilterResult::Forward,
            );
        }
        if self.lock.active {
            let caps = self.keyboard.modifier_state().caps_lock;
            self.lock.status_changed(caps);
        }
        self.needs_redraw = true;
    }
    fn emit_typing_key_sound(
        &mut self,
        keycode: smithay::input::keyboard::Keycode,
        key_state: KeyState,
    ) {
        let evdev = keycode.raw().saturating_sub(8);
        let allowed = self.typing_sound_allowed();
        let (profile, volume) = (
            self.keyboard_config.typing_profile,
            self.keyboard_config.typing_volume,
        );
        self.typing_sound.key_event(
            evdev,
            key_state == KeyState::Pressed,
            allowed,
            profile,
            volume,
        );
    }
    fn process_keyboard_key(
        &mut self,
        keycode: smithay::input::keyboard::Keycode,
        key_state: KeyState,
        time: u32,
    ) {
        // Кольцо программ: детектор тапа Super видит каждую клавишу до любых ранних выходов
        let is_super = matches!(keycode.raw().saturating_sub(8), 125 | 126);
        let others_held = self.keyboard.pressed_keys().iter().any(|k| *k != keycode);
        let super_tapped = self.super_tap.key(
            keycode.raw(),
            is_super,
            key_state == KeyState::Pressed,
            others_held,
            time,
        );
        if keycode.raw() == CAPS_KEYCODE
            && self.keyboard_config.caps == crate::settings::Caps::Layout
            && !self.capturing_shortcut()
            && !self.lock.external()
        {
            self.cancel_key_repeat();
            self.caps_switch_key(key_state, time);
            self.emit_typing_key_sound(keycode, key_state);
            return;
        }
        if key_state == KeyState::Pressed {
            if let Some(stats) = self.frame_stats.as_mut() {
                stats.record_key();
            }
        }
        self.cancel_key_repeat();
        let is_modifier = Self::is_modifier_keycode(keycode);
        if is_modifier {
            match key_state {
                KeyState::Pressed => {
                    self.physically_held_modifiers.insert(keycode);
                    if self.sticky_keys {
                        if self.latched_modifiers.remove(&keycode) {
                            // Pressing an already-latched modifier unlatches it on release
                            self.modifier_used_while_held = true;
                            self.emit_typing_key_sound(keycode, key_state);
                            return;
                        }
                        self.modifier_used_while_held = false;
                    }
                }
                KeyState::Released => {
                    self.physically_held_modifiers.remove(&keycode);
                    if self.sticky_keys
                        && !self.modifier_used_while_held
                        && self.shell.switcher.is_none()
                        && !self.capturing_shortcut()
                    {
                        self.latched_modifiers.insert(keycode);
                        self.emit_typing_key_sound(keycode, key_state);
                        return;
                    }
                }
            }
        } else if key_state == KeyState::Pressed {
            self.modifier_used_while_held = true;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let mut repeat_candidate = None;
        let mut deferred: Option<KeyAction> = None;

        let keyboard = self.keyboard.clone();
        // grp:alt_shift_toggle turns the second modifier into ISO_Next_Group and
        // can hide Alt/Shift from XKB's logical modifiers. Read physical keys BEFORE
        // input takes its mutex; account for this event, which is not applied yet.
        // Right Alt keeps its logical meaning (it may be AltGr).
        let held = keyboard.pressed_keys();
        let down = |evdev: u32| {
            let code: smithay::input::keyboard::Keycode = (evdev + 8).into();
            if code == keycode {
                key_state == KeyState::Pressed
            } else {
                held.contains(&code)
            }
        };
        let switcher_alt = down(56);
        let switcher_shift = down(42) || down(54);
        let intercepted = keyboard
            .input::<(), _>(
                self,
                keycode,
                key_state,
                serial,
                time,
                |st, mods, keysym_handle| {
                    if key_state == KeyState::Released && st.shell.switcher_keys.remove(&keycode) {
                        return FilterResult::Intercept(());
                    }
                    let repeat_sym = keysym_handle.modified_sym();
                    let repeat_latin = keysym_handle
                        .raw_latin_sym_or_raw_current_sym()
                        .unwrap_or(repeat_sym);
                    if key_state == KeyState::Pressed {
                        repeat_candidate = st.repeat_candidate(repeat_sym, repeat_latin, mods);
                    }
                    let layout_idx = keysym_handle.xkb().lock().unwrap().active_layout().0;
                    if st.active_layout_index != layout_idx as usize {
                        st.refresh_input_source(layout_idx as usize);
                        st.needs_redraw = true;
                    }
                    // Nothing in the desktop (including emergency quit and screenshots) runs locked.
                    if st.lock.active {
                        if key_state == KeyState::Pressed && mods.ctrl && mods.alt {
                            let sym = keysym_handle.modified_sym().raw();
                            if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12)
                                .contains(&sym)
                            {
                                deferred = Some(KeyAction::SwitchVt(
                                    (sym - keysyms::KEY_XF86Switch_VT_1 + 1) as i32,
                                ));
                                return FilterResult::Intercept(());
                            }
                            if (keysyms::KEY_F1..=keysyms::KEY_F12).contains(&sym) {
                                deferred =
                                    Some(KeyAction::SwitchVt((sym - keysyms::KEY_F1 + 1) as i32));
                                return FilterResult::Intercept(());
                            }
                        }
                        if st.lock.external() {
                            return FilterResult::Forward;
                        }
                        if key_state == KeyState::Pressed {
                            let sym = keysym_handle.modified_sym();
                            if st.lock.key(
                                sym.raw(),
                                sym.key_char(),
                                mods.ctrl,
                                mods.shift,
                                mods.caps_lock,
                            ) {
                                deferred = Some(KeyAction::Unlock);
                            }
                            st.needs_redraw = true;
                        }
                        return FilterResult::Intercept(());
                    }
                    if let Some(key) = crate::controls::AudioKey::from_keysym(repeat_sym.raw()) {
                        if key_state == KeyState::Pressed {
                            deferred = Some(KeyAction::Audio(key));
                        }
                        return FilterResult::Intercept(());
                    }
                    // Media keys go to the current MPRIS player; with none they stay with the focused app
                    if let Some(command) = crate::mpris::Command::from_keysym(repeat_sym.raw())
                        .filter(|_| st.shell.cc.media.is_some())
                    {
                        if key_state == KeyState::Pressed {
                            deferred = Some(KeyAction::Shell(ShellClickAction::Media(command)));
                        }
                        return FilterResult::Intercept(());
                    }
                    if st.capturing_shortcut() {
                        if key_state == KeyState::Pressed {
                            st.capture_shortcut(repeat_sym.raw(), repeat_latin.raw(), mods);
                        }
                        repeat_candidate = None;
                        return FilterResult::Intercept(());
                    }
                    if key_state == KeyState::Pressed
                        && mods.logo
                        && keysym_handle
                            .raw_latin_sym_or_raw_current_sym()
                            .is_some_and(|sym| sym.raw() == keysyms::KEY_l)
                    {
                        deferred = Some(KeyAction::Lock);
                        return FilterResult::Intercept(());
                    }
                    let system_chord = mods.ctrl && mods.alt;
                    // The password dialog owns the keyboard; only VT/system chords pass.
                    if st.auth.is_open() && !system_chord {
                        if key_state == KeyState::Pressed {
                            let sym = keysym_handle.modified_sym();
                            if let Some(cmd) =
                                st.auth
                                    .key(sym.raw(), sym.key_char(), mods.ctrl, mods.caps_lock)
                            {
                                deferred = Some(KeyAction::Auth(cmd));
                            }
                            st.needs_redraw = true;
                        }
                        return FilterResult::Intercept(());
                    }
                    if st.shell.control_center_open
                        && st.shell.cc.page == crate::control_panel::Page::Password
                        && !system_chord
                    {
                        if key_state == KeyState::Pressed {
                            let sym = keysym_handle.modified_sym();
                            if let Some(action) =
                                st.shell
                                    .cc
                                    .key(sym.raw(), sym.key_char(), mods.ctrl, mods.shift)
                            {
                                deferred = Some(KeyAction::Shell(action));
                            }
                            st.shell.overlay_dirty = true;
                        }
                        return FilterResult::Intercept(());
                    }
                    // App switcher: active while Alt (or Super) is held
                    if st.shell.switcher.is_some() {
                        let sym = keysym_handle.modified_sym().raw();
                        if key_state == KeyState::Released {
                            if !mods.alt && !switcher_alt && !mods.logo {
                                deferred = Some(KeyAction::SwitcherCommit);
                                // Focus left the old window when the switcher opened; intercepting the
                                // Alt release keeps Smithay's forwarded_pressed_keys clean and avoids a
                                // lone Alt release into the client (Firefox menu bar).
                                return FilterResult::Intercept(());
                            }
                            // Keys the switcher consumed must not be released into the client
                            return match sym {
                                keysyms::KEY_Tab
                                | keysyms::KEY_ISO_Left_Tab
                                | keysyms::KEY_Left
                                | keysyms::KEY_Right
                                | keysyms::KEY_grave
                                | keysyms::KEY_Escape
                                | keysyms::KEY_Return => FilterResult::Intercept(()),
                                _ => FilterResult::Forward,
                            };
                        }
                        if matches!(
                            sym,
                            keysyms::KEY_Tab
                                | keysyms::KEY_ISO_Left_Tab
                                | keysyms::KEY_Right
                                | keysyms::KEY_grave
                                | keysyms::KEY_Left
                                | keysyms::KEY_Escape
                                | keysyms::KEY_Return
                        ) {
                            st.shell.switcher_keys.insert(keycode);
                        }
                        match sym {
                            keysyms::KEY_Tab | keysyms::KEY_ISO_Left_Tab => {
                                deferred = Some(KeyAction::SwitcherStep {
                                    reverse: mods.shift
                                        || switcher_shift
                                        || sym == keysyms::KEY_ISO_Left_Tab,
                                });
                            }
                            keysyms::KEY_Right | keysyms::KEY_grave => {
                                deferred = Some(KeyAction::SwitcherStep { reverse: false })
                            }
                            keysyms::KEY_Left => {
                                deferred = Some(KeyAction::SwitcherStep { reverse: true })
                            }
                            keysyms::KEY_Escape => deferred = Some(KeyAction::SwitcherCancel),
                            keysyms::KEY_Return => deferred = Some(KeyAction::SwitcherCommit),
                            _ => {}
                        }
                        return FilterResult::Intercept(());
                    }
                    if key_state == KeyState::Pressed {
                        let raw = keysym_handle.modified_sym().raw();
                        // Ctrl+Alt+F1…F12 (XF86Switch_VT_n) and the emergency exit Ctrl+Alt+Backspace
                        if (keysyms::KEY_XF86Switch_VT_1..=keysyms::KEY_XF86Switch_VT_12)
                            .contains(&raw)
                        {
                            deferred = Some(KeyAction::SwitchVt(
                                (raw - keysyms::KEY_XF86Switch_VT_1 + 1) as i32,
                            ));
                            return FilterResult::Intercept(());
                        }
                        // Brightness keys: ±10 %, like macOS F1/F2 (laptop panels and DDC/CI monitors)
                        if matches!(
                            raw,
                            keysyms::KEY_XF86MonBrightnessUp | keysyms::KEY_XF86MonBrightnessDown
                        ) && st.shell.cc.brightness.is_some()
                        {
                            let step = if raw == keysyms::KEY_XF86MonBrightnessUp {
                                0.1
                            } else {
                                -0.1
                            };
                            let value = st.shell.cc.brightness.unwrap_or(1.0) + step;
                            deferred = Some(KeyAction::Shell(ShellClickAction::SetBrightness(
                                ((value * 10.0).round() / 10.0).clamp(0.0, 1.0),
                            )));
                            return FilterResult::Intercept(());
                        }
                        // Ctrl+Shift+Print or Super+Alt+5 (⌥⌘5): macOS-style Screen Capture & Video Recording HUD
                        if (raw == keysyms::KEY_Print || raw == keysyms::KEY_Sys_Req)
                            && mods.ctrl
                            && mods.shift
                        {
                            deferred = Some(KeyAction::ScreenRecorder);
                            return FilterResult::Intercept(());
                        }
                        if mods.logo
                            && mods.alt
                            && !mods.ctrl
                            && !mods.shift
                            && st
                                .keybindings
                                .chord(crate::shortcuts::Action::ScreenRecorder)
                                == Some(crate::shortcuts::Action::ScreenRecorder.default_chord())
                        {
                            let latin = keysym_handle
                                .raw_latin_sym_or_raw_current_sym()
                                .map(|s| s.raw());
                            if space_digit_index(keycode.raw(), raw, latin) == Some(4) {
                                deferred = Some(KeyAction::ScreenRecorder);
                                return FilterResult::Intercept(());
                            }
                        }
                        if st.screencast.is_open() {
                            if raw == keysyms::KEY_Escape {
                                deferred = Some(KeyAction::ScreenRecorder);
                                return FilterResult::Intercept(());
                            }
                            if matches!(
                                raw,
                                keysyms::KEY_Return | keysyms::KEY_KP_Enter | keysyms::KEY_space
                            ) {
                                deferred = Some(KeyAction::ScreenRecorderStart);
                                return FilterResult::Intercept(());
                            }
                        }
                        // Alt+Print arrives as Sys_Req on most layouts
                        if raw == keysyms::KEY_Print || raw == keysyms::KEY_Sys_Req {
                            deferred = Some(KeyAction::Screenshot {
                                shift: mods.shift,
                                alt: mods.alt,
                            });
                            return FilterResult::Intercept(());
                        }
                        if st.screenshot_select.is_some() && raw == keysyms::KEY_Escape {
                            deferred = Some(KeyAction::Screenshot {
                                shift: false,
                                alt: false,
                            });
                            return FilterResult::Intercept(());
                        }
                        if mods.ctrl && mods.alt && !mods.logo && raw == keysyms::KEY_Down {
                            deferred = Some(KeyAction::Mission {
                                focus_hover: false,
                                close_only: true,
                            });
                            return FilterResult::Intercept(());
                        }
                        if st.mission_open()
                            && matches!(
                                raw,
                                keysyms::KEY_Escape | keysyms::KEY_Return | keysyms::KEY_KP_Enter
                            )
                        {
                            deferred = Some(KeyAction::Mission {
                                focus_hover: raw != keysyms::KEY_Escape,
                                close_only: true,
                            });
                            return FilterResult::Intercept(());
                        }
                        // Ctrl+Alt+Del, as in Windows: the task manager, even over a hung full-screen app
                        if mods.ctrl
                            && mods.alt
                            && !mods.logo
                            && matches!(raw, keysyms::KEY_Delete | keysyms::KEY_KP_Delete)
                        {
                            deferred = Some(KeyAction::Shell(ShellClickAction::TaskManager));
                            return FilterResult::Intercept(());
                        }
                        if mods.ctrl && mods.alt && raw == keysyms::KEY_BackSpace {
                            deferred = Some(KeyAction::Shell(ShellClickAction::QuitCompositor));
                            return FilterResult::Intercept(());
                        }
                    }
                    // Кольцо программ владеет клавиатурой, пока открыто; системные сочетания, снимки и
                    // блокировка обработаны выше. Нажатые им клавиши не отпускаются в программу.
                    if st.shell.ring.is_some() && !system_chord {
                        if key_state == KeyState::Pressed
                            && !FeatherCompositor::is_modifier_keycode(keycode)
                        {
                            st.shell.switcher_keys.insert(keycode);
                            let sym = keysym_handle.modified_sym();
                            deferred = FeatherCompositor::ring_key_for(
                                sym.raw(),
                                sym.key_char(),
                                mods.shift || switcher_shift,
                            )
                            .map(KeyAction::Ring);
                            repeat_candidate = None;
                            return FilterResult::Intercept(());
                        }
                        return FilterResult::Forward;
                    }
                    if key_state == KeyState::Pressed && (mods.alt || switcher_alt || mods.logo) {
                        let raw = keysym_handle.modified_sym().raw();
                        if raw == keysyms::KEY_Tab || raw == keysyms::KEY_ISO_Left_Tab {
                            st.shell.switcher_keys.insert(keycode);
                            deferred = Some(KeyAction::SwitcherStep {
                                reverse: mods.shift
                                    || switcher_shift
                                    || raw == keysyms::KEY_ISO_Left_Tab,
                            });
                            return FilterResult::Intercept(());
                        }
                        // The key left of 1 in any layout (` in Latin, ё in Russian)
                        let latin = keysym_handle
                            .raw_latin_sym_or_raw_current_sym()
                            .map(|s| s.raw());
                        if matches!(latin, Some(keysyms::KEY_grave | keysyms::KEY_asciitilde)) {
                            st.shell.switcher_keys.insert(keycode);
                            deferred = Some(KeyAction::CycleAppWindows {
                                reverse: mods.shift,
                            });
                            return FilterResult::Intercept(());
                        }
                    }

                    if key_state != KeyState::Pressed {
                        if st.shell.spotlight_open
                            || st.shell.launchpad.is_some()
                            || st.mission_open()
                        {
                            return FilterResult::Intercept(());
                        }
                        return FilterResult::Forward;
                    }

                    let sym = keysym_handle.modified_sym();
                    let latin_sym = keysym_handle
                        .raw_latin_sym_or_raw_current_sym()
                        .unwrap_or(sym);
                    // The visible nested desktop owns the manual-control chord.
                    if mods.logo
                        && mods.shift
                        && !mods.ctrl
                        && !mods.alt
                        && matches!(latin_sym.raw(), keysyms::KEY_u | keysyms::KEY_U)
                        && st
                            .windows
                            .iter()
                            .any(|window| window.activated && window.larvis)
                    {
                        return FilterResult::Forward;
                    }
                    if let Some(action) = st
                        .keybindings
                        .action(crate::shortcuts::Chord::new(mods, latin_sym.raw()))
                    {
                        deferred = st.shortcut_action(action);
                        repeat_candidate = None;
                        return FilterResult::Intercept(());
                    }
                    if mods.logo && !mods.ctrl && !mods.alt {
                        if let Some(target) =
                            space_digit_index(keycode.raw(), sym.raw(), Some(latin_sym.raw()))
                        {
                            deferred = Some(KeyAction::SpaceJump {
                                target,
                                carry: mods.shift,
                            });
                            repeat_candidate = None;
                            return FilterResult::Intercept(());
                        }
                    }

                    // Keys for the desktop icons when no window has the keyboard
                    let shell_idle = st.shell.open_menu.is_none()
                        && !st.shell.spotlight_open
                        && st.shell.launchpad.is_none()
                        && !st.shell.control_center_open
                        && st.shell.switcher.is_none();
                    if st.shell.scratch_open
                        && shell_idle
                        && !st.mission_open()
                        && st.shell.ring.is_none()
                        && mods.logo
                    {
                        let dir = match sym.raw() {
                            keysyms::KEY_Left => Some(crate::tiling::Dir::Left),
                            keysyms::KEY_Right => Some(crate::tiling::Dir::Right),
                            keysyms::KEY_Up => Some(crate::tiling::Dir::Up),
                            keysyms::KEY_Down => Some(crate::tiling::Dir::Down),
                            _ => None,
                        };
                        if let Some(dir) = dir {
                            if (mods.ctrl || mods.alt) && !mods.shift {
                                deferred = Some(KeyAction::Tile(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if mods.shift && !mods.ctrl && !mods.alt {
                                deferred = Some(KeyAction::ScratchSwap(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if !mods.ctrl && !mods.alt && !mods.shift {
                                deferred = Some(KeyAction::ScratchFocus(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                        }
                        if !mods.alt
                            && !mods.shift
                            && matches!(latin_sym.raw(), keysyms::KEY_0 | keysyms::KEY_KP_0)
                        {
                            deferred = Some(KeyAction::ScratchEqualize);
                            repeat_candidate = None;
                            return FilterResult::Intercept(());
                        }
                    } else if st.current_space_managed()
                        && shell_idle
                        && !st.mission_open()
                        && st.shell.ring.is_none()
                        && mods.logo
                    {
                        let dir = match sym.raw() {
                            keysyms::KEY_Left => Some(crate::tiling::Dir::Left),
                            keysyms::KEY_Right => Some(crate::tiling::Dir::Right),
                            keysyms::KEY_Up => Some(crate::tiling::Dir::Up),
                            keysyms::KEY_Down => Some(crate::tiling::Dir::Down),
                            _ => None,
                        };
                        if let Some(dir) = dir {
                            if (mods.ctrl || mods.alt) && !mods.shift {
                                deferred = Some(KeyAction::Tile(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if mods.shift && !mods.ctrl && !mods.alt {
                                deferred = Some(KeyAction::SpaceLayoutSwap(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if !mods.ctrl && !mods.alt && !mods.shift {
                                deferred = Some(KeyAction::SpaceLayoutFocus(dir));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                        }
                        if !mods.alt
                            && !mods.shift
                            && matches!(latin_sym.raw(), keysyms::KEY_0 | keysyms::KEY_KP_0)
                        {
                            deferred = Some(KeyAction::SpaceLayoutEqualize);
                            repeat_candidate = None;
                            return FilterResult::Intercept(());
                        }
                        if st.current_space_mode() == crate::space_layout::SpaceMode::Tape
                            && !mods.ctrl
                            && !mods.alt
                            && !mods.shift
                        {
                            if matches!(latin_sym.raw(), keysyms::KEY_r | keysyms::KEY_R) {
                                deferred = Some(KeyAction::SpaceLayoutCycleWidth);
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if sym.raw() == keysyms::KEY_Home {
                                deferred = Some(KeyAction::SpaceLayoutFocusEdge(true));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                            if sym.raw() == keysyms::KEY_End {
                                deferred = Some(KeyAction::SpaceLayoutFocusEdge(false));
                                repeat_candidate = None;
                                return FilterResult::Intercept(());
                            }
                        }
                    }
                    if shell_idle && st.desktop_key(latin_sym.raw(), mods.ctrl) {
                        return FilterResult::Intercept(());
                    }
                    if (st.shell.open_menu.is_some() || st.shell.center_open)
                        && sym.raw() == keysyms::KEY_Escape
                    {
                        st.shell.close_menus();
                        return FilterResult::Intercept(());
                    }
                    if st.shell.open_menu == Some(crate::shell::TopMenu::Input) {
                        let direction = match sym.raw() {
                            keysyms::KEY_Down => Some(1),
                            keysyms::KEY_Up => Some(-1),
                            keysyms::KEY_Return | keysyms::KEY_KP_Enter => Some(0),
                            _ => None,
                        };
                        if let Some(direction) = direction {
                            if let Some(action) = st.shell.input_menu_key(direction) {
                                deferred = Some(KeyAction::Shell(action));
                            }
                            return FilterResult::Intercept(());
                        }
                    }
                    if matches!(
                        st.shell.open_menu,
                        Some(crate::shell::TopMenu::Client(_) | crate::shell::TopMenu::Tray(_))
                    ) {
                        let direction = match sym.raw() {
                            keysyms::KEY_Down => Some(1),
                            keysyms::KEY_Up => Some(-1),
                            keysyms::KEY_Right => Some(2),
                            keysyms::KEY_Left => Some(-2),
                            keysyms::KEY_Return | keysyms::KEY_KP_Enter => Some(0),
                            _ => None,
                        };
                        if let Some(direction) = direction {
                            if let Some(action) = st.shell.client_menu_key(direction) {
                                deferred = Some(KeyAction::Shell(action));
                            }
                            return FilterResult::Intercept(());
                        }
                    }

                    if mods.logo {
                        if mods.shift && matches!(latin_sym.raw(), keysyms::KEY_r | keysyms::KEY_R)
                        {
                            deferred = Some(KeyAction::Shell(ShellClickAction::HotReloadShell));
                            return FilterResult::Intercept(());
                        }
                        match latin_sym.raw() {
                            keysyms::KEY_equal | keysyms::KEY_plus | keysyms::KEY_minus => {
                                deferred =
                                    Some(KeyAction::Shell(ShellClickAction::CycleHiDpiScale));
                                return FilterResult::Intercept(());
                            }
                            _ => {}
                        }
                    }

                    if st.edit_builtin_key(sym, latin_sym, mods.ctrl, mods.shift, &mut deferred) {
                        return FilterResult::Intercept(());
                    }

                    if let Some(top_win) = st.windows.iter_mut().rev().find(|w| w.is_visible()) {
                        match top_win.backend {
                            WindowBackend::Builtin(BuiltinWindowKind::QuickNotes) => {
                                match sym.raw() {
                                    keysyms::KEY_BackSpace => {
                                        st.notes_buffer.pop();
                                        top_win.dirty = true;
                                        return FilterResult::Intercept(());
                                    }
                                    keysyms::KEY_Return | keysyms::KEY_KP_Enter => {
                                        st.notes_buffer.push('\n');
                                        top_win.dirty = true;
                                        return FilterResult::Intercept(());
                                    }
                                    _ => {
                                        if let Some(ch) = sym.key_char() {
                                            if !ch.is_control() {
                                                st.notes_buffer.push(ch);
                                                top_win.dirty = true;
                                                return FilterResult::Intercept(());
                                            }
                                        }
                                    }
                                }
                            }
                            WindowBackend::Builtin(BuiltinWindowKind::ShortcutsGuide) => {
                                let ch = top_win.height as f32;
                                let input_sc = st.keyboard_config.switch().label();
                                match st.shortcuts_guide.on_key(
                                    sym,
                                    latin_sym,
                                    mods.ctrl,
                                    mods.shift,
                                    ch,
                                    &st.keybindings,
                                    input_sc,
                                ) {
                                    crate::shortcuts_guide::KeyOutcome::Repaint => {
                                        top_win.dirty = true;
                                        return FilterResult::Intercept(());
                                    }
                                    crate::shortcuts_guide::KeyOutcome::CloseWindow => {
                                        deferred = Some(KeyAction::CloseTop);
                                        repeat_candidate = None;
                                        return FilterResult::Intercept(());
                                    }
                                    crate::shortcuts_guide::KeyOutcome::Ignored => {}
                                }
                            }
                            _ => {}
                        }
                    }

                    FilterResult::Forward
                },
            )
            .is_some();
        if intercepted && key_state == KeyState::Released {
            self.clear_forwarded_pressed_key(keycode, serial, time, is_modifier);
        }
        if intercepted || deferred.is_some() || super_tapped {
            self.needs_redraw = true;
        }

        if deferred.is_none() {
            if let Some(candidate) = repeat_candidate {
                self.arm_key_repeat(candidate);
            }
        }

        // Любое другое действие (Mission Control, запись экрана, сочетание) закрывает кольцо
        if self.shell.ring.is_some()
            && deferred.as_ref().is_some_and(|a| {
                !matches!(
                    a,
                    KeyAction::Ring(_)
                        | KeyAction::Audio(_)
                        | KeyAction::Screenshot { shift: false, .. }
                )
            })
        {
            self.close_ring();
        }
        let silent_key_action = matches!(
            &deferred,
            Some(
                KeyAction::Lock
                    | KeyAction::Unlock
                    | KeyAction::Auth(_)
                    | KeyAction::Audio(_)
                    | KeyAction::Screenshot { .. }
                    | KeyAction::SwitchVt(_)
            )
        );
        match deferred {
            Some(KeyAction::Ring(key)) => self.ring_key(key),
            Some(KeyAction::Audio(key)) => {
                self.handle_audio_key(key);
                if let Some(candidate) = repeat_candidate {
                    self.arm_key_repeat(candidate);
                }
            }
            Some(KeyAction::Lock) => self.lock_session(),
            Some(KeyAction::Unlock) => self.lock_submit(),
            Some(KeyAction::Auth(cmd)) => self.auth_command(cmd),
            Some(KeyAction::SwitcherStep { reverse }) => self.switcher_step(reverse),
            Some(KeyAction::SwitcherCommit) => self.switcher_commit(),
            Some(KeyAction::CycleAppWindows { reverse }) => self.cycle_app_windows(reverse),
            Some(KeyAction::Space { delta, carry }) => {
                let moved = self.space_step(delta, carry);
                if self.mission_open() {
                    self.relayout_mission();
                } else {
                    self.show_space_banner(moved);
                }
            }
            Some(KeyAction::SpaceJump { target, carry }) => {
                let moved = self.space_jump(target, carry);
                self.show_space_banner(moved);
            }
            Some(KeyAction::Mission {
                focus_hover,
                close_only,
            }) => {
                if !self.mission_open() {
                    if !close_only {
                        self.open_mission();
                    }
                } else {
                    let hover = self.mission.as_ref().and_then(|m| match m.hover {
                        Some(crate::mission::Hit::Window(id)) if focus_hover => Some(id),
                        _ => None,
                    });
                    self.close_mission(hover);
                }
            }
            Some(KeyAction::SwitchVt(vt)) => self.switch_vt(vt),
            Some(KeyAction::ScreenRecorder) => self.toggle_screen_recorder(),
            Some(KeyAction::ScreenRecorderStart) => self.trigger_screencast_start(),
            // Any shortcut while selecting (Esc too) ends the selection first
            Some(KeyAction::Screenshot { .. }) if self.screenshot_select.is_some() => {
                self.cancel_screenshot_selection()
            }
            Some(KeyAction::Screenshot { shift: true, .. }) => self.start_screenshot_selection(),
            Some(KeyAction::Screenshot { alt: true, .. }) => {
                match self.window_target(|w| w.activated) {
                    Some(target) => self.take_screenshot(target),
                    None => self.take_screenshot(crate::screenshot::Target::Screen),
                }
            }
            Some(KeyAction::Screenshot { .. }) => {
                self.take_screenshot(crate::screenshot::Target::Screen)
            }
            Some(KeyAction::SwitcherCancel) => {
                self.shell.switcher = None;
                self.consume_held_switcher_modifiers();
                self.refresh_focus();
            }
            Some(KeyAction::Shell(act)) => self.execute_shell_action(act),
            Some(KeyAction::LarvisDesktop) => self.toggle_larvis_desktop(),
            // Larvis's desktop is not a window of the user: Cmd+W and Cmd+M leave it
            Some(KeyAction::CloseTop | KeyAction::MinimizeTop) if self.larvis_shown => {
                self.leave_larvis_desktop()
            }
            Some(
                KeyAction::ToggleFullscreenTop
                | KeyAction::Tile(_)
                | KeyAction::SpaceModeCycle
                | KeyAction::SpaceLayoutFocus(_)
                | KeyAction::SpaceLayoutFocusEdge(_)
                | KeyAction::SpaceLayoutSwap(_)
                | KeyAction::SpaceLayoutEqualize
                | KeyAction::SpaceLayoutCycleWidth
                | KeyAction::DropShelfToggle
                | KeyAction::PipToggle
                | KeyAction::PipGhostToggle,
            ) if self.larvis_shown => {}
            Some(KeyAction::Tile(dir)) => {
                self.tile_front_step(dir);
                if self.shell.scratch_open {
                    self.arm_key_repeat(crate::key_repeat::Candidate::scratch_resize(dir));
                } else if self.current_space_managed() {
                    self.arm_key_repeat(crate::key_repeat::Candidate::space_layout_resize(dir));
                }
            }
            Some(KeyAction::Picker(mode)) => self.open_picker(mode),
            Some(KeyAction::ScratchToggle) => self.toggle_scratch(),
            Some(KeyAction::ScratchMove) => self.scratch_move_focused(),
            Some(KeyAction::ScratchFocus(dir)) => self.scratch_focus_dir(dir),
            Some(KeyAction::ScratchSwap(dir)) => self.scratch_swap_dir(dir),
            Some(KeyAction::ScratchEqualize) => self.scratch_equalize(),
            Some(KeyAction::SpaceModeCycle) => self.cycle_current_space_mode(),
            Some(KeyAction::SpaceLayoutFocus(dir)) => self.space_layout_focus_dir(dir),
            Some(KeyAction::SpaceLayoutFocusEdge(first)) => self.space_layout_focus_edge(first),
            Some(KeyAction::SpaceLayoutSwap(dir)) => self.space_layout_swap_dir(dir),
            Some(KeyAction::SpaceLayoutEqualize) => self.space_layout_equalize(),
            Some(KeyAction::SpaceLayoutCycleWidth) => self.space_layout_cycle_tape_width(),
            Some(KeyAction::DropShelfToggle) => self.toggle_drop_shelf(),
            Some(KeyAction::PipToggle) => self.toggle_focused_pip(),
            Some(KeyAction::PipGhostToggle) => self.toggle_focused_pip_ghost(),
            Some(KeyAction::CloseTop) => self.close_top_window(),
            Some(KeyAction::MinimizeTop) => {
                if let Some(pos) = self.windows.iter().rposition(|w| w.is_visible()) {
                    let was_scratch = self.windows[pos].space == crate::scratch::SCRATCH_SPACE;
                    self.minimize_window(pos);
                    if was_scratch {
                        let ids = self.scratch_tiled();
                        let area = self.scratch_area();
                        self.scratch_apply(&ids, area);
                    }
                }
            }
            Some(KeyAction::ToggleFullscreenTop) => {
                if let Some(i) = self.windows.iter().rposition(|w| w.is_visible()) {
                    if self.windows[i].pip {
                        let id = self.windows[i].id;
                        let _ = self.set_window_pip_state(id, false, false, true);
                    } else {
                        let r = self.window_monitor(i);
                        self.windows[i].resize_anchor = None;
                        let on = !self.windows[i].fullscreen;
                        self.set_window_fullscreen(i, on, r);
                    }
                    self.refresh_focus();
                }
            }
            None => {}
        }
        if !silent_key_action {
            self.emit_typing_key_sound(keycode, key_state);
        }
        if is_super && self.has_visible_ghost_pip() {
            self.refresh_pointer_focus();
            self.needs_redraw = true;
        }
        if self.sticky_keys
            && !is_modifier
            && key_state == KeyState::Pressed
            && self.shell.switcher.is_none()
        {
            self.release_latched_modifiers(time);
        }
        if super_tapped {
            self.super_tapped();
        }
        self.sync_modal_keyboard_focus();
    }

    pub(crate) fn edit_builtin_key(
        &mut self,
        sym: smithay::input::keyboard::Keysym,
        latin_sym: smithay::input::keyboard::Keysym,
        ctrl: bool,
        shift: bool,
        deferred: &mut Option<KeyAction>,
    ) -> bool {
        if self.shell.launchpad.is_some() {
            let registry = &self.app_registry;
            let lp = self.shell.launchpad.as_mut().unwrap();
            match sym.raw() {
                keysyms::KEY_Escape => self.shell.launchpad = None,
                keysyms::KEY_Left | keysyms::KEY_Right if lp.input.is_empty() => {
                    if sym.raw() == keysyms::KEY_Left {
                        lp.set_page(lp.page.saturating_sub(1));
                    } else {
                        lp.set_page(lp.page + 1);
                    }
                }
                keysyms::KEY_Return | keysyms::KEY_KP_Enter => {
                    if let Some(&app) = lp.apps.first() {
                        *deferred = Some(KeyAction::Shell(ShellClickAction::LaunchpadLaunch(app)));
                    }
                    self.shell.launchpad = None;
                }
                raw => {
                    let utf8 = sym.key_char().map(String::from);
                    let key = if ctrl { latin_sym.raw() } else { raw };
                    match lp.input.key(key, utf8.as_deref(), ctrl, shift) {
                        feather_ui::input::Edit::Changed => {
                            let q = lp.input.text().to_owned();
                            lp.set_query(registry, q);
                        }
                        feather_ui::input::Edit::Moved => lp.mark_search_dirty(),
                        feather_ui::input::Edit::Ignored => {}
                    }
                }
            }
            return true;
        }

        if self.shell.spotlight_open {
            match sym.raw() {
                keysyms::KEY_Escape => {
                    self.shell.spotlight_open = false;
                    self.shell.leave_picker();
                    self.shell.overlay_dirty = true;
                    self.shell.topbar_dirty = true;
                }
                keysyms::KEY_Up | keysyms::KEY_Down | keysyms::KEY_Left | keysyms::KEY_Right
                    if self.shell.spotlight_mode == crate::shell::SpotlightMode::Emoji =>
                {
                    let last = self.shell.spotlight_hits.len().saturating_sub(1);
                    let at = self.shell.spotlight_selected.min(last);
                    let cols = crate::clipboard::EMOJI_COLUMNS;
                    self.shell.spotlight_selected = match sym.raw() {
                        keysyms::KEY_Left => at.saturating_sub(1),
                        keysyms::KEY_Right => (at + 1).min(last),
                        keysyms::KEY_Up => at.saturating_sub(cols),
                        _ => (at + cols).min(last),
                    };
                    self.shell.overlay_dirty = true;
                }
                keysyms::KEY_Up => {
                    self.shell.spotlight_selected = self.shell.spotlight_selected.saturating_sub(1);
                    self.shell.sync_spotlight_scroll();
                    self.shell.overlay_dirty = true;
                }
                keysyms::KEY_Down => {
                    let count = self.shell.spotlight_hits.len();
                    if count > 0 {
                        self.shell.spotlight_selected =
                            (self.shell.spotlight_selected + 1).min(count - 1);
                    }
                    self.shell.sync_spotlight_scroll();
                    self.shell.overlay_dirty = true;
                }
                keysyms::KEY_Return => {
                    let results = &self.shell.spotlight_hits;
                    let sel = self
                        .shell
                        .spotlight_selected
                        .min(results.len().saturating_sub(1));
                    if let Some(hit) = results.get(sel) {
                        *deferred = Some(KeyAction::Shell(hit.action.clone()));
                    }
                    self.shell.spotlight_open = false;
                    self.shell.spotlight_query.clear();
                    self.shell.leave_picker();
                    self.shell.overlay_dirty = true;
                    self.shell.topbar_dirty = true;
                }
                raw => {
                    // Field keys: caret, Shift-selection, Ctrl+A, words, Backspace/Delete
                    let utf8 = sym.key_char().map(String::from);
                    let key = if ctrl { latin_sym.raw() } else { raw };
                    let sh = &mut self.shell;
                    if sh.spotlight_input.text() != sh.spotlight_query {
                        sh.spotlight_input.set(&sh.spotlight_query);
                    }
                    match sh.spotlight_input.key(key, utf8.as_deref(), ctrl, shift) {
                        feather_ui::input::Edit::Changed => {
                            sh.spotlight_query = sh.spotlight_input.text().to_owned();
                            sh.spotlight_selected = 0;
                            sh.overlay_dirty = true;
                            self.spotlight_query_changed();
                        }
                        feather_ui::input::Edit::Moved => sh.overlay_dirty = true,
                        feather_ui::input::Edit::Ignored => {}
                    }
                }
            }
            return true;
        }

        if self.system_settings.editing()
            && self
                .windows
                .iter()
                .rev()
                .find(|w| w.is_visible())
                .is_some_and(|w| {
                    matches!(
                        w.backend,
                        WindowBackend::Builtin(BuiltinWindowKind::SystemSettings)
                    )
                })
        {
            if let Some(action) = self.system_settings.edit_key(
                if ctrl { latin_sym.raw() } else { sym.raw() },
                sym.key_char(),
                ctrl,
                shift,
            ) {
                *deferred = Some(KeyAction::Shell(ShellClickAction::SystemSettings(action)));
            }
            self.mark_settings_dirty();
            self.needs_redraw = true;
            return true;
        }
        false
    }

    fn switcher_step(&mut self, reverse: bool) {
        if self.shell.switcher.is_some() {
            self.shell.switcher_step(if reverse { -1 } else { 1 });
            return;
        }
        let items = self.switcher_items();
        if items.is_empty() {
            return;
        }
        self.clear_all_forwarded_pressed_keys();
        self.shell.close_menus();
        self.shell.open_switcher(items, reverse);
        self.refresh_focus();
        let opened_at = self.shell.switcher.as_ref().unwrap().opened_at;
        let _ = self.loop_handle.insert_source(
            smithay::reexports::calloop::timer::Timer::from_duration(SWITCHER_SHOW_DELAY),
            move |_, _, state| {
                if let Some(sw) = state
                    .shell
                    .switcher
                    .as_mut()
                    .filter(|sw| sw.opened_at == opened_at)
                {
                    sw.visible = true;
                    state.shell.switcher_dirty = true;
                    state.needs_redraw = true;
                }
                smithay::reexports::calloop::timer::TimeoutAction::Drop
            },
        );
    }

    fn switcher_commit(&mut self) {
        // Resolve through a live window: unknown-app group ids and registry indices can
        // change while Alt is held. A closed selection must never launch an application.
        let selected_id = self
            .shell
            .switcher
            .as_ref()
            .and_then(|sw| sw.items.get(sw.selected))
            .map(|item| item.window_id);
        let target = selected_id
            .and_then(|id| self.windows.iter().find(|w| w.mapped && w.id == id))
            .map(|w| self.app_key(w));
        if self.shell.switcher.take().is_some() {
            self.consume_held_switcher_modifiers();
            self.pointer_focus_dirty = true;
            self.needs_redraw = true;
            if let Some(key) = target {
                if let Some(id) = selected_id {
                    if let Some(w) = self
                        .windows
                        .iter_mut()
                        .find(|w| w.mapped && w.id == id && w.minimized)
                    {
                        w.minimized = false;
                        w.auto_minimized = false;
                        w.space = self.spaces.current;
                        w.off_space = false;
                    }
                }
                self.unfocus_desktop();
                self.activate_app(key);
            } else {
                self.refresh_focus();
            }
        }
    }

    /// Like macOS Cmd+`: forward raises the app's bottom-most window, so repeating it
    /// walks through all of them; Shift sends the front one behind its siblings.
    fn cycle_app_windows(&mut self, reverse: bool) {
        let Some(top) = self.windows.iter().rposition(|w| w.is_visible()) else {
            return;
        };
        let key = self.app_key(&self.windows[top]);
        let same: Vec<bool> = self
            .windows
            .iter()
            .map(|w| w.is_visible() && self.app_key(w) == key)
            .collect();
        let mut order: Vec<usize> = (0..self.windows.len()).collect();
        if !cycle_stack(&mut order, |i| same[*i], reverse) {
            return;
        }
        let mut old: Vec<Option<crate::window::ManagedWindow>> = std::mem::take(&mut self.windows)
            .into_iter()
            .map(Some)
            .collect();
        self.windows = order.into_iter().filter_map(|i| old[i].take()).collect();
        self.consume_held_switcher_modifiers();
        self.unfocus_desktop();
        self.refresh_focus();
        self.needs_redraw = true;
    }

    /// Auto-hide Dock: the bottom edge brings it, leaving its area sends it away (not while
    /// its menu is open or an icon is being dragged onto it)
    pub(crate) fn dock_autohide_motion(&mut self, x: f64, y: f64) {
        if !crate::theme::dock_autohide()
            || !self.dock_interactive()
            || self.active_constraint.is_some()
        {
            return;
        }
        // Distance from the Dock's screen edge, and how deep its bar reaches
        let (w, h) = (self.shell.screen_w as f64, self.shell.screen_h as f64);
        let dist = match crate::theme::dock_edge() {
            crate::theme::DockEdge::Bottom => h - y,
            crate::theme::DockEdge::Left => x,
            crate::theme::DockEdge::Right => w - x,
        };
        let depth = (crate::theme::dock_icon() * 1.5) as f64 + 40.0;
        let busy = self.shell.dock_menu.is_some()
            || self.icon_drag.as_ref().is_some_and(|d| d.active) && dist < depth;
        let hidden = if self.shell.dock_hidden {
            dist > 2.0
        } else {
            !busy && dist > depth
        };
        if hidden != self.shell.dock_hidden {
            self.shell.dock_hidden = hidden;
            self.animations.set_dock_hidden(hidden);
            let topbar_shown = self.topbar_interactive();
            let dock_shown = self.dock_interactive();
            self.shell
                .update_pointer_hover_visible(x, y, topbar_shown, dock_shown);
            self.needs_redraw = true;
        }
    }

    fn run_hot_corner(&mut self, action: crate::hot_corners::HotAction) {
        use crate::hot_corners::HotAction as H;
        match action {
            H::None => return,
            H::MissionControl => self.toggle_mission(),
            H::Launchpad => self.toggle_launchpad(),
            H::Desktop => self.execute_shell_action(ShellClickAction::MinimizeAllWindows),
            H::Notifications => self.shell.toggle_center(),
            H::Spotlight => {
                let open = !self.shell.spotlight_open;
                self.shell.close_menus();
                self.shell.spotlight_open = open;
                self.shell.overlay_dirty = true;
                self.refresh_focus();
            }
            H::Lock => self.lock_session(),
        }
        self.needs_redraw = true;
    }

    pub(crate) fn close_top_window(&mut self) {
        let Some(idx) = self.windows.iter().rposition(|w| w.is_visible()) else {
            return;
        };
        match self.windows[idx].backend {
            WindowBackend::Wayland(ref toplevel) => toplevel.send_close(),
            WindowBackend::Builtin(_) => {
                self.windows.remove(idx);
                self.refresh_focus();
            }
        }
        self.shell.topbar_dirty = true;
        self.shell.dock_dirty = true;
    }

    /// End-to-end tests inside our own nested compositor and test clients only
    /// (FEATHER_DEBUG_DND); the host never receives these events
    pub fn debug_pointer_motion(&mut self, x: f64, y: f64) {
        self.pointer_capture_suspended = false;
        let time = self.start_time.elapsed().as_millis() as u32;
        self.needs_redraw = true;
        self.on_pointer_motion((x, y).into(), time);
    }

    pub fn debug_pointer_button(&mut self, button: u32, pressed: bool) {
        self.pointer_capture_suspended = false;
        let time = self.start_time.elapsed().as_millis() as u32;
        self.needs_redraw = true;
        let state = if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };
        if pressed {
            self.pressed_buttons.push(button);
        }
        self.on_pointer_button(button, state, time);
    }

    pub(crate) fn set_compositor_cursor(&mut self, icon: CursorIcon) {
        if self.compositor_cursor != Some(icon)
            || !matches!(self.cursor.status, CursorImageStatus::Named(c) if c == icon)
        {
            self.compositor_cursor = Some(icon);
            self.apply_cursor(CursorImageStatus::Named(icon));
        }
    }

    pub(crate) fn clear_compositor_cursor(&mut self) {
        if self.compositor_cursor.take().is_some() {
            self.apply_cursor(CursorImageStatus::default_named());
        }
    }

    pub(crate) fn compositor_hover_cursor(&self, px: f64, py: f64) -> CursorIcon {
        if self.shell_takes_pointer(px, py) {
            return CursorIcon::Default;
        }
        for w in crate::render::scene_windows_front_to_back(&self.windows) {
            if !w.is_visible() || self.pip_is_ghosted(w) {
                continue;
            }
            if self.shell.scratch_open && w.space != crate::scratch::SCRATCH_SPACE {
                break;
            }
            if w.contains_point(px, py) || w.resize_edges_at(px, py).is_some() {
                return w
                    .resize_edges_at(px, py)
                    .map(cursor_for_edges)
                    .unwrap_or(CursorIcon::Default);
            }
        }
        CursorIcon::Default
    }

    pub(crate) fn on_pointer_motion(&mut self, pos: Point<f64, Logical>, time: u32) {
        let pos = self.constrained_position(pos);
        if self.pointer_locked() {
            return;
        }
        if !self.on_pointer_motion_unlocked(pos, time) {
            self.pointer.clone().frame(self);
        }
    }

    fn on_pointer_motion_unlocked(&mut self, pos: Point<f64, Logical>, time: u32) -> bool {
        if self.pointer_location != pos
            && (self.backend.is_drm() || (self.larvis_desktop && !self.larvis_manual_input))
        {
            self.needs_redraw = true;
        }
        self.pointer_location = pos;
        if self.lock.active {
            if !self.lock.external()
                && self
                    .lock
                    .motion(pos.x, pos.y, (self.shell.screen_w, self.shell.screen_h))
            {
                self.needs_redraw = true;
            }
            self.refresh_focus();
            let under = self.surface_under_pointer(pos.x, pos.y);
            let pointer = self.pointer.clone();
            pointer.motion(
                self,
                under,
                &MotionEvent {
                    location: pos,
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
            pointer.frame(self);
            return true;
        }
        if self.drop_shelf_motion() {
            return false;
        }
        if self.mission_open() {
            self.mission_motion(pos.x, pos.y);
            // The Dock stays usable (magnification follows the pointer)
            self.shell.update_pointer_hover(pos.x, pos.y);
            if self.shell.dock_dirty || self.shell.overlay_dirty || self.shell.topbar_dirty {
                self.needs_redraw = true;
            }
            self.set_compositor_cursor(CursorIcon::Default);
            self.pointer_focus_dirty = true;
            if self.pointer.is_grabbed() {
                let pointer = self.pointer.clone();
                pointer.motion(
                    self,
                    None,
                    &MotionEvent {
                        location: pos,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    },
                );
                pointer.frame(self);
                return true;
            }
            return false;
        }

        if self.shell.switcher.as_ref().is_some_and(|s| s.visible) {
            self.set_compositor_cursor(CursorIcon::Default);
            self.pointer_focus_dirty = true;
            return false;
        }
        if self.shell.ring.is_some() {
            self.ring_motion();
            self.set_compositor_cursor(CursorIcon::Default);
            self.pointer_focus_dirty = true;
            return false;
        }
        if self.system_settings.typing_volume_drag.is_some() {
            if let Some(action) = self.system_settings.typing_volume_motion(pos.x as f32) {
                self.apply_system_setting(action);
            }
            self.mark_settings_dirty();
            self.needs_redraw = true;
            return false;
        }
        if self.system_settings.audio_drag.is_some() {
            if let Some(action) = self.system_settings.audio_motion(pos.x as f32) {
                self.apply_system_setting(action);
            }
            self.mark_settings_dirty();
            self.needs_redraw = true;
            return false;
        }
        if self.screencast_motion() || self.screenshot_motion() || self.desktop_motion() {
            return false;
        }
        if self.shell.control_center_open && self.shell.cc.motion(pos.x as f32) {
            // The slider follows the pointer: a frame for every move
            self.needs_redraw = true;
            if let Some(v) = self.shell.cc.brightness_drag() {
                if let Some(b) = &self.brightness {
                    b.set(v);
                }
            }
            if let Some(action) = self.shell.cc.live_volume() {
                self.execute_shell_action(action);
            }
            self.shell.overlay_dirty = true;
            return false;
        }

        if let Some(drag) = self.active_drag {
            self.apply_drag(drag, pos);
            return false;
        }
        if self.icon_drag.is_some() {
            self.update_icon_drag();
            if self.icon_drag.as_ref().is_some_and(|d| d.active) {
                return false;
            }
        }
        self.dock_autohide_motion(pos.x, pos.y);
        let fullscreen_top_id =
            crate::render::top_window_on(&self.windows, self.primary_monitor_rect())
                .filter(|w| w.fullscreen)
                .map(|w| w.id);
        // Not while a button is held, a game captures the pointer, or a fullscreen window covers the screen
        if self.pressed_buttons.is_empty()
            && self.active_constraint.is_none()
            && fullscreen_top_id.is_none()
            && self.monitor_at(pos.x, pos.y).contains(0.0, 0.0)
        {
            let screen = (self.shell.screen_w as f64, self.shell.screen_h as f64);
            if let Some(action) = self.hot_corners.motion(pos.x, pos.y, screen) {
                self.run_hot_corner(action);
            }
        }

        let topbar_shown = self.topbar_interactive();
        let dock_shown = self.dock_interactive();
        if topbar_shown || dock_shown || self.shell.has_visible_overlay() {
            self.shell
                .update_pointer_hover_visible(pos.x, pos.y, topbar_shown, dock_shown);
            if self.shell.topbar_dirty || self.shell.overlay_dirty || self.shell.dock_dirty {
                self.needs_redraw = true;
            }
        }
        let super_held = self.keyboard.modifier_state().logo;
        for win in &mut self.windows {
            if win.is_visible() {
                let was = win.dirty;
                let covered_by_fullscreen =
                    fullscreen_top_id.is_some_and(|id| !win.pip && win.id != id);
                if covered_by_fullscreen || (win.pip && win.pip_ghost && !super_held) {
                    win.update_hover(-1e6, -1e6);
                } else {
                    win.update_hover(pos.x, pos.y);
                }
                if !was && win.dirty {
                    self.needs_redraw = true;
                }
            }
        }
        self.green_button_motion(pos.x, pos.y);
        self.settings_pointer_moved(pos.x, pos.y);
        if self
            .auth
            .motion((pos.x, pos.y), (self.shell.screen_w, self.shell.screen_h))
        {
            self.needs_redraw = true;
        }

        let under = self.surface_under_pointer(pos.x, pos.y);
        if under.is_some() {
            // Clear compositor-owned border cursor before entering a client surface; if the client
            // sets its own cursor on enter, SeatHandler::cursor_image applies it immediately.
            self.clear_compositor_cursor();
        }
        let pointer = self.pointer.clone();
        pointer.motion(
            self,
            under.clone(),
            &MotionEvent {
                location: pos,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
        if under.is_none() {
            // Apply AFTER pointer.motion(None): leaving a client surface makes Smithay reset the
            // seat cursor to Default inside pointer.motion, which otherwise wipes out resize icons.
            let icon = self.compositor_hover_cursor(pos.x, pos.y);
            self.set_compositor_cursor(icon);
        }
        true
    }

    fn apply_drag(&mut self, drag: DragOperation, pos: Point<f64, Logical>) {
        match drag {
            DragOperation::MoveWindow {
                win_id,
                start_cursor,
                start_pos,
            } => {
                let dx = (pos.x - start_cursor.0).round() as i32;
                let dy = (pos.y - start_cursor.1).round() as i32;
                // A maximized or tiled window lets go only once it is really dragged: a click
                // on its titlebar and the first half of a double click must not resize it
                if let Some(i) = self.windows.iter().position(|w| {
                    w.id == win_id && (w.maximized || w.tiled.is_some()) && !w.fullscreen
                }) {
                    if dx.abs().max(dy.abs()) < crate::tiling::DETACH_DISTANCE {
                        return;
                    }
                    let r = self.window_monitor(i);
                    let win = &mut self.windows[i];
                    if win.maximized {
                        win.unmaximize_on((pos.x, pos.y), r);
                    }
                    if win.tiled.is_some() {
                        win.untile_under((pos.x, pos.y), r);
                    }
                    self.active_drag = Some(DragOperation::MoveWindow {
                        win_id,
                        start_cursor: (pos.x, pos.y),
                        start_pos: (win.x, win.y),
                    });
                    self.tile_drag_motion(win_id, pos.x, pos.y);
                    self.needs_redraw = true;
                    return;
                }
                let is_pip = self.windows.iter().any(|w| w.id == win_id && w.pip);
                if !is_pip {
                    self.tile_drag_motion(win_id, pos.x, pos.y);
                    self.space_layout_drag_preview(win_id, pos.x, pos.y);
                }
                let r = self.monitor_at(pos.x, pos.y);
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == win_id) {
                    let top = if win.space == crate::scratch::SCRATCH_SPACE {
                        r.y
                    } else {
                        r.y + if r.x == 0 && r.y == 0 {
                            TOP_BAR_HEIGHT
                        } else {
                            0
                        }
                    };
                    let nx = start_pos.0 + dx;
                    let ny = (start_pos.1 + dy).max(top);
                    if win.x != nx || win.y != ny {
                        win.x = nx;
                        win.y = ny;
                        self.needs_redraw = true;
                    }
                }
            }
            DragOperation::ResizeWindow {
                win_id,
                start_cursor,
                start_rect: (x0, y0, w0, h0),
                edges,
            } => {
                let dx = (pos.x - start_cursor.0).round() as i32;
                let dy = (pos.y - start_cursor.1).round() as i32;
                if self.scratch_resize_drag(win_id, dx, dy, edges) {
                    return;
                }
                if self.space_layout_resize_drag(win_id, dx, dy, edges) {
                    return;
                }
                let r = self.monitor_at(pos.x, pos.y);
                let top = r.y
                    + if r.x == 0 && r.y == 0 {
                        TOP_BAR_HEIGHT
                    } else {
                        0
                    };
                let Some(win) = self.windows.iter_mut().find(|w| w.id == win_id) else {
                    return;
                };
                let (min, max) = win.size_limits();
                let w = resized_extent(w0, dx, edges.left, edges.right, min.0, max.0);
                let mut h = resized_extent(h0, dy, edges.top, edges.bottom, min.1, max.1);
                // The top edge stops at the top bar, the same for every kind of window
                if edges.top {
                    h = h.min(h0 + (y0 - top).max(0)).max(min.1);
                }
                // Built-in windows move at once; a client's frame follows its commit (`resize_anchor`)
                if win.is_builtin() {
                    if edges.left {
                        win.x = x0 + (w0 - w);
                    }
                    if edges.top {
                        win.y = y0 + (h0 - h);
                    }
                    self.needs_redraw = true;
                }
                win.resize_client(w, h);
            }
        }
    }

    /// The toplevel surface owning `surface` (through subsurfaces), and whether it is a popup
    pub(crate) fn owner_of_surface(&self, surface: &WlSurface) -> (Option<WlSurface>, bool) {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(popup) = self.popups.find_popup(&root) {
            return (find_popup_root_surface(&popup).ok(), true);
        }
        (Some(root), false)
    }

    /// Emulates popup grabs: a click outside of a window's popups closes them
    fn dismiss_popups_except(&mut self, keep_for: Option<&WlSurface>) {
        for win in &self.windows {
            let Some(surface) = win.wl_surface() else {
                continue;
            };
            if Some(surface) == keep_for {
                continue;
            }
            for (popup, _) in PopupManager::popups_for_surface(surface) {
                let _ = PopupManager::dismiss_popup(surface, &popup);
            }
        }
    }

    fn start_resize(&mut self, idx: usize, edges: Edges, allow_double_click: bool) {
        let pos = self.pointer_location;
        let win_id = self.windows[idx].id;
        if self.scratch_begin_resize(win_id, edges, allow_double_click) {
            return;
        }
        if self.space_layout_begin_resize(win_id, edges, allow_double_click) {
            return;
        }
        let win = &mut self.windows[idx];
        if win.space == crate::scratch::SCRATCH_SPACE || win.managed_layout {
            win.set_resizing(true);
            win.resize_anchor = None;
        } else {
            win.forget_tile();
            win.set_resizing(true);
            win.resize_anchor = Some(ResizeAnchor {
                edges,
                right: win.x + win.width,
                bottom: win.y + win.total_height(),
            });
        }
        let start_rect = (win.x, win.y, win.width, win.height);
        self.set_compositor_cursor(cursor_for_edges(edges));
        self.active_drag = Some(DragOperation::ResizeWindow {
            win_id,
            start_cursor: (pos.x, pos.y),
            start_rect,
            edges,
        });
    }

    fn start_move(&mut self, idx: usize) {
        let pos = self.pointer_location;
        let win = &mut self.windows[idx];
        win.resize_anchor = None;
        self.active_drag = Some(DragOperation::MoveWindow {
            win_id: win.id,
            start_cursor: (pos.x, pos.y),
            start_pos: (win.x, win.y),
        });
    }

    pub(crate) fn on_pointer_button(&mut self, button: u32, btn_state: ButtonState, time: u32) {
        if btn_state == ButtonState::Pressed {
            // Super+щелчок и Super+перетаскивание — не тап
            self.super_tap.spoil();
        }
        self.cancel_key_repeat();
        self.cancel_green_hover();
        let mut from_mission_dock = false;
        if self.mission_open()
            && !self.lock.active
            && !(btn_state == ButtonState::Released && self.pointer.is_grabbed())
        {
            let (x, y) = (self.pointer_location.x, self.pointer_location.y);
            if self
                .drop_shelf
                .contains(x, y, (self.shell.screen_w, self.shell.screen_h))
                || (btn_state == ButtonState::Released
                    && button == BTN_LEFT
                    && self.drop_shelf_release())
            {
                if btn_state == ButtonState::Pressed {
                    if !self.pressed_buttons.contains(&button) {
                        self.pressed_buttons.push(button);
                    }
                    if self.drop_shelf_press(button == BTN_LEFT) {
                        self.consumed_buttons.push(button);
                    }
                } else {
                    self.pressed_buttons.retain(|&b| b != button);
                    self.consumed_buttons.retain(|&b| b != button);
                }
                return;
            }
            if btn_state == ButtonState::Pressed && self.shell.dock_contains(x, y) {
                // A Dock click leaves Mission Control and works as usual
                self.close_mission(None);
                from_mission_dock = true;
            } else {
                if button == BTN_LEFT {
                    self.mission_button(btn_state == ButtonState::Pressed, x, y);
                }
                return;
            }
        }
        if self.lock.active {
            if self.lock.external() {
                if btn_state == ButtonState::Pressed {
                    if !self.pressed_buttons.contains(&button) {
                        self.pressed_buttons.push(button);
                    }
                } else {
                    self.pressed_buttons.retain(|held| *held != button);
                }
                let pointer = self.pointer.clone();
                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: btn_state,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    },
                );
                pointer.frame(self);
            } else if button == BTN_LEFT && btn_state == ButtonState::Pressed {
                let (x, y) = (self.pointer_location.x, self.pointer_location.y);
                let act = self.lock.click_action(
                    &mut self.fonts,
                    x,
                    y,
                    (self.shell.screen_w, self.shell.screen_h),
                    self.keyboard.modifier_state().shift,
                );
                self.needs_redraw = true;
                self.handle_lock_click_action(act);
            }
            return;
        }

        // A release of a press that started before the selection still belongs to the client
        let earlier_press =
            btn_state == ButtonState::Released && self.pressed_buttons.contains(&button);
        if !earlier_press
            && (self.screencast_button(button == BTN_LEFT, btn_state == ButtonState::Pressed)
                || self.screenshot_button(button == BTN_LEFT, btn_state == ButtonState::Pressed))
        {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        let pos = self.pointer_location;
        let pointer = self.pointer.clone();
        let event = ButtonEvent {
            button,
            state: btn_state,
            serial,
            time,
        };

        // Кольцо программ над всем: щелчок по сектору переходит, мимо — закрывает
        if btn_state == ButtonState::Pressed && self.shell.ring.is_some() {
            if !self.pressed_buttons.contains(&button) {
                self.pressed_buttons.push(button);
            }
            self.consumed_buttons.push(button);
            self.ring_button(button == BTN_LEFT);
            return;
        }
        // A panel or launcher of another desktop in front of everything: the press is its own
        if btn_state == ButtonState::Pressed && !self.shell.layers.is_empty() {
            let target = self.layer_button(pos.x, pos.y);
            self.layer_focus_on_press(target.clone());
            if target.is_some() {
                if !self.pressed_buttons.contains(&button) {
                    self.pressed_buttons.push(button);
                }
                self.refresh_pointer_focus();
                pointer.button(self, &event);
                pointer.frame(self);
                return;
            }
        }
        // Modal password dialog: every press is swallowed; its release is consumed below.
        if btn_state == ButtonState::Pressed && self.auth.is_open() {
            if button == BTN_LEFT {
                if let Some(cmd) = self
                    .auth
                    .click((pos.x, pos.y), (self.shell.screen_w, self.shell.screen_h))
                {
                    self.auth_command(cmd);
                }
            }
            self.consumed_buttons.push(button);
            self.needs_redraw = true;
            return;
        }
        if btn_state == ButtonState::Released {
            if button == BTN_LEFT {
                if let Some(action) = self.system_settings.audio_release() {
                    self.apply_system_setting(action);
                }
                if self.system_settings.typing_volume_release().is_some() {
                    self.save_settings();
                    if self.keyboard_config.typing_volume > 0 {
                        self.typing_sound.preview(
                            self.keyboard_config.typing_profile,
                            self.keyboard_config.typing_volume,
                        );
                    }
                }
                if let Some(action) = self.shell.cc.release() {
                    self.shell.overlay_dirty = true;
                    self.execute_shell_action(action);
                }
                self.desktop_release();
                let _ = self.drop_shelf_release();
            }
            self.pressed_buttons.retain(|&b| b != button);
            let drag = self.active_drag.take();
            if let Some(DragOperation::ResizeWindow { win_id, .. }) = drag {
                if let Some(win) = self.windows.iter().find(|w| w.id == win_id) {
                    win.set_resizing(false);
                }
                self.scratch_end_resize();
                self.space_layout_end_resize();
            }
            if let Some(DragOperation::MoveWindow { win_id, .. }) = drag {
                if !self.snap_pip_after_move(win_id) {
                    self.tile_drag_finish(win_id);
                    self.scratch_drop(win_id);
                    self.space_layout_drop(win_id);
                }
            }
            let was_dragging = drag.is_some();
            if was_dragging {
                self.window_memory_changed();
            }
            // Don't send a release for a press the client never saw
            if let Some(i) = self.consumed_buttons.iter().position(|&b| b == button) {
                self.consumed_buttons.swap_remove(i);
            } else {
                pointer.button(self, &event);
                pointer.frame(self);
            }
            if button == BTN_LEFT && self.icon_drag.is_some() {
                self.finish_icon_press();
            }
            if self.active_constraint.is_some() {
                self.sync_pointer_constraint();
            }
            if was_dragging
                || (self.pressed_buttons.is_empty()
                    && !self.pointer_locked()
                    && !self
                        .surface_under_pointer(pos.x, pos.y)
                        .is_some_and(|(s, _)| {
                            crate::xwayland::is_xwayland_surface(&s)
                                && self.pointer.current_focus().as_ref() == Some(&s)
                        }))
            {
                // Re-enter the surface now under the cursor with fresh coordinates
                self.pointer_focus_dirty = true;
            }
            return;
        }
        // A release we never got (e.g. the host stole the pointer) must not leave stale state
        // behind, otherwise the *next* release would be swallowed and the client stays grabbed.
        self.consumed_buttons.retain(|&b| b != button);
        if !self.pressed_buttons.contains(&button) {
            self.pressed_buttons.push(button);
        }
        self.user_interacted = true;
        if self.shell.switcher.as_ref().is_some_and(|s| s.visible) {
            self.consumed_buttons.push(button);
            if button == BTN_LEFT {
                if let Some(index) = self.shell.switcher_hit(pos.x, pos.y) {
                    self.shell.switcher.as_mut().unwrap().selected = index;
                    self.switcher_commit();
                    return;
                }
            }
            self.shell.switcher = None;
            self.consume_held_switcher_modifiers();
            self.refresh_focus();
            return;
        }
        if button != BTN_LEFT && self.shell.control_center_open {
            self.consumed_buttons.push(button);
            return;
        }
        self.sync_pointer_constraint();
        if self.pointer_locked() {
            pointer.button(self, &event);
            pointer.frame(self);
            return;
        }
        if self.pressed_buttons.len() == 1 {
            // Make sure the press goes to the surface really under the cursor right now
            self.refresh_pointer_focus();
        }

        let primary = self.primary_monitor_rect();
        if !primary.contains(pos.x, pos.y) && self.shell.launchpad.is_some() {
            self.shell.launchpad = None;
            self.needs_redraw = true;
        }
        let topbar_shown = self.topbar_interactive();
        let dock_shown = self.dock_interactive() || from_mission_dock;
        if topbar_shown {
            if let Some((item, _)) = self
                .shell
                .tray_hit(pos.x, pos.y)
                .map(|(i, r)| (i.clone(), r))
            {
                let action = match button {
                    BTN_LEFT if !item.menu_only => crate::tray::Action::Activate,
                    0x112 => crate::tray::Action::Secondary,
                    _ => crate::tray::Action::Context,
                };
                self.consumed_buttons.push(button);
                self.execute_shell_action(ShellClickAction::Tray {
                    key: item.key,
                    action,
                    x: pos.x as i32,
                    y: pos.y as i32,
                });
                return;
            }
        }
        // Middle click on a Dock app: another copy of it
        if dock_shown && button == 0x112 && self.shell.dock_menu.is_none() {
            if let Some((DockTarget::App(i), _)) = self.shell.dock_target_at(pos.x, pos.y) {
                self.consumed_buttons.push(button);
                self.launch_app_instance(i);
                return;
            }
        }
        // Right click on a Dock icon: its context menu
        if dock_shown && button == BTN_RIGHT && self.shell.dock_menu.is_none() {
            if let Some((target, anchor)) = self.shell.dock_target_at(pos.x, pos.y) {
                self.consumed_buttons.push(button);
                self.open_dock_menu_for(target, anchor);
                return;
            }
            if self.shell.dock_contains(pos.x, pos.y) {
                self.consumed_buttons.push(button);
                self.open_dock_background_menu();
                return;
            }
        }

        // Launchpad covers the desktop; the menu bar and the Dock stay usable above it
        // Launchpad hides the menu bar; only the Dock stays usable above it
        let over_chrome = (dock_shown && self.shell.dock_target_at(pos.x, pos.y).is_some())
            || self
                .drop_shelf
                .contains(pos.x, pos.y, (self.shell.screen_w, self.shell.screen_h));
        if self.shell.launchpad.is_some() && !over_chrome && self.shell.dock_menu.is_none() {
            self.consumed_buttons.push(button);
            let hit = self
                .shell
                .launchpad
                .as_ref()
                .map(|l| l.hit(pos.x as f32, pos.y as f32));
            match hit {
                Some(LaunchpadHit::App(app)) if button == BTN_LEFT => {
                    let entry = &self.app_registry.apps[app];
                    let click = ShellClickAction::LaunchpadLaunch(app);
                    let (icon, label) = (AppIcon::of(entry), entry.name.clone());
                    self.begin_icon_press(DragSource::Launchpad { app }, icon, label, click);
                }
                Some(LaunchpadHit::Dot(page)) => {
                    if let Some(l) = self.shell.launchpad.as_mut() {
                        l.set_page(page);
                    }
                }
                Some(LaunchpadHit::Search) => {
                    let shift = self.keyboard.modifier_state().shift;
                    if let Some(l) = self.shell.launchpad.as_mut() {
                        l.focus_search(true);
                        l.click_search(&mut self.fonts, pos.x as f32, shift);
                    }
                }
                _ => {
                    tracing::debug!("Launchpad закрыт кликом по фону");
                    self.shell.launchpad = None
                }
            }
            return;
        }

        if button == BTN_LEFT
            && self.shell.control_center_open
            && self.shell.cc.page == crate::control_panel::Page::Password
        {
            let panel = self.shell.control_panel_rect();
            self.shell.cc.click_password(
                panel,
                pos.x as f32,
                pos.y as f32,
                &mut self.fonts,
                self.keyboard.modifier_state().shift,
            );
        }
        if topbar_shown && button == BTN_RIGHT && self.shell.topbar_pip_hit(pos.x, pos.y) {
            self.consumed_buttons.push(button);
            self.pointer_focus_dirty = true;
            self.shell.close_menus();
            self.execute_shell_action(ShellClickAction::TopbarPipClick(false));
            return;
        }
        if topbar_shown
            || dock_shown
            || self.shell.has_open_panel()
            || !self.shell.toasts.is_empty()
        {
            if let Some(action) = self.shell.handle_pointer_click_visible(
                pos.x,
                pos.y,
                &self.app_registry,
                topbar_shown,
                dock_shown,
            ) {
                self.consumed_buttons.push(button);
                self.pointer_focus_dirty = true;
                self.dismiss_popups_except(None);
                if matches!(action, ShellClickAction::DockPress(_)) {
                    self.unfocus_desktop();
                }
                if let ShellClickAction::DockPress(target) = action {
                    if button == BTN_LEFT {
                        self.press_dock_icon(target);
                    }
                    return;
                }
                self.execute_shell_action(action);
                return;
            }
        }
        if self.drop_shelf_press(button == BTN_LEFT) {
            self.consumed_buttons.push(button);
            self.pointer_focus_dirty = true;
            self.dismiss_popups_except(None);
            return;
        }

        // The backdrop of the Подложка: a click past its windows puts it away
        if self.shell.scratch_open && !self.scratch_contains(pos.x, pos.y) {
            self.consumed_buttons.push(button);
            self.set_scratch_open(false);
            return;
        }
        let under = self.surface_under_pointer(pos.x, pos.y);
        let (owner, on_popup) = under
            .as_ref()
            .map(|(s, _)| self.owner_of_surface(s))
            .unwrap_or((None, false));
        self.dismiss_popups_except(if on_popup { owner.as_ref() } else { None });

        let hit_index = match owner {
            Some(ref owner) => self.window_index_for_toplevel(owner),
            None => {
                let hit_id = crate::render::scene_windows_front_to_back(&self.windows)
                    .find(|w| {
                        w.is_visible()
                            && !self.pip_is_ghosted(w)
                            && (w.contains_point(pos.x, pos.y)
                                || w.resize_edges_at(pos.x, pos.y).is_some())
                    })
                    .map(|w| w.id);
                hit_id.and_then(|id| self.windows.iter().position(|w| w.id == id))
            }
        };

        let Some(idx) = hit_index else {
            // Click on the bare desktop: icons, rubber band, keyboard focus
            let mods = self.keyboard.modifier_state();
            if self.desktop_press(button == BTN_LEFT, mods.ctrl, mods.shift) {
                self.consumed_buttons.push(button);
                return;
            }
            pointer.button(self, &event);
            pointer.frame(self);
            return;
        };

        // Raise and focus on every click: also repairs focus after a window was closed
        self.unfocus_desktop();
        let clicked_id = self.windows[idx].id;
        let pre_resize_edges = self.windows[idx].resize_edges_at(pos.x, pos.y);
        let win = self.windows.remove(idx);
        if pre_resize_edges.is_some() && win.managed_layout {
            self.space_layouts
                .hold_focus_on_resize_click(win.space, win.id);
        }
        self.windows.push(win);
        if self
            .collect_child_dialog_ids(clicked_id)
            .into_iter()
            .any(|cid| {
                self.windows
                    .iter()
                    .any(|w| w.id == cid && w.minimized && (w.modal || w.auto_minimized))
            })
        {
            self.restore_minimized_child_dialogs(clicked_id);
        }
        self.refresh_focus();
        if self.windows.last().map(|w| w.id) != Some(clicked_id) {
            // A visible transient/modal child dialog was raised above the clicked parent
            self.consumed_buttons.push(button);
            return;
        }
        let Some(idx) = self.windows.iter().position(|w| w.id == clicked_id) else {
            return;
        };

        let super_held = self.keyboard.modifier_state().logo;
        let mut consumed = true;
        let mut builtin_action: Option<ShellClickAction> = None;
        let r = self.window_monitor(idx);

        if super_held && button == BTN_LEFT && !self.windows[idx].fullscreen {
            self.start_move(idx);
        } else if super_held && button == BTN_RIGHT && !self.windows[idx].fullscreen {
            if self.windows[idx].space == crate::scratch::SCRATCH_SPACE {
                if let Some(edges) = self.scratch_super_resize_edges(idx) {
                    self.start_resize(idx, edges, false);
                }
            } else if self.windows[idx].managed_layout {
                if let Some(edges) = self.space_layout_super_resize_edges(idx) {
                    self.start_resize(idx, edges, false);
                }
            } else {
                self.start_resize(idx, Edges::BOTTOM_RIGHT, false);
            }
        } else if let Some(edges) =
            pre_resize_edges.or_else(|| self.windows[idx].resize_edges_at(pos.x, pos.y))
        {
            self.start_resize(idx, edges, true);
        } else if let Some(btn) = self.windows[idx].hit_test_traffic(pos.x, pos.y) {
            match btn {
                crate::window::TrafficButton::Close => {
                    if self.restore_minimized_child_dialogs(clicked_id) {
                        self.refresh_focus();
                    } else {
                        self.close_top_window();
                    }
                }
                crate::window::TrafficButton::Minimize => {
                    let was_scratch = self.windows[idx].space == crate::scratch::SCRATCH_SPACE;
                    self.minimize_window(idx);
                    if was_scratch {
                        let ids = self.scratch_tiled();
                        let area = self.scratch_area();
                        self.scratch_apply(&ids, area);
                    }
                }
                crate::window::TrafficButton::Maximize => {
                    if self.windows[idx].pip {
                        let id = self.windows[idx].id;
                        let _ = self.set_window_pip_state(id, false, false, true);
                    } else if self.windows[idx].space == crate::scratch::SCRATCH_SPACE {
                        self.scratch_toggle_zoom();
                    } else if self.windows[idx].managed_layout && self.current_space_managed() {
                        self.space_layout_toggle_zoom();
                    } else {
                        self.windows[idx].resize_anchor = None;
                        self.windows[idx].toggle_maximize_on(r);
                    }
                }
            }
        } else if self.windows[idx].in_titlebar(pos.x, pos.y) && button == BTN_LEFT {
            let win_id = self.windows[idx].id;
            let now = Instant::now();
            let is_double = self.last_titlebar_click.is_some_and(|(t, id)| {
                id == win_id && now.duration_since(t).as_millis() < DOUBLE_CLICK_MS
            });
            if is_double {
                self.last_titlebar_click = None;
                if self.windows[idx].pip {
                    let _ = self.set_window_pip_state(win_id, false, false, true);
                } else if self.windows[idx].space == crate::scratch::SCRATCH_SPACE {
                    self.scratch_toggle_zoom();
                } else if self.windows[idx].managed_layout && self.current_space_managed() {
                    self.space_layout_toggle_zoom();
                } else {
                    self.windows[idx].resize_anchor = None;
                    self.windows[idx].toggle_maximize_on(r);
                }
            } else {
                self.last_titlebar_click = Some((now, win_id));
                self.start_move(idx);
            }
        } else if let WindowBackend::Builtin(kind) = self.windows[idx].backend {
            let win = &self.windows[idx];
            let lx = (pos.x as f32) - (win.x as f32);
            let ly = (pos.y as f32) - ((win.y + TITLEBAR_HEIGHT) as f32);
            match kind {
                BuiltinWindowKind::AboutFeather => {
                    if ly >= win.height as f32 - 50.0 {
                        builtin_action = Some(if lx < win.width as f32 - 175.0 {
                            ShellClickAction::ToggleShowAbout
                        } else {
                            ShellClickAction::CycleTheme
                        });
                    }
                }
                BuiltinWindowKind::SystemSettings => {
                    let (width, height) = (win.width as f32, win.height as f32);
                    let action =
                        self.system_settings
                            .hit(lx, ly, width, height, &self.settings_context());
                    if let Some(action) = &action {
                        self.settings_control_press(action, lx, ly, width, height);
                    }
                    builtin_action = action.map(ShellClickAction::SystemSettings);
                }
                BuiltinWindowKind::FirstRun => {
                    let (width, height) = (win.width as f32, win.height as f32);
                    builtin_action = self
                        .first_run
                        .hit(lx, ly, width, height, &self.settings_context())
                        .map(ShellClickAction::FirstRun);
                }
                BuiltinWindowKind::ShortcutsGuide => {
                    let cw = win.width as f32;
                    let shift = self.keyboard.modifier_state().shift;
                    if let Some(hit) = self.shortcuts_guide.hit(&mut self.fonts, lx, ly, cw, shift)
                    {
                        use crate::shortcuts_guide::HitAction as HA;
                        match hit {
                            HA::SelectCategory(cat) => {
                                self.shortcuts_guide.category = cat;
                                self.shortcuts_guide.scroll = 0.0;
                                self.windows[idx].dirty = true;
                                self.needs_redraw = true;
                            }
                            HA::ClearSearch => {
                                self.shortcuts_guide.input.set("");
                                self.shortcuts_guide.scroll = 0.0;
                                self.windows[idx].dirty = true;
                                self.needs_redraw = true;
                            }
                            HA::FocusSearch {
                                rel_x,
                                width,
                                shift,
                            } => {
                                self.shortcuts_guide.input.click(
                                    &mut self.fonts,
                                    rel_x,
                                    width,
                                    12.0,
                                    false,
                                    shift,
                                );
                                self.windows[idx].dirty = true;
                                self.needs_redraw = true;
                            }
                            HA::OpenKeyboardSettings => {
                                self.open_or_focus_builtin(BuiltinWindowKind::SystemSettings);
                                self.apply_system_setting(crate::system_settings::Action::Page(
                                    crate::system_settings::Page::Keyboard,
                                ));
                                self.system_settings.scroll = 420.0;
                                self.mark_settings_dirty();
                                self.needs_redraw = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        } else {
            consumed = false;
        }

        if consumed {
            self.consumed_buttons.push(button);
            if let Some(act) = builtin_action {
                self.execute_shell_action(act);
            }
            return;
        }

        pointer.button(self, &event);
        pointer.frame(self);
    }

    fn press_dock_icon(&mut self, target: DockTarget) {
        let (source, click, icon, label) = match target {
            DockTarget::App(i) => {
                let app = &self.app_registry.apps[i];
                (
                    DragSource::DockApp {
                        id: app.id.clone(),
                        pinned: self.is_pinned(i),
                    },
                    ShellClickAction::DockPress(target),
                    AppIcon::of(app),
                    app.name.clone(),
                )
            }
            DockTarget::Window(_) => (
                DragSource::DockOther,
                ShellClickAction::DockPress(target),
                AppIcon {
                    kind: crate::apps::IconKind::GenericApp,
                    name: None,
                },
                String::new(),
            ),
            DockTarget::Minimized(_) => (
                DragSource::DockOther,
                ShellClickAction::DockPress(target),
                AppIcon {
                    kind: crate::apps::IconKind::GenericApp,
                    name: None,
                },
                String::new(),
            ),
            DockTarget::Trash => (
                DragSource::DockOther,
                ShellClickAction::DockPress(target),
                AppIcon {
                    kind: crate::apps::IconKind::TrashEmpty,
                    name: None,
                },
                "Корзина".into(),
            ),
        };
        self.begin_icon_press(source, icon, label, click);
    }

    /// Re-sends pointer focus for the current location (after stacking/geometry changes)
    pub fn refresh_pointer_focus(&mut self) {
        self.pointer_focus_dirty = false;
        if self.active_drag.is_some()
            || self.pointer.is_grabbed()
            || self.pointer_locked()
            || self.screenshot_select.is_some()
            || self.screencast.is_open()
        {
            return;
        }
        let pos = self.pointer_location;
        let under = self.surface_under_pointer(pos.x, pos.y);
        if under.is_some() {
            self.clear_compositor_cursor();
        }
        let pointer = self.pointer.clone();
        pointer.motion(
            self,
            under.clone(),
            &MotionEvent {
                location: pos,
                serial: SERIAL_COUNTER.next_serial(),
                time: self.start_time.elapsed().as_millis() as u32,
            },
        );
        pointer.frame(self);
        if under.is_none() {
            let icon = self.compositor_hover_cursor(pos.x, pos.y);
            self.set_compositor_cursor(icon);
        }
    }

    /// The host window lost focus: whatever is held now will be released elsewhere and we
    /// would never hear about it (stuck Alt, stuck mouse button = dead clicks)
    pub fn release_all_input(&mut self) {
        self.cancel_key_repeat();
        self.system_settings.shortcut_capture = None;
        let time = self.start_time.elapsed().as_millis() as u32;
        let pointer = self.pointer.clone();
        let client_held: Vec<u32> = self
            .pressed_buttons
            .iter()
            .copied()
            .filter(|b| !self.consumed_buttons.contains(b))
            .collect();
        for button in client_held {
            pointer.button(
                self,
                &ButtonEvent {
                    button,
                    state: ButtonState::Released,
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
        }
        pointer.frame(self);
        self.pressed_buttons.clear();
        self.consumed_buttons.clear();
        self.system_settings.audio_drag = None;
        self.system_settings.typing_volume_drag = None;
        self.typing_sound.clear_held();
        let _ = self.drop_shelf_release();
        if let Some(DragOperation::ResizeWindow { win_id, .. }) = self.active_drag.take() {
            if let Some(win) = self.windows.iter().find(|w| w.id == win_id) {
                win.set_resizing(false);
            }
        }
        self.shell.tile_preview.clear();
        self.cancel_green_hover();
        self.super_tap.reset();
        // Фокус ушёл к хосту или вложенному окну: кольцо, как и Alt+Tab, закрывается
        let was_switching = self.shell.switcher.take().is_some() | self.shell.ring.take().is_some();
        if was_switching {
            self.consume_held_switcher_modifiers();
            self.needs_redraw = true;
        }

        let keyboard = self.keyboard.clone();
        for key in keyboard.pressed_keys() {
            let consumed = self.shell.switcher_keys.remove(&key);
            let serial = SERIAL_COUNTER.next_serial();
            if keyboard
                .input::<(), _>(self, key, KeyState::Released, serial, time, |_, _, _| {
                    if consumed {
                        FilterResult::Intercept(())
                    } else {
                        FilterResult::Forward
                    }
                })
                .is_some()
            {
                self.clear_forwarded_pressed_key(key, serial, time, Self::is_modifier_keycode(key));
            }
        }
        self.latched_modifiers.clear();
        self.physically_held_modifiers.clear();
        self.modifier_used_while_held = false;
        self.gestures = Default::default();
        self.shell.switcher_keys.clear();
        self.pointer_focus_dirty = true;
        self.pointer_capture_suspended = true;
        if was_switching {
            self.refresh_focus();
        } else {
            self.sync_pointer_constraint();
        }
    }

    fn on_pointer_axis<B: InputBackend>(&mut self, event: B::PointerAxisEvent) {
        self.super_tap.spoil();
        if self.lock.active {
            if self.lock.external() {
                self.forward_pointer_axis::<B>(event);
            }
            return;
        }
        if self.shell.ring.is_some() {
            match event.amount_v120(Axis::Vertical).filter(|v| *v != 0.0) {
                Some(v) => self.ring_scroll(v, true),
                None => self.ring_scroll(event.amount(Axis::Vertical).unwrap_or(0.0), false),
            }
            self.needs_redraw = true;
            return;
        }
        if self.topbar_interactive() {
            if let Some(key) = self
                .shell
                .tray_hit(self.pointer_location.x, self.pointer_location.y)
                .map(|(i, _)| i.key.clone())
            {
                for (axis, horizontal) in [(Axis::Vertical, false), (Axis::Horizontal, true)] {
                    let delta = event
                        .amount_v120(axis)
                        .unwrap_or_else(|| event.amount(axis).unwrap_or(0.0) * 8.0)
                        .round() as i32;
                    if delta != 0 {
                        self.execute_shell_action(ShellClickAction::Tray {
                            key: key.clone(),
                            action: crate::tray::Action::Scroll(-delta, horizontal),
                            x: self.pointer_location.x as i32,
                            y: self.pointer_location.y as i32,
                        });
                    }
                }
                return;
            }
        }
        let menu_delta = event
            .amount(Axis::Vertical)
            .unwrap_or_else(|| event.amount_v120(Axis::Vertical).unwrap_or(0.0));
        if self.shell.control_center_open && self.shell.cc.page != crate::control_panel::Page::Main
        {
            self.shell.cc.scroll(menu_delta);
            self.shell.overlay_dirty = true;
            self.needs_redraw = true;
            return;
        }
        if self.shell.scroll_center(
            self.pointer_location.x as f32,
            self.pointer_location.y as f32,
            menu_delta,
        ) {
            self.needs_redraw |= self.shell.overlay_dirty;
            return;
        }
        if self.shell.scroll_client_menu(
            self.pointer_location.x as f32,
            self.pointer_location.y as f32,
            menu_delta,
        ) {
            self.needs_redraw |= self.shell.overlay_dirty;
            return;
        }
        if self.shell.scroll_spotlight(
            self.pointer_location.x as f32,
            self.pointer_location.y as f32,
            menu_delta,
            &self.app_registry,
        ) {
            self.needs_redraw |= self.shell.overlay_dirty;
            return;
        }
        if self.drop_shelf_wheel(menu_delta) {
            return;
        }
        if let Some(lp) = self.shell.launchpad.as_mut() {
            // Wheel notch = one page; touchpad swipe = one page per gesture
            let discrete_v = event.amount_v120(Axis::Vertical).filter(|v| *v != 0.0);
            let discrete_h = event.amount_v120(Axis::Horizontal).filter(|v| *v != 0.0);
            let (delta, discrete) = match (discrete_v, discrete_h) {
                (Some(v), _) => (v.signum(), true),
                (None, Some(h)) => (h.signum(), true),
                _ => {
                    let v = event.amount(Axis::Vertical).unwrap_or(0.0);
                    let h = event.amount(Axis::Horizontal).unwrap_or(0.0);
                    (
                        if h.abs() > v.abs() { h } else { v },
                        event.source() == AxisSource::Wheel,
                    )
                }
            };
            if delta != 0.0 && lp.scroll(delta, discrete) {
                self.needs_redraw = true;
            }
            return;
        }
        if self.keyboard.modifier_state().logo
            && !self.mission_open()
            && !self.shell.any_menu_open()
            && !self.shell.scratch_open
            && self.current_space_mode() == crate::space_layout::SpaceMode::Tape
        {
            let discrete_v = event.amount_v120(Axis::Vertical).filter(|v| *v != 0.0);
            let discrete_h = event.amount_v120(Axis::Horizontal).filter(|v| *v != 0.0);
            let px = match (discrete_h, discrete_v) {
                (Some(h), _) => (h / 120.0 * 220.0).round() as i32,
                (None, Some(v)) => (v / 120.0 * 220.0).round() as i32,
                _ => {
                    let h = event.amount(Axis::Horizontal).unwrap_or(0.0);
                    let v = event.amount(Axis::Vertical).unwrap_or(0.0);
                    let amt = if h.abs() > v.abs() { h } else { v };
                    (amt * 14.0).round() as i32
                }
            };
            if px != 0 && self.space_layout_scroll_by(px) {
                return;
            }
        }
        let hit_builtin = crate::render::scene_windows_front_to_back(&self.windows)
            .find(|w| {
                w.is_visible()
                    && !self.pip_is_ghosted(w)
                    && w.contains_point(self.pointer_location.x, self.pointer_location.y)
            })
            .and_then(|w| match w.backend {
                WindowBackend::Builtin(
                    kind @ (BuiltinWindowKind::SystemSettings | BuiltinWindowKind::ShortcutsGuide),
                ) => Some((w.id, kind, w.width as f32, w.height as f32)),
                _ => None,
            });
        if let Some((win_id, kind, w, h)) = hit_builtin {
            match kind {
                BuiltinWindowKind::SystemSettings => {
                    self.scroll_system_settings(
                        w,
                        h,
                        event.amount(Axis::Vertical),
                        event.amount_v120(Axis::Vertical),
                    );
                }
                BuiltinWindowKind::ShortcutsGuide => {
                    let input_sc = self.keyboard_config.switch().label();
                    if self
                        .shortcuts_guide
                        .scroll_by(menu_delta, h, &self.keybindings, input_sc)
                    {
                        if let Some(win) = self.windows.iter_mut().find(|win| win.id == win_id) {
                            win.dirty = true;
                        }
                        self.needs_redraw = true;
                    }
                }
                _ => {}
            }
            return;
        }
        self.forward_pointer_axis::<B>(event);
    }

    pub(crate) fn scroll_system_settings(
        &mut self,
        w: f32,
        h: f32,
        amount: Option<f64>,
        v120: Option<f64>,
    ) -> bool {
        let delta = amount.unwrap_or_else(|| {
            let delta = v120.unwrap_or(0.0);
            if self.system_settings.page == crate::system_settings::Page::Displays {
                // In a short display settings window one notch must not skip whole rows.
                delta * 15.0 / 120.0
            } else {
                delta
            }
        });
        let mut panel = std::mem::take(&mut self.system_settings);
        let changed = panel.scroll_by(delta, w, h, &self.settings_context());
        self.system_settings = panel;
        if changed {
            self.mark_settings_dirty();
            self.needs_redraw = true;
        }
        changed
    }

    fn forward_pointer_axis<B: InputBackend>(&mut self, event: B::PointerAxisEvent) {
        let source = event.source();
        let horizontal_amount = event
            .amount(Axis::Horizontal)
            .unwrap_or_else(|| event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.0);
        let vertical_amount = event
            .amount(Axis::Vertical)
            .unwrap_or_else(|| event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.0);
        let mut frame = AxisFrame::new(Event::time_msec(&event)).source(source);
        if horizontal_amount != 0.0 {
            frame = frame.value(Axis::Horizontal, horizontal_amount);
            if let Some(v120) = event.amount_v120(Axis::Horizontal) {
                frame = frame.v120(Axis::Horizontal, v120 as i32);
            }
        }
        if vertical_amount != 0.0 {
            frame = frame.value(Axis::Vertical, vertical_amount);
            if let Some(v120) = event.amount_v120(Axis::Vertical) {
                frame = frame.v120(Axis::Vertical, v120 as i32);
            }
        }
        if source == AxisSource::Finger {
            if event.amount(Axis::Horizontal) == Some(0.0) {
                frame = frame.stop(Axis::Horizontal);
            }
            if event.amount(Axis::Vertical) == Some(0.0) {
                frame = frame.stop(Axis::Vertical);
            }
        }
        let pointer = self.pointer.clone();
        pointer.axis(self, frame);
        pointer.frame(self);
    }
}
