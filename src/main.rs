mod animation;
mod api;
mod app_watch;
mod appmenu;
mod apps;
mod backend;
mod brightness;
mod cursor;
mod debug_checks;
mod desktop;
mod game_mode;
mod gtk_menu;
mod gtk_shell;
mod gtk_theme;
mod hot_corners;
mod larvis;
mod mission;
mod night;
mod notifications;
mod sounds;
mod spaces;
mod tray;
mod tray_icon;
mod typing_sound;
mod x11_wm;
mod xwayland;
use feather_ui::cpu_profile;
mod drm_backend;
mod handlers;
mod icons;
mod input;
mod monitors;
mod pointer_constraints;
mod shortcuts;

const LARVIS_DESKTOP_ID: &str = "org.feather.LarvisDesktop";
mod audio_hud;
mod auth_dialog;
mod dbus_auth;
mod file_manager1;
mod file_portal;
mod first_run;
mod key_repeat;
mod labwc;
mod launchpad;
mod lock_auth;
mod polkit_agent;
mod power;
mod pw_cast;
mod raster;
mod render;
mod ring;
mod rounded;
mod screencast;
mod screenshot;
mod session_lock;
mod settings;
mod shell;
mod shortcuts_guide;
mod system_preferences;
mod system_settings;
mod trash;
mod wallpaper;
use feather_ui::text;
mod banner;
mod battery;
mod clipboard;
mod control_panel;
mod controls;
mod drop_shelf;
mod emoji;
mod foreign_toplevel;
mod glass;
mod layer_shell;
mod menu_hud;
mod mpris;
mod pip;
mod scratch;
mod space_layout;
mod spotlight;
mod theme;
mod tiling;
mod ui_raster;
mod window;
mod window_memory;

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

use smithay::{
    backend::{
        allocator::Modifier,
        drm::DrmNode,
        egl::EGLDevice,
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer, ImportDma},
        winit::{self, WinitEvent},
    },
    desktop::PopupManager,
    input::{
        keyboard::{KeyboardHandle, XkbConfig},
        pointer::{CursorIcon, CursorImageStatus, PointerHandle},
        Seat, SeatState,
    },
    output::{Mode as OutputMode, Output, PhysicalProperties, Scale as OutputScale, Subpixel},
    reexports::{
        calloop::{
            generic::Generic,
            timer::{TimeoutAction, Timer},
            EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction,
        },
        wayland_server::{Display, DisplayHandle},
    },
    utils::{Logical, Physical, Point, Size, Transform, SERIAL_COUNTER},
    wayland::{
        compositor::{with_states, CompositorState},
        cursor_shape::CursorShapeManagerState,
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufState},
        fractional_scale::{self, FractionalScaleManagerState},
        output::OutputManagerState,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::xdg::{decoration::XdgDecorationState, XdgShellState},
        shm::ShmState,
        socket::ListeningSocketSource,
        viewporter::ViewporterState,
        xdg_activation::XdgActivationState,
    },
};

use crate::{
    apps::{spawn_session_services, AppAction, AppRegistry, BuiltinWindowKind},
    handlers::ClientState,
    shell::{
        AppIcon, AppKey, DockItem, DockMenuAction, DockTarget, Ghost, MacShell, MenuContext,
        ShellClickAction, SwitcherItem, R,
    },
    text::FontSystem,
    theme::{appearance, set_appearance, set_ui_scale, Appearance, WallpaperTheme, TOP_BAR_HEIGHT},
    window::{Edges, ManagedWindow, WindowBackend},
};

/// Where a dragged app icon comes from
#[derive(Debug, Clone)]
pub enum DragSource {
    /// A registry app shown in the Dock (pinned or running)
    DockApp {
        id: String,
        pinned: bool,
    },
    /// A running app without .desktop entry or a minimized window: click only
    DockOther,
    Launchpad {
        app: usize,
    },
}

#[derive(Debug, Clone)]
pub struct IconDrag {
    pub source: DragSource,
    pub start: (f64, f64),
    pub active: bool,
    pub ghost: Ghost,
    /// What a plain click (no drag) does on release
    pub click: ShellClickAction,
}

#[derive(Debug, Clone, Copy)]
pub enum DragOperation {
    MoveWindow {
        win_id: u64,
        start_cursor: (f64, f64),
        start_pos: (i32, i32),
    },
    ResizeWindow {
        win_id: u64,
        start_cursor: (f64, f64),
        start_rect: (i32, i32, i32, i32),
        edges: Edges,
    },
}

pub struct FeatherCompositor {
    /// Deterministic nested checks accept only their internal pointer events.
    debug_input_only: bool,
    larvis_desktop: bool,
    larvis_manual_input: bool,
    larvis_held_keys: std::collections::HashSet<u32>,
    larvis_wait_for_release: bool,
    /// The main session shows Larvis's desktop instead of the user's (`larvis.rs`)
    larvis_shown: bool,
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, FeatherCompositor>,
    pub loop_signal: LoopSignal,
    pub backend: crate::backend::Backend,
    /// Cursor drawn by us on the DRM backend (the host draws it when nested)
    pub cursor: crate::cursor::CursorManager,
    pub refresh_mhz: i32,
    /// GPU shader for rounded window corners (None if it failed to compile)
    pub rounded_program: Option<smithay::backend::renderer::gles::GlesTexProgram>,
    pub glass: Option<crate::glass::GlassState>,
    pub drop_shelf: crate::drop_shelf::DropShelf,
    pub damage_tracker: OutputDamageTracker,
    pub needs_redraw: bool,
    pub animations: crate::animation::Animations,
    pub appmenus: crate::appmenu::AppMenus,
    pub tray: Option<crate::tray::Tray>,
    pub notifications: Option<crate::notifications::Notifications>,
    /// org.feather.Shell1 for voice assistants, scripts and featherctl
    pub api: Option<crate::api::Api>,
    pub sounds: Option<crate::sounds::Sounds>,
    pub sound_preferences: crate::sounds::Preferences,
    pub xwayland: Option<crate::xwayland::Xwayland>,
    /// xwayland-satellite was not found; the login notification is still due
    pub xwayland_missing: bool,
    pub hot_corners: crate::hot_corners::HotCorners,
    pub spaces: crate::spaces::Spaces,
    pub mission: Option<crate::mission::Mission>,
    pub night: crate::night::NightShift,
    pub brightness: Option<crate::brightness::Brightness>,
    /// «Пёрышко» look for GTK programs (Системные настройки → Оформление)
    pub gtk_theme: bool,
    /// Our own session (DRM or standalone), not a nested window: may change user config
    pub own_session: bool,
    pub controls: Option<crate::controls::Controls>,
    /// «Сейчас исполняется» and media keys (MPRIS2 players)
    pub mpris: Option<crate::mpris::Mpris>,
    modal_keyboard_focus: bool,
    pub session_locked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub auth: crate::auth_dialog::AuthUi,
    pub polkit: Option<crate::polkit_agent::Agent>,
    pub lock: crate::session_lock::Lock,
    pub power: crate::power::Power,
    pub idle_notifier: smithay::wayland::idle_notify::IdleNotifierState<Self>,
    pub session_lock_state: smithay::wayland::session_lock::SessionLockManagerState,
    pub trash_full: bool,
    pub pointer_config: crate::settings::Pointer,
    pub show_about: bool,
    /// Pointer settings reach the hardware (DRM, or our labwc kiosk host)
    pub pointer_managed: bool,
    /// libinput devices (DRM session), to re-apply pointer settings
    pub input_devices: Vec<smithay::reexports::input::Device>,
    trash_watcher: Option<feather_ui::fileops::Watcher>,
    trash_tx: Option<smithay::reexports::calloop::channel::Sender<crate::trash::Msg>>,
    /// inotify on the .desktop folders and the re-read registry waiting for a safe moment
    app_watchers: Vec<feather_ui::fileops::Watcher>,
    apps_tx: Option<smithay::reexports::calloop::channel::Sender<AppRegistry>>,
    apps_reload_armed: bool,
    apps_pending: Option<AppRegistry>,
    pub pending_autostart: Option<String>,
    pub appmenu_ready: bool,
    pub autostart_launched: bool,
    pub idle_frame_timer_armed: bool,
    housekeeping_timer: Option<smithay::reexports::calloop::RegistrationToken>,
    /// Wall-clock time of a minute-long housekeeping wait (None while it ticks every second)
    housekeeping_wall_due: Option<SystemTime>,
    /// Windows each output drew in its last frame (output name → window ids)
    pub shown_windows: Vec<(String, Vec<u64>)>,
    pub hidden_frame_timer_armed: bool,
    /// DRM heads that queued a frame in the last render, and those that rendered none
    pub frame_heads: Vec<String>,
    pub idle_heads: Vec<String>,
    /// Heads whose windows the armed idle timer answers (None: every output)
    pub idle_frame_heads: Option<Vec<String>>,
    /// Recent worst composition cost (decaying), for the DRM render deadline
    pub frame_cost: Duration,
    /// Names what held the loop for longer than a frame (see `SlowSteps`)
    pub slow_steps: SlowSteps,
    pub render_deadline_armed: Option<Instant>,
    pub frame_pending: bool,
    pub frame_seq: u64,
    pub swap_interval_disabled: bool,
    pub start_time: Instant,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    /// KDE's server-decoration protocol: how GTK 3/4 windows without a header bar ask for ours
    pub kde_decoration_state: smithay::wayland::shell::kde::decoration::KdeDecorationState,
    pub xdg_activation_state: XdgActivationState,
    pub xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState,
    pub xdg_dialog_state: smithay::wayland::shell::xdg::dialog::XdgDialogState,
    pub shm_state: ShmState,
    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    pub drm_syncobj_state: Option<smithay::wayland::drm_syncobj::DrmSyncobjState>,
    pub seat_state: SeatState<Self>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    /// Clipboard managers and wl-copy/wl-paste/arboard work without a focused window
    pub ext_data_control_state: smithay::wayland::selection::ext_data_control::DataControlState,
    pub wlr_data_control_state: smithay::wayland::selection::wlr_data_control::DataControlState,
    pub layer_shell_state: smithay::wayland::shell::wlr_layer::WlrLayerShellState,
    /// On-demand layer surface that got the keyboard by a click
    pub layer_focus: Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
    pub foreign_list_state: smithay::wayland::foreign_toplevel_list::ForeignToplevelListState,
    pub foreign: crate::foreign_toplevel::ForeignToplevels,
    pub output_manager_state: OutputManagerState,
    pub viewporter_state: ViewporterState,
    /// wp_presentation: clients learn when (and on which vblank) their frame was shown
    pub presentation_state: smithay::wayland::presentation::PresentationState,
    pub fractional_scale_state: FractionalScaleManagerState,
    pub cursor_shape_state: CursorShapeManagerState,
    pub relative_pointer_state: smithay::wayland::relative_pointer::RelativePointerManagerState,
    pub pointer_constraints_state: smithay::wayland::pointer_constraints::PointerConstraintsState,
    pub active_constraint: Option<crate::pointer_constraints::ActiveConstraint>,
    pub pointer_capture_suspended: bool,
    pub popups: PopupManager,

    pub seat: Seat<Self>,
    pub keyboard: KeyboardHandle<Self>,
    pub pointer: PointerHandle<Self>,
    pub output: Output,
    pub monitors: Vec<crate::monitors::Monitor>,
    pub monitor_preferences: Vec<crate::monitors::Placement>,
    pub output_preferences: crate::monitors::Preferences,
    pub output_change: Option<crate::monitors::Change>,
    pub virtual_displays: Option<Vec<crate::monitors::Connector>>,
    pub monitor_layout_loaded: bool,
    pub preview_monitor: Option<String>,

    pub phys_w: i32,
    pub phys_h: i32,
    pub scale_factor: f64,
    pub xwayland_hidpi: bool,
    pub explicit_scale: Option<f64>,

    pub wayland_socket_name: String,
    pub fonts: FontSystem,
    pub app_registry: AppRegistry,
    pub shell: MacShell,

    pub windows: Vec<ManagedWindow>,
    pub next_win_id: u64,
    pub pointer_location: Point<f64, Logical>,
    pub active_drag: Option<DragOperation>,
    /// The pointer rests on this window's green button: its menu opens when the timer fires
    pub green_hover: Option<(u64, smithay::reexports::calloop::RegistrationToken)>,
    pub window_memory: crate::window_memory::WindowMemory,
    pub game_mode: crate::game_mode::GameMode,
    pub disk_search: crate::spotlight::DiskSearch,
    pub clip_history: crate::clipboard::ClipHistory,
    /// At login, start again the programs that were open at the end of the last session
    pub restore_session: bool,
    pub last_titlebar_click: Option<(Instant, u64)>,
    /// Buttons currently held (by evdev code), whether or not a client saw the press
    pub pressed_buttons: Vec<u32>,
    /// Stacking or geometry changed under a still pointer: re-send pointer focus
    pub pointer_focus_dirty: bool,
    pub frame_stats: Option<crate::render::FrameStats>,
    /// FEATHER_DEBUG_SCREENSHOT: write the next full frame to this PNG (visual tests)
    pub screenshot_request: Option<std::path::PathBuf>,
    /// Shift+Print region selection in progress
    pub screenshot_select: Option<crate::screenshot::Selection>,
    /// Desktop folder listings come back here
    pub desktop_tx: Option<smithay::reexports::calloop::channel::Sender<crate::desktop::Msg>>,
    /// Topmost window when the desktop took focus: raising another one ends desktop focus
    pub desktop_focus_top: Option<u64>,
    /// MIME types of a program's clipboard selection (empty when the compositor owns it)
    pub client_clipboard_mimes: Vec<String>,
    /// Finished screenshots (encoded off the event loop) come back here
    pub screenshot_tx:
        smithay::reexports::calloop::channel::Sender<Option<crate::screenshot::Finished>>,
    pub screencast: crate::screencast::ScreenRecorderState,
    /// Демонстрация экрана через PipeWire (портал ScreenCast)
    pub casts: crate::pw_cast::ScreenCasts,
    /// Presses handled by the compositor whose release must not reach clients
    pub consumed_buttons: Vec<u32>,
    pub compositor_cursor: Option<CursorIcon>,
    pub user_interacted: bool,
    /// Windows were added/removed/restacked: rebuild the Dock model on the next frame
    pub dock_model_dirty: bool,
    /// Pinned Dock apps (registry ids), in Dock order
    pub dock_pins: Vec<String>,
    /// Prevent dragging apps into, out of, or within the Dock (menu edits still work).
    pub dock_locked: bool,
    /// App icon being pressed/dragged from the Dock or Launchpad
    pub icon_drag: Option<IconDrag>,

    pub active_layout_name: String,
    pub active_layout_index: usize,
    pub keyboard_config: crate::settings::Keyboard,
    pub typing_sound: crate::typing_sound::TypingSound,
    pub keybindings: crate::shortcuts::Bindings,
    pub key_repeat: crate::key_repeat::Repeat,
    pub sticky_keys: bool,
    /// Короткий одиночный тап Super открывает кольцо программ
    pub super_tap: crate::ring::SuperTap,
    pub physically_held_modifiers: std::collections::HashSet<smithay::input::keyboard::Keycode>,
    pub latched_modifiers: std::collections::HashSet<smithay::input::keyboard::Keycode>,
    /// Caps Lock held while it switches languages (see `input::CapsHold`)
    pub caps_hold: Option<crate::input::CapsHold>,
    pub modifier_used_while_held: bool,
    pub gestures: crate::input::GestureState,
    pub audio_hud: crate::audio_hud::Hud,
    pub banner: crate::banner::Banner,
    pub scratch: crate::scratch::Scratch,
    pub space_layouts: crate::space_layout::SpaceLayouts,
    pub activation_deferred: bool,
    pub preferences: Option<crate::settings::Worker>,
    pub wallpaper_picker: Option<crate::wallpaper::Picker>,
    /// Next automatic wallpaper change, when one is set up
    pub wallpaper_cycle_timer: Option<smithay::reexports::calloop::RegistrationToken>,
    pub system_settings: crate::system_settings::Panel,
    pub first_run: crate::first_run::Wizard,
    pub shortcuts_guide: crate::shortcuts_guide::ShortcutsGuide,
    pub first_run_completed: bool,
    pub system_preferences: crate::system_preferences::State,
    pub system_worker: Option<crate::system_preferences::Worker>,
    pub display_modes: Vec<crate::system_settings::Mode>,
    pub display_name: String,
    pub pending_display: Option<(crate::system_settings::Mode, u64, f64)>,
    pub display_generation: u64,
    pub display_preference: Option<crate::settings::Display>,
    pub screen_capture_policy: crate::file_portal::ScreenCapturePolicy,
    pub screen_capture_cursor: bool,
    pub screen_capture_apps: Vec<crate::file_portal::ScreenCaptureApp>,
    pub notes_buffer: String,
}

impl FeatherCompositor {
    /// Single source of truth for stacking → activation → keyboard focus.
    /// The topmost visible window is active; only Wayland windows receive keyboard focus.
    pub fn refresh_focus(&mut self) {
        self.cancel_key_repeat();
        for w in &mut self.windows {
            if !w.minimized {
                w.auto_minimized = false;
            }
        }
        self.scratch_sync();
        self.space_layout_sync();
        self.auto_minimize_displaced_fullscreen();
        self.keep_child_dialogs_above_parents();
        self.sync_pip_topbar();
        let top = self
            .windows
            .iter()
            .rposition(|w| w.is_visible() && !w.pip_ghost && !self.auxiliary_game_window(w));
        // The desktop keeps the keyboard until another window comes to the front
        if self.shell.desktop.focused && top.map(|i| self.windows[i].id) != self.desktop_focus_top {
            self.shell.desktop.focused = false;
        }
        let desktop = self.shell.desktop.focused;
        // While the Подложка slides, nobody is told about focus yet: each told client repaints
        // its whole window, and uploading that picture costs the slide its frames. The keyboard
        // below moves at once; the active look follows when the slide ends.
        self.activation_deferred = self.animations.scratch_moving();
        if !self.activation_deferred {
            for (i, w) in self.windows.iter_mut().enumerate() {
                w.set_activated(!self.lock.active && !desktop && Some(i) == top);
            }
        }
        let modal = self.auth.is_open() || self.modal_keyboard_wanted();
        self.modal_keyboard_focus = self.modal_keyboard_wanted();
        let target = if self.lock.active {
            self.lock_focus()
        } else if modal || self.shell.switcher.is_some() || self.shell.ring.is_some() {
            None
        } else if let Some(layer) = self.layer_keyboard_target() {
            Some(layer)
        } else if desktop {
            None
        } else {
            top.and_then(|i| self.windows[i].wl_surface().cloned())
        };
        let keyboard = self.keyboard.clone();
        if keyboard.current_focus() != target {
            self.clear_all_forwarded_pressed_keys();
            keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
        self.sync_pointer_constraint();
        self.shell.topbar_dirty = true;
        self.pointer_focus_dirty = true;
        self.dock_model_dirty = true;
        self.needs_redraw = true;
        self.sync_appmenu_focus();
        self.api_sync();
        self.foreign_sync();
        self.sync_immediate_suspended_states();
        self.sync_game_mode();
    }

    /// Mints a compositor-owned `xdg_activation_v1` token (10 s TTL) for launches, tray clicks,
    /// and notification actions so single-instance programs raise cleanly.
    pub(crate) fn mint_activation_token(&mut self) -> String {
        let token = self
            .xdg_activation_state
            .create_external_token(None)
            .0
            .clone();
        let value = token.as_str().to_string();
        let _ = self.loop_handle.insert_source(
            Timer::from_duration(Duration::from_secs(10)),
            move |_, _, state| {
                state.xdg_activation_state.remove_token(&token);
                TimeoutAction::Drop
            },
        );
        value
    }

    /// Resolves the direct parent window ID for `self.windows[idx]`:
    /// 1. Explicit Wayland parent (`xdg_toplevel.set_parent` or `xdg_foreign` `set_parent_of`);
    /// 2. For parentless modal dialogs (`xdg_wm_dialog_v1`), the topmost mapped non-modal native
    ///    Wayland window of the same client PID on the same Space.
    pub(crate) fn parent_window_id_of(&self, idx: usize) -> Option<u64> {
        let w = self.windows.get(idx)?;
        if let Some(parent_surface) = w.toplevel().and_then(|t| t.parent()) {
            return self
                .windows
                .iter()
                .find(|p| p.id != w.id && p.wl_surface() == Some(&parent_surface))
                .map(|p| p.id);
        }
        if w.modal {
            let surface = w.wl_surface()?;
            if !crate::xwayland::is_xwayland_surface(surface) {
                let pid = crate::handlers::surface_client_pid(surface)?;
                return self
                    .windows
                    .iter()
                    .rev()
                    .find(|p| {
                        p.id != w.id
                            && p.mapped
                            && !p.modal
                            && p.space == w.space
                            && p.wl_surface().is_some_and(|ps| {
                                !crate::xwayland::is_xwayland_surface(ps)
                                    && crate::handlers::surface_client_pid(ps) == Some(pid)
                            })
                    })
                    .map(|p| p.id);
            }
        }
        None
    }

    /// Collects all mapped descendant dialog IDs of `parent_id` (up to depth 4), in bottom-to-top order.
    pub(crate) fn collect_child_dialog_ids(&self, parent_id: u64) -> Vec<u64> {
        let mut parents = vec![parent_id];
        let mut children = Vec::new();
        for _ in 0..4 {
            let mut added = false;
            for (i, w) in self.windows.iter().enumerate() {
                if !w.mapped || children.contains(&w.id) || parents.contains(&w.id) {
                    continue;
                }
                if self
                    .parent_window_id_of(i)
                    .is_some_and(|pid| parents.contains(&pid))
                {
                    children.push(w.id);
                    parents.push(w.id);
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        children
    }

    /// Keeps visible transient/modal child dialogs (`xdg_toplevel.set_parent`, `xdg_foreign`,
    /// `xdg_wm_dialog_v1`) strictly above their parent windows so clicking or activating a parent
    /// never buries a modal confirmation or file dialog underneath it.
    fn keep_child_dialogs_above_parents(&mut self) {
        if self.windows.len() < 2 {
            return;
        }
        // Keep child dialogs on the same Space/visibility as their mapped parent (transitively).
        for _ in 0..4 {
            let mut synced = false;
            let mut updates: Vec<(usize, u32, bool)> = Vec::new();
            for i in 0..self.windows.len() {
                let w = &self.windows[i];
                if !w.mapped || w.minimized {
                    continue;
                }
                if let Some(pid) = self.parent_window_id_of(i) {
                    if let Some(p) = self.windows.iter().find(|p| p.id == pid && p.mapped) {
                        if w.space != p.space || w.off_space != p.off_space {
                            updates.push((i, p.space, p.off_space));
                        }
                    }
                }
            }
            for (i, space, off_space) in updates {
                self.windows[i].space = space;
                self.windows[i].off_space = off_space;
                synced = true;
            }
            if !synced {
                break;
            }
        }

        let mut edges: Vec<(u64, u64)> = Vec::new();
        for i in 0..self.windows.len() {
            let w = &self.windows[i];
            if !w.mapped || w.minimized {
                continue;
            }
            if let Some(pid) = self.parent_window_id_of(i) {
                if self
                    .windows
                    .iter()
                    .any(|p| p.id == pid && p.mapped && !p.minimized)
                {
                    edges.push((w.id, pid));
                }
            }
        }
        if edges.is_empty() {
            return;
        }
        let mut order: Vec<u64> = self.windows.iter().map(|w| w.id).collect();
        if !enforce_child_dialog_order(&mut order, &edges) {
            return;
        }
        let mut old: Vec<Option<ManagedWindow>> = std::mem::take(&mut self.windows)
            .into_iter()
            .map(Some)
            .collect();
        let mut reordered = Vec::with_capacity(old.len());
        for id in order {
            if let Some(slot) = old
                .iter_mut()
                .find(|w| w.as_ref().is_some_and(|win| win.id == id))
            {
                if let Some(win) = slot.take() {
                    reordered.push(win);
                }
            }
        }
        self.windows = reordered;
    }

    /// Un-minimizes any mapped child dialogs belonging to `parent_id` and lifts them above the
    /// parent. Returns `true` if at least one hidden child dialog was restored.
    pub(crate) fn restore_minimized_child_dialogs(&mut self, parent_id: u64) -> bool {
        let Some(parent_idx) = self.windows.iter().position(|w| w.id == parent_id) else {
            return false;
        };
        let parent_space = self.windows[parent_idx].space;
        let parent_off_space = self.windows[parent_idx].off_space;
        let restored_ids: Vec<u64> = self
            .collect_child_dialog_ids(parent_id)
            .into_iter()
            .filter(|id| self.windows.iter().any(|w| w.id == *id && w.minimized))
            .collect();
        if restored_ids.is_empty() {
            return false;
        }
        for id in restored_ids {
            if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
                let mut child = self.windows.remove(pos);
                child.minimized = false;
                child.auto_minimized = false;
                child.space = parent_space;
                child.off_space = parent_off_space;
                self.windows.push(child);
            }
        }
        self.shell.dock_dirty = true;
        true
    }

    /// When focus moves to another application on the same display and desktop, a displaced
    /// fullscreen window is minimized automatically (keeping its `Alt+Tab` MRU slot via
    /// `auto_minimized`) so a 4K 3D game does not keep compositing and blurring behind maximized
    /// desktop apps. Managed `Tile`/`Tape` columns exit fullscreen back into their tile instead.
    fn auto_minimize_displaced_fullscreen(&mut self) {
        if !crate::game_mode::game_mode_enabled()
            || self.lock.active
            || self.shell.scratch_open
            || self.mission_open()
            || self.shell.desktop.focused
        {
            return;
        }
        let candidates: Vec<usize> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                w.is_visible()
                    && w.fullscreen
                    && !w.larvis
                    && !w.pip
                    && w.space != crate::scratch::SCRATCH_SPACE
            })
            .map(|(i, _)| i)
            .collect();
        for fs_idx in candidates {
            let r = self.window_monitor(fs_idx);
            let Some(top_id) = crate::render::top_window_on(&self.windows, r).map(|w| w.id) else {
                continue;
            };
            if top_id == self.windows[fs_idx].id {
                continue;
            }
            let Some(top_idx) = self.windows.iter().position(|w| w.id == top_id) else {
                continue;
            };
            if self.windows[top_idx].space != self.windows[fs_idx].space
                || self.windows[top_idx].larvis
                || self.app_key(&self.windows[top_idx]) == self.app_key(&self.windows[fs_idx])
            {
                continue;
            }
            let is_child = self.windows[top_idx]
                .toplevel()
                .and_then(|t| t.parent())
                .is_some_and(|p| Some(&p) == self.windows[fs_idx].wl_surface());
            if is_child {
                continue;
            }
            if self.windows[fs_idx].managed_layout {
                self.set_window_fullscreen(fs_idx, false, r);
            } else {
                self.windows[fs_idx].minimized = true;
                self.windows[fs_idx].auto_minimized = true;
                self.shell.dock_dirty = true;
            }
        }
    }

    pub fn is_game_window(&self, w: &ManagedWindow) -> bool {
        let aux = self.auxiliary_game_window(w);
        if aux || w.is_builtin() || w.larvis || w.pip {
            return false;
        }
        let desktop_is_game = match self.app_key(w) {
            AppKey::App(i) => self.app_registry.apps.get(i).is_some_and(|a| a.is_game),
            AppKey::Window(_) => false,
        };
        let xwayland = w
            .wl_surface()
            .is_some_and(crate::xwayland::is_xwayland_surface);
        let pointer_constrained = self
            .active_constraint
            .as_ref()
            .is_some_and(|c| Some(&c.surface) == w.wl_surface());
        crate::game_mode::classify_game_window(
            &w.app_id,
            &w.title,
            w.fullscreen,
            xwayland,
            desktop_is_game,
            pointer_constrained,
            w.is_builtin(),
            w.larvis,
            w.pip,
            aux,
        )
    }

    /// Immediately wakes newly focused/visible windows from `xdg_toplevel::State::Suspended`,
    /// and suspends all windows immediately under screen lock/blank. Suspending normal
    /// minimized/off-space/occluded windows is left to [`Self::sync_window_visibility_states`]
    /// after `animations.advance()` + scene composition so minimize animations never bounce
    /// `Suspended` on and off.
    pub fn sync_immediate_suspended_states(&mut self) {
        let locked_or_blanked = self.lock.active || self.power.blanked;
        let mission = self.mission_open();
        let states: Vec<Option<bool>> = self
            .windows
            .iter()
            .map(|w| {
                if !w.mapped || w.larvis {
                    return None;
                }
                if locked_or_blanked {
                    Some(true)
                } else if w.activated
                    || mission
                    || (!w.minimized && !w.off_space && self.animations.draws_window(w))
                {
                    Some(false)
                } else {
                    None
                }
            })
            .collect();
        for (w, want) in self.windows.iter_mut().zip(states) {
            if let Some(suspended) = want {
                w.set_suspended(suspended);
            }
        }
    }

    /// Synchronizes `xdg_toplevel::State::Suspended` and Game Mode / App Nap with the actual
    /// rendered `shown_windows` set (which includes opaque occlusion culling).
    pub fn sync_window_visibility_states(&mut self) {
        let locked_or_blanked = self.lock.active || self.power.blanked;
        if self.shown_windows.is_empty() && !locked_or_blanked {
            return;
        }
        let want_states: Vec<Option<bool>> = self
            .windows
            .iter()
            .map(|w| {
                if !w.mapped || w.larvis {
                    return None;
                }
                let shown = self.window_shown(w);
                let animating = self.animations.draws_window(w);
                let want_suspended = locked_or_blanked || (!w.activated && !shown && !animating);
                Some(want_suspended)
            })
            .collect();
        for (w, want) in self.windows.iter_mut().zip(want_states) {
            if let Some(suspended) = want {
                w.set_suspended(suspended);
            }
        }
        self.sync_game_mode();
    }

    pub fn sync_game_mode(&mut self) {
        if self.debug_input_only || self.larvis_desktop {
            return;
        }
        let enabled = crate::game_mode::game_mode_enabled();
        let has_shown = !self.shown_windows.is_empty();
        let any_game = enabled
            && self
                .windows
                .iter()
                .any(|w| w.mapped && self.is_game_window(w));
        let any_hidden = enabled
            && self.windows.iter().any(|w| {
                w.mapped
                    && !w.larvis
                    && !w.is_builtin()
                    && !self.auxiliary_game_window(w)
                    && !(w.activated && w.is_visible())
                    && (w.minimized || w.off_space || (has_shown && !self.window_shown(w)))
            });
        let mut samples = Vec::new();
        if any_game || any_hidden {
            for w in &self.windows {
                if !w.mapped || w.larvis || w.is_builtin() || self.auxiliary_game_window(w) {
                    continue;
                }
                let xwayland = w
                    .wl_surface()
                    .is_some_and(crate::xwayland::is_xwayland_surface);
                let wl_client_pid = w.wl_surface().and_then(crate::handlers::surface_client_pid);
                let shown = !w.minimized && !w.off_space && (!has_shown || self.window_shown(w));
                samples.push(crate::game_mode::WindowSample {
                    id: w.id,
                    wl_client_pid,
                    xwayland,
                    fullscreen: w.fullscreen,
                    minimized: w.minimized,
                    visible: w.is_visible(),
                    shown,
                    focused: w.activated && w.is_visible(),
                    is_game: self.is_game_window(w),
                    app_id: w.app_id.clone(),
                    title: w.title.clone(),
                });
            }
        }
        self.game_mode.sync(crate::game_mode::Snapshot {
            enabled,
            x11_display: crate::xwayland::display(),
            satellite_pid: self.xwayland.as_ref().and_then(|x| x.running_pid),
            windows: samples,
        });
    }

    pub fn modal_keyboard_wanted(&self) -> bool {
        (self.shell.control_center_open
            && self.shell.cc.page == crate::control_panel::Page::Password)
            || self.shell.spotlight_open
            || self.shell.launchpad.is_some()
            || self.mission_open()
    }

    pub fn sync_modal_keyboard_focus(&mut self) {
        let want = self.modal_keyboard_wanted();
        if want != self.modal_keyboard_focus {
            self.modal_keyboard_focus = want;
            self.refresh_focus();
        }
    }

    pub fn mark_builtin_windows_dirty(&mut self) {
        for w in &mut self.windows {
            if w.is_builtin() {
                w.dirty = true;
            }
        }
    }

    pub fn maybe_launch_autostart(&mut self) {
        // Login items start after the password, like on macOS: on the login screen the previous
        // session's programs may still be exiting, and a single-instance app (MouseVPN) started
        // then handed itself to the dying instance and quit. unlock_session() calls us again.
        if !self.appmenu_ready || (self.lock.active && self.lock.login_mode) {
            return;
        }
        if let Some(cmd) = self.pending_autostart.take() {
            crate::apps::spawn_wayland_command(&cmd, &self.wayland_socket_name);
        }
        if !self.autostart_launched
            && self.system_preferences.loaded
            && (self.own_session || std::env::var_os("FEATHER_AUTOSTART").is_some())
        {
            self.autostart_launched = true;
            let mut started = Vec::new();
            for item in self
                .system_preferences
                .autostart
                .iter()
                .filter(|i| i.enabled)
            {
                crate::apps::spawn_wayland_command(&item.exec, &self.wayland_socket_name);
                started.push(item.exec.clone());
            }
            self.reopen_previous_session(&started);
            self.warn_xwayland_missing();
        }
    }

    pub fn apply_cursor(&mut self, image: CursorImageStatus) {
        self.cursor.status = image.clone();
        if self.larvis_desktop && !self.larvis_manual_input {
            self.needs_redraw = true;
            return;
        }
        let image = if self.pointer_locked() {
            CursorImageStatus::Hidden
        } else {
            image
        };
        let window = match &self.backend {
            crate::backend::Backend::Winit(b) => b.window(),
            crate::backend::Backend::Drm(_) => {
                self.needs_redraw = true;
                return;
            }
        };
        match image {
            CursorImageStatus::Hidden => window.set_cursor_visible(false),
            CursorImageStatus::Named(icon) => {
                window.set_cursor(icon);
                window.set_cursor_visible(true);
            }
            CursorImageStatus::Surface(_) => {
                window.set_cursor(CursorIcon::Default);
                window.set_cursor_visible(true);
            }
        }
    }

    pub fn apply_hidpi_scale(&mut self, new_scale: f64) {
        let clamped = new_scale.clamp(1.0, 2.5);
        let ratio = self.scale_factor / clamped;
        self.scale_factor = clamped;
        set_ui_scale(clamped as f32);

        let old: Vec<_> = self.monitors.iter().map(|m| m.info.clone()).collect();
        let host_window_layout = !self.backend.is_drm()
            && self.virtual_displays.is_none()
            && !self.monitor_layout_loaded;
        for m in &mut self.monitors {
            let r = &mut m.info.rect;
            (r.w, r.h) = m.info.rotation.logical_size(m.info.mode, clamped);
            if host_window_layout {
                r.w = r.w.max(640);
                r.h = r.h.max(480);
            }
            r.x = (f64::from(r.x) * ratio).round() as i32;
            r.y = (f64::from(r.y) * ratio).round() as i32;
        }
        self.cursor.clear_cache();
        for win in &mut self.windows {
            win.dirty = true;
            if let WindowBackend::Wayland(ref toplevel) = win.backend {
                with_states(toplevel.wl_surface(), |states| {
                    fractional_scale::with_fractional_scale(states, |fs| {
                        fs.set_preferred_scale(crate::xwayland::preferred_scale(
                            crate::xwayland::is_xwayland_surface(toplevel.wl_surface()),
                            self.xwayland_hidpi,
                            win.fullscreen,
                            clamped,
                        ))
                    })
                });
                // Static X11 clients may not redraw for a DPI change. A configure
                // makes satellite commit its pending viewport even without damage.
                if crate::xwayland::is_xwayland_surface(toplevel.wl_surface())
                    && toplevel.is_initial_configure_sent()
                {
                    toplevel.send_configure();
                }
            }
        }
        if let Some(surface) = self
            .pointer
            .current_focus()
            .filter(crate::xwayland::is_xwayland_surface)
        {
            self.reenter_pointer_if_on(&surface);
        }
        self.finish_monitor_change(&old);
        self.needs_redraw = true;
    }

    pub fn open_or_focus_builtin(&mut self, kind: BuiltinWindowKind) {
        if let Some(pos) = self
            .windows
            .iter()
            .position(|w| matches!(w.backend, WindowBackend::Builtin(k) if k == kind))
        {
            let mut win = self.windows.remove(pos);
            win.minimized = false;
            self.windows.push(win);
        } else {
            let id = self.next_win_id;
            self.next_win_id += 1;
            let offset = ((self.windows.len() as i32) % 5) * 30;
            let r = self.monitor_at(self.pointer_location.x, self.pointer_location.y);
            let x = r.x + (r.w / 2 - 260 + offset).max(32);
            let y = r.y + (TOP_BAR_HEIGHT + 54 + offset).max(TOP_BAR_HEIGHT + 12);
            let mut win = ManagedWindow::new_builtin(id, kind, x, y);
            if kind == BuiltinWindowKind::ShortcutsGuide {
                win.x = r.x + ((r.w - win.width) / 2).max(24);
                win.y = r.y + ((r.h - win.total_height()) / 2).max(TOP_BAR_HEIGHT + 12);
            }
            win.space = self.spaces.current;
            self.windows.push(win);
        }
        self.shell.dock_dirty = true;
        if !self.windows.is_empty() && !self.windows[self.windows.len() - 1].managed_layout {
            let i = self.windows.len() - 1;
            let r = self.window_monitor(i);
            let win = &mut self.windows[i];
            if kind == BuiltinWindowKind::SystemSettings
                && (self.backend.is_drm()
                    || self.virtual_displays.is_some()
                    || self.monitors.len() > 1)
            {
                if !win.maximized && !win.fullscreen && win.tiled.is_none() {
                    crate::monitors::fit_settings_to_monitor(win, r);
                }
            } else {
                win.resize_client(
                    win.width.min(r.w - 32),
                    win.height.min(r.h - TOP_BAR_HEIGHT - 48),
                );
                win.x = win.x.clamp(r.x, (r.x + r.w - win.width).max(r.x));
            }
        }
        if kind == BuiltinWindowKind::AboutFeather && self.system_preferences.loaded {
            self.request_system_preference(crate::system_preferences::Command::Refresh);
        }
        self.refresh_focus();
    }

    /// Name shown in bold in the menu bar: the frontmost app, like macOS
    pub fn active_window_title(&self) -> String {
        match self
            .windows
            .iter()
            .rev()
            .find(|w| w.is_visible() && !w.pip_ghost)
        {
            Some(w) => match self.app_key(w) {
                AppKey::App(i) => self.app_registry.apps[i].name.clone(),
                AppKey::Window(_) => w.title.clone(),
            },
            None => "Пёрышко".to_string(),
        }
    }

    /// Which app a window belongs to (unknown apps are grouped by app_id)
    pub fn app_key(&self, w: &ManagedWindow) -> AppKey {
        // Proton/UMU uses this placeholder for unrelated games and helper windows.
        if w.app_id.eq_ignore_ascii_case("steam_app_default") {
            return AppKey::Window(w.id);
        }
        if let Some(i) = self.app_registry.app_for_app_id(&w.app_id) {
            return AppKey::App(i);
        }
        let first = self
            .windows
            .iter()
            .filter(|o| o.mapped && !w.app_id.is_empty() && o.app_id == w.app_id)
            .map(|o| o.id)
            .min()
            .unwrap_or(w.id);
        AppKey::Window(first)
    }

    fn auxiliary_game_window(&self, w: &ManagedWindow) -> bool {
        crate::render::is_auxiliary_game_window(&self.windows, w)
    }

    fn icon_for_key(&self, key: AppKey, w: Option<&ManagedWindow>) -> (String, AppIcon) {
        match key {
            AppKey::App(i) => {
                let app = &self.app_registry.apps[i];
                (app.name.clone(), AppIcon::of(app))
            }
            AppKey::Window(_) => {
                let w = w.expect("window for unknown app");
                (
                    w.title.clone(),
                    AppIcon {
                        kind: crate::apps::IconKind::GenericApp,
                        name: crate::apps::window_icon_name(&w.app_id),
                    },
                )
            }
        }
    }

    /// Dock model: pinned apps, then running unpinned apps, then minimized windows
    pub fn build_dock_items(&self) -> Vec<DockItem> {
        let mut items = Vec::new();
        let keys: Vec<(AppKey, &ManagedWindow)> = self
            .windows
            .iter()
            .filter(|w| w.mapped && !w.larvis && !self.auxiliary_game_window(w))
            .map(|w| (self.app_key(w), w))
            .collect();

        // The pinned app currently being dragged out of the Dock leaves its slot
        let dragged = match &self.icon_drag {
            Some(IconDrag {
                source: DragSource::DockApp { id, pinned: true },
                active: true,
                ..
            }) => Some(id.as_str()),
            _ => None,
        };
        let pinned: Vec<usize> = self.pinned_indices();
        for &i in &pinned {
            let app = &self.app_registry.apps[i];
            if Some(app.id.as_str()) == dragged {
                continue;
            }
            items.push(DockItem {
                target: DockTarget::App(i),
                label: app.name.clone(),
                icon: AppIcon::of(app),
                windows: keys
                    .iter()
                    .filter(|(k, _)| *k == AppKey::App(i))
                    .count()
                    .min(255) as u8,
                minimized: keys
                    .iter()
                    .filter(|(k, w)| *k == AppKey::App(i) && w.minimized)
                    .count()
                    .min(255) as u8,
                pinned: true,
            });
        }

        let mut by_launch: Vec<&(AppKey, &ManagedWindow)> = keys.iter().collect();
        by_launch.sort_by_key(|(_, w)| w.id);
        let mut seen: Vec<AppKey> = Vec::new();
        for (key, w) in by_launch {
            if seen.contains(key) {
                continue;
            }
            seen.push(*key);
            if let AppKey::App(i) = key {
                if pinned.contains(i) {
                    continue;
                }
            }
            let (label, icon) = self.icon_for_key(*key, Some(w));
            let target = match key {
                AppKey::App(i) => DockTarget::App(*i),
                AppKey::Window(id) => DockTarget::Window(*id),
            };
            items.push(DockItem {
                target,
                label,
                icon,
                windows: keys.iter().filter(|(k, _)| k == key).count().min(255) as u8,
                minimized: keys
                    .iter()
                    .filter(|(k, w)| k == key && w.minimized)
                    .count()
                    .min(255) as u8,
                pinned: false,
            });
        }

        if !crate::theme::dock_minimize_to_app() {
            for (key, w) in keys.iter().filter(|(_, w)| w.minimized) {
                let (_, icon) = self.icon_for_key(*key, Some(w));
                items.push(DockItem {
                    target: DockTarget::Minimized(w.id),
                    label: w.title.clone(),
                    icon,
                    windows: 0,
                    minimized: 0,
                    pinned: false,
                });
            }
        }
        items.push(DockItem {
            target: DockTarget::Trash,
            label: "Корзина".into(),
            icon: AppIcon {
                kind: if self.trash_full {
                    crate::apps::IconKind::TrashFull
                } else {
                    crate::apps::IconKind::TrashEmpty
                },
                name: None,
            },
            windows: 0,
            minimized: 0,
            pinned: false,
        });
        items
    }

    pub fn build_window_dock_targets(&self) -> Vec<(u64, DockTarget)> {
        self.windows
            .iter()
            .filter(|w| w.mapped && !w.larvis && !self.auxiliary_game_window(w))
            .map(|w| {
                let target = match self.app_key(w) {
                    AppKey::App(i) => DockTarget::App(i),
                    AppKey::Window(rep_id) => DockTarget::Window(rep_id),
                };
                (w.id, target)
            })
            .collect()
    }

    /// Apps in most-recently-used order for Alt+Tab
    pub fn switcher_items(&self) -> Vec<SwitcherItem> {
        let mut items: Vec<SwitcherItem> = Vec::new();
        // Shown windows first (top of the stack = most recent, any desktop), including
        // fullscreen games auto-minimized on focus loss, then explicitly minimized windows.
        let order = self
            .windows
            .iter()
            .rev()
            .filter(|w| {
                w.mapped
                    && !w.larvis
                    && (!w.minimized || w.auto_minimized)
                    && !self.auxiliary_game_window(w)
            })
            .chain(self.windows.iter().rev().filter(|w| {
                w.mapped
                    && !w.larvis
                    && w.minimized
                    && !w.auto_minimized
                    && !self.auxiliary_game_window(w)
            }));
        for w in order {
            let key = self.app_key(w);
            if items.iter().any(|i| i.key == key) {
                continue;
            }
            let (label, icon) = self.icon_for_key(key, Some(w));
            items.push(SwitcherItem {
                key,
                window_id: w.id,
                label,
                icon,
            });
        }
        // Space changes update focus without moving windows in the global stacking order.
        // Anchor the actually focused app, preserving MRU order across all other spaces.
        if let Some(current) = self.focused_app() {
            if let Some(i) = items.iter().position(|item| item.key == current) {
                let current = items.remove(i);
                items.insert(0, current);
            }
        }
        items
    }

    /// App of the frontmost visible window
    pub fn focused_app(&self) -> Option<AppKey> {
        self.windows
            .iter()
            .rev()
            .find(|w| w.is_visible() && !w.pip_ghost && !w.larvis && !self.auxiliary_game_window(w))
            .map(|w| self.app_key(w))
    }

    /// Minimizes ("hides") every window whose app matches `pred`
    fn set_app_minimized(&mut self, pred: impl Fn(AppKey) -> bool) {
        let keys: Vec<(u64, AppKey)> = self
            .windows
            .iter()
            .filter(|w| w.mapped)
            .map(|w| (w.id, self.app_key(w)))
            .collect();
        for (id, key) in keys {
            if pred(key) {
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                    w.minimized = true;
                }
            }
        }
        self.refresh_focus();
    }

    /// Snapshot of the frontmost app for the App / Window menus
    pub fn build_menu_context(&self) -> MenuContext {
        let space_mode = self.current_space_mode();
        let shelf_open = self.drop_shelf.is_open();
        let pip_fallback = self
            .windows
            .iter()
            .rev()
            .find(|w| w.pip && w.is_visible())
            .map(|w| (w.pip, w.pip_ghost));
        let Some(top) = self
            .windows
            .iter()
            .rev()
            .find(|w| w.is_visible() && !w.pip_ghost && !w.larvis)
        else {
            return MenuContext {
                space_mode,
                shelf_open,
                pip: pip_fallback.map_or(false, |p| p.0),
                pip_ghost: pip_fallback.map_or(false, |p| p.1),
                ..MenuContext::default()
            };
        };
        let key = self.app_key(top);
        let app_name = self.active_window_title();
        let windows = self
            .windows
            .iter()
            .filter(|w| w.mapped && self.app_key(w) == key)
            .map(|w| (w.id, w.title.clone(), w.id == top.id, w.minimized))
            .collect();
        let pinned = match key {
            AppKey::App(i)
                if self.app_registry.apps[i].id == crate::apps::AppRegistry::PERMANENT =>
            {
                None
            }
            AppKey::App(i) => Some(self.is_pinned(i)),
            AppKey::Window(_) => None,
        };
        let (pip, pip_ghost) = if top.pip {
            (true, top.pip_ghost)
        } else {
            pip_fallback.unwrap_or((false, false))
        };
        MenuContext {
            app_name,
            windows,
            focused_is_wayland: !top.is_builtin(),
            pinned,
            space_mode,
            shelf_open,
            pip,
            pip_ghost,
        }
    }

    /// Brings all windows of an app to the front (macOS semantics); launches it if not running
    pub fn activate_app(&mut self, key: AppKey) {
        let ids: Vec<u64> = self
            .windows
            .iter()
            .filter(|w| w.mapped && !w.larvis && self.app_key(w) == key)
            .map(|w| w.id)
            .collect();
        if ids.is_empty() {
            if let AppKey::App(i) = key {
                self.launch_app_instance(i);
            }
            return;
        }
        self.leave_larvis_desktop();
        // In front of the Подложка: only its own windows can come forward without closing it
        if self.shell.scratch_open
            && !self
                .windows
                .iter()
                .any(|w| ids.contains(&w.id) && w.space == crate::scratch::SCRATCH_SPACE)
        {
            self.set_scratch_open(false);
        }
        // Nothing of it on this desktop: go where its most recent window is
        let here = self
            .windows
            .iter()
            .any(|w| ids.contains(&w.id) && !w.minimized && w.space == self.spaces.current);
        if !here {
            if let Some(id) = self
                .windows
                .iter()
                .rev()
                .find(|w| ids.contains(&w.id) && !w.minimized)
                .map(|w| w.id)
            {
                self.reveal_window_space(id);
            }
        }
        // Restore any fullscreen windows of this app that were auto-minimized on focus loss
        for w in &mut self.windows {
            if ids.contains(&w.id) && w.minimized && w.auto_minimized {
                w.minimized = false;
                w.auto_minimized = false;
                w.space = self.spaces.current;
                w.off_space = false;
            }
        }
        let real_ids: Vec<u64> = self
            .windows
            .iter()
            .filter(|w| ids.contains(&w.id) && !self.auxiliary_game_window(w))
            .map(|w| w.id)
            .collect();
        let check_ids = if real_ids.is_empty() { &ids } else { &real_ids };
        let all_minimized = check_ids
            .iter()
            .all(|id| self.windows.iter().any(|w| w.id == *id && w.minimized));
        if all_minimized {
            // Restore only the most recent one, like clicking a Dock icon on macOS
            if let Some(&id) = check_ids.last() {
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                    w.minimized = false;
                    w.auto_minimized = false;
                    w.space = self.spaces.current;
                    w.off_space = false;
                }
            }
        }
        // Raise visible windows of the app, keeping their relative order
        let (mut app_wins, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.windows)
            .into_iter()
            .partition(|w| ids.contains(&w.id) && !w.minimized);
        let raised_ids: Vec<u64> = app_wins.iter().map(|w| w.id).collect();
        self.windows = rest;
        self.windows.append(&mut app_wins);
        for id in raised_ids {
            self.restore_minimized_child_dialogs(id);
        }
        self.refresh_focus();
    }

    pub fn toggle_appearance(&mut self) {
        let next = match appearance() {
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::Light,
        };
        set_appearance(next);
        // GTK programs follow (Firefox, GTK 3/4, libadwaita) when ours is the session
        if self.gtk_theme && self.own_session {
            crate::gtk_theme::apply(next == Appearance::Dark);
        }
        self.shell.theme = WallpaperTheme::for_appearance(next);
        self.shell.invalidate_all();
        self.drop_shelf.mark_dirty();
        for w in &mut self.windows {
            w.dirty = true;
        }
        self.dock_model_dirty = true;
        self.save_settings();
    }

    pub fn save_settings(&self) {
        let settings = crate::settings::Settings {
            show_about: self.show_about,
            restore_session: self.restore_session,
            caffeine: self.shell.caffeine,
            clipboard_history: self.clip_history.enabled,
            first_run_completed: self.first_run_completed,
            power: self.power.preferences,
            pointer: self.pointer_config.clone(),
            appearance: appearance(),
            accent_color: crate::theme::accent_color(),
            highlight_color: crate::theme::highlight_choice(),
            text_size: crate::theme::text_size(),
            high_contrast: crate::theme::high_contrast(),
            reduce_transparency: crate::theme::reduce_transparency(),
            sticky_keys: self.sticky_keys,
            language: crate::theme::lang(),
            region: crate::theme::region(),
            use_24h_time: crate::theme::use_24h_time(),
            first_weekday_monday: crate::theme::first_weekday_monday(),
            metric_units: crate::theme::metric_units(),
            screenshot_format: crate::screenshot::format(),
            screenshot_dir: crate::screenshot::custom_dir(),
            screen_capture_policy: self.screen_capture_policy,
            screen_capture_cursor: self.screen_capture_cursor,
            screen_capture_apps: self.screen_capture_apps.clone(),
            wallpaper: self.shell.theme,
            wallpaper_image: self.shell.wallpaper_image.clone(),
            wallpaper_prefs: self.shell.wallpaper_prefs,
            default_browser: self.system_preferences.browser.clone(),
            default_terminal: Some(self.system_preferences.terminal.clone()),
            default_file_manager: Some(self.system_preferences.file_manager.clone()),
            scale: self.explicit_scale,
            xwayland_hidpi: self.xwayland_hidpi,
            dock_zoom: self.shell.dock_zoom_enabled,
            dock_locked: self.dock_locked,
            dock_size: crate::theme::dock_icon(),
            dock_autohide: crate::theme::dock_autohide(),
            dock_minimize_to_app: crate::theme::dock_minimize_to_app(),
            game_mode: crate::game_mode::game_mode_enabled(),
            dock_edge: crate::theme::dock_edge(),
            gtk_theme: self.gtk_theme,
            do_not_disturb: self.shell.dnd_enabled,
            dnd_schedule: self.shell.dnd_schedule,
            notify_apps: self.shell.notify_apps.clone(),
            notify_sounds: self.shell.notify_sounds,
            dnd_urgent: self.shell.dnd_urgent,
            sounds: self.sound_preferences,
            hot_corners: self.hot_corners.actions,
            night: self.night.prefs,
            dock: Some(self.dock_pins.clone()),
            drop_shelf_pos: self.drop_shelf.pos(),
            animations: self.animations.enabled(),
            animation_speed: crate::animation::speed(),
            tray_colored_icons: crate::tray_icon::colored(),
            keyboard: self.keyboard_config.clone(),
            keybindings: self.keybindings.clone(),
            display: self.display_preference.clone(),
            monitor_layout: self.monitor_preferences.clone(),
            output_preferences: self.output_preferences.clone(),
        };
        if let Some(worker) = &self.preferences {
            worker.save(settings);
        }
    }

    /// Registry indices of pinned apps, in Dock order (unknown ids are skipped)
    pub fn pinned_indices(&self) -> Vec<usize> {
        let permanent = self
            .app_registry
            .index_of(crate::apps::AppRegistry::PERMANENT);
        // Old configs may omit Files; otherwise its saved position is authoritative.
        permanent
            .filter(|_| {
                !self
                    .dock_pins
                    .iter()
                    .any(|id| id == crate::apps::AppRegistry::PERMANENT)
            })
            .into_iter()
            .chain(
                self.dock_pins
                    .iter()
                    .filter_map(|id| self.app_registry.index_of(id)),
            )
            .collect()
    }

    pub fn is_pinned(&self, app: usize) -> bool {
        let id = &self.app_registry.apps[app].id;
        id == crate::apps::AppRegistry::PERMANENT || self.dock_pins.iter().any(|p| p == id)
    }

    /// `at` is a place among the pinned icons the Dock shows (without this app), as dropped
    pub fn pin_app(&mut self, id: &str, at: Option<usize>) {
        let shown: Vec<String> = self
            .pinned_indices()
            .into_iter()
            .map(|i| self.app_registry.apps[i].id.clone())
            .collect();
        let at = crate::apps::pin_position(&self.dock_pins, &shown, id, at);
        self.dock_pins.retain(|p| p != id);
        self.dock_pins.insert(at, id.to_string());
        self.dock_model_dirty = true;
        self.save_settings();
    }

    pub fn unpin_app(&mut self, id: &str) {
        if id == crate::apps::AppRegistry::PERMANENT {
            return;
        }
        self.dock_pins.retain(|p| p != id);
        self.dock_model_dirty = true;
        self.save_settings();
    }

    // ───────── Dragging apps between Launchpad and the Dock ─────────

    pub fn begin_icon_press(
        &mut self,
        source: DragSource,
        icon: AppIcon,
        label: String,
        click: ShellClickAction,
    ) {
        let pos = self.pointer_location;
        self.icon_drag = Some(IconDrag {
            source,
            start: (pos.x, pos.y),
            active: false,
            ghost: Ghost { icon, label },
            click,
        });
    }

    /// Pointer moved while an icon is pressed: start/continue dragging
    pub fn update_icon_drag(&mut self) {
        let pos = self.pointer_location;
        let Some(drag) = self.icon_drag.as_mut() else {
            return;
        };
        if matches!(drag.source, DragSource::DockOther) {
            return;
        }
        // Keep normal click handling on release, without a ghost or a drop target.
        if self.dock_locked {
            return;
        }
        if !drag.active {
            let moved = ((pos.x - drag.start.0).powi(2) + (pos.y - drag.start.1).powi(2)).sqrt();
            if moved < 6.0 {
                return;
            }
            drag.active = true;
            let ghost = drag.ghost.clone();
            let from_launchpad = matches!(drag.source, DragSource::Launchpad { .. });
            self.shell.set_ghost(Some(ghost));
            self.shell.dock_dragging = true;
            self.shell.close_menus();
            self.shell.update_pointer_hover(-1000.0, -1000.0);
            if from_launchpad {
                // Reveal the Dock to drop onto, like dragging out of Launchpad on macOS
                self.shell.launchpad = None;
            }
            self.dock_model_dirty = true;
        }
        // Over a program's window: hand over to a real Wayland drag of a launcher file
        if let DragSource::Launchpad { app } = drag.source {
            if self
                .windows
                .iter()
                .any(|w| w.is_visible() && w.contains_point(pos.x, pos.y))
                && self.launchpad_drag_to_client(app)
            {
                self.needs_redraw = true;
                return;
            }
        }
        let Some(drag) = self.icon_drag.as_mut() else {
            return;
        };
        let can_pin = !matches!(drag.source, DragSource::DockApp { pinned: false, .. })
            || self.shell.dock_in_pinned_section(pos.x, pos.y);
        let gap = (can_pin && self.shell.dock_in_drop_zone(pos.x, pos.y))
            .then(|| self.shell.dock_insert_index(pos.x, pos.y));
        self.shell.set_dock_gap(gap);
        self.needs_redraw = true;
    }

    /// Button released: a click if the icon never moved, otherwise a drop
    pub fn finish_icon_press(&mut self) {
        let Some(drag) = self.icon_drag.take() else {
            return;
        };
        self.shell.set_ghost(None);
        self.shell.dock_dragging = false;
        let gap = self.shell.dock_gap.take();
        self.shell.dock_dirty = true;
        self.dock_model_dirty = true;
        self.needs_redraw = true;

        // A blocked drag must not turn into a launch/activation at its release point.
        let pos = self.pointer_location;
        if self.dock_locked
            && ((pos.x - drag.start.0).hypot(pos.y - drag.start.1) >= 6.0 || drag.active)
        {
            return;
        }
        if !drag.active {
            self.execute_shell_action(drag.click);
            return;
        }
        let in_dock = self.shell.dock_in_drop_zone(pos.x, pos.y);
        match drag.source {
            DragSource::DockApp { id, pinned } => {
                if in_dock && gap.is_some() {
                    self.pin_app(&id, gap);
                } else if pinned && id != crate::apps::AppRegistry::PERMANENT {
                    self.unpin_app(&id);
                    self.shell.notify("Удалено из Dock", drag.ghost.label);
                }
            }
            DragSource::Launchpad { app } => {
                if in_dock {
                    let id = self.app_registry.apps[app].id.clone();
                    self.pin_app(&id, gap);
                } else if self.over_bare_desktop(pos.x, pos.y) {
                    // Onto the desktop (or a folder icon on it): a launcher, like macOS aliases
                    self.add_launcher(app, pos.x, pos.y);
                }
            }
            DragSource::DockOther => {}
        }
    }

    /// Fast launches stay still; only a launch without a window after 200 ms bounces.
    pub fn launch_app_instance(&mut self, i: usize) {
        let app = &self.app_registry.apps[i];
        let action = ShellClickAction::LaunchApp(app.action.clone(), app.name.clone());
        let builtin = app.is_builtin();
        self.execute_shell_action(action);
        if !builtin && self.animations.enabled() {
            let first = self.next_win_id;
            let launch = Instant::now();
            self.shell.pending_bounce = Some(launch);
            if self.shell.bounce.take().is_some() {
                self.shell.dock_dirty = true;
                self.needs_redraw = true;
            }
            let _ = self.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(200)),
                move |_, _, state| {
                    if state.shell.pending_bounce == Some(launch) {
                        state.shell.pending_bounce = None;
                        let appeared = state.windows.iter().any(|w| {
                            w.mapped && w.id >= first && state.app_key(w) == AppKey::App(i)
                        });
                        if !appeared && state.animations.enabled() {
                            state.shell.start_bounce(i, first, &mut state.fonts);
                            state.needs_redraw = true;
                        }
                    }
                    TimeoutAction::Drop
                },
            );
        }
    }

    /// A launched program still without a window after 20 s hangs somewhere: log where its
    /// processes wait, once. Nothing runs while waiting; one timer per launch.
    fn watch_launch(&mut self, sid: i32, cmd: String) {
        let first = self.next_win_id;
        let _ = self.loop_handle.insert_source(Timer::from_duration(Duration::from_secs(20)), move |_, _, state| {
            let has_window = state.windows.iter().filter(|w| w.id >= first).any(|w| {
                w.wl_surface()
                    .and_then(|s| smithay::reexports::wayland_server::Resource::client(s))
                    .and_then(|c| c.get_credentials(&state.display_handle).ok())
                    .is_some_and(|c| feather_ui::process::session_of(c.pid) == Some(sid))
            });
            if !has_window {
                let waits = feather_ui::process::describe_session(sid);
                if !waits.is_empty() {
                    tracing::warn!("Нет окна через 20 с после запуска: {cmd}; процессы (pid имя состояние wchan): {}", waits.join("; "));
                }
            }
            TimeoutAction::Drop
        });
    }

    /// Stops the bounce once the launched app has a window (after the current jump)
    pub fn advance_bounce(&mut self) {
        let Some(b) = self.shell.bounce.as_ref() else {
            return;
        };
        let (app, first) = (b.app, b.first_new_window);
        let now = Instant::now();
        if self
            .windows
            .iter()
            .any(|w| w.mapped && w.id >= first && self.app_key(w) == AppKey::App(app))
        {
            if let Some(b) = self.shell.bounce.as_mut() {
                b.finish(now);
            }
        }
        let over = self.shell.bounce.as_ref().is_some_and(|b| b.offset(now).1);
        if over {
            self.shell.bounce = None;
            self.shell.dock_dirty = true;
        }
        self.needs_redraw = true;
    }

    /// Right click on a Dock icon: the app's windows, a new window, pin, quit
    pub fn open_dock_menu_for(&mut self, target: DockTarget, anchor: R) {
        if target == DockTarget::Trash {
            let mut items = vec![("Открыть".to_string(), DockMenuAction::Open)];
            if self.trash_full {
                items.push(("Очистить Корзину…".to_string(), DockMenuAction::EmptyTrash));
            }
            items.push(self.dock_minimize_menu_item());
            items.push(self.dock_lock_menu_item());
            items.push(("Настройки Dock…".to_string(), DockMenuAction::DockSettings));
            self.shell
                .open_dock_menu(target, anchor, items, &mut self.fonts);
            return;
        }
        let key = self.dock_target_key(target);
        let running = match target {
            DockTarget::App(i) => self
                .windows
                .iter()
                .any(|w| w.mapped && self.app_key(w) == AppKey::App(i)),
            DockTarget::Window(_) | DockTarget::Minimized(_) => true,
            DockTarget::Trash => false,
        };
        let mut items = Vec::new();
        if let (true, Some(key)) = (running, key) {
            let front = self
                .windows
                .iter()
                .rev()
                .find(|w| w.is_visible())
                .map(|w| w.id);
            let mut min_count = 0usize;
            for w in self
                .windows
                .iter()
                .filter(|w| w.mapped && self.app_key(w) == key)
            {
                if w.minimized {
                    min_count += 1;
                }
                let mark = if Some(w.id) == front {
                    "✓ "
                } else if w.minimized {
                    "◇ "
                } else {
                    "    "
                };
                let title = if w.title.is_empty() {
                    "Без названия".to_string()
                } else {
                    w.title.chars().take(48).collect()
                };
                items.push((format!("{mark}{title}"), DockMenuAction::Window(w.id)));
            }
            if min_count >= 2 && !matches!(target, DockTarget::Minimized(_)) {
                items.push((
                    "Развернуть все окна".to_string(),
                    DockMenuAction::RestoreAllWindows,
                ));
            }
        } else {
            items.push(("Открыть".to_string(), DockMenuAction::Open));
        }
        if let DockTarget::App(i) = target {
            if running && !self.app_registry.apps[i].is_builtin() {
                items.push(("Новое окно".to_string(), DockMenuAction::NewWindow));
            }
        }
        if let DockTarget::App(i) = target {
            if self.app_registry.apps[i].id == crate::apps::AppRegistry::PERMANENT {
                // Files stays in the Dock, as Finder does
            } else if self.is_pinned(i) {
                items.push((
                    "Открепить от Dock".to_string(),
                    DockMenuAction::RemoveFromDock,
                ));
            } else {
                items.push(("Закрепить в Dock".to_string(), DockMenuAction::KeepInDock));
            }
        }
        items.push(self.dock_lock_menu_item());
        // Like macOS: Quit is always the last item
        if running {
            items.push(("Завершить".to_string(), DockMenuAction::Quit));
        }
        self.shell
            .open_dock_menu(target, anchor, items, &mut self.fonts);
    }

    fn dock_minimize_menu_item(&self) -> (String, DockMenuAction) {
        (
            if crate::theme::dock_minimize_to_app() {
                "✓ Сворачивать в значок программы"
            } else {
                "Сворачивать в значок программы"
            }
            .into(),
            DockMenuAction::ToggleMinimizeToApp,
        )
    }

    fn dock_lock_menu_item(&self) -> (String, DockMenuAction) {
        (
            if self.dock_locked {
                "✓ Заблокировать Dock"
            } else {
                "Заблокировать Dock"
            }
            .into(),
            DockMenuAction::ToggleDockLock,
        )
    }

    pub fn open_dock_background_menu(&mut self) {
        self.shell.open_context_menu(
            vec![
                self.dock_minimize_menu_item(),
                self.dock_lock_menu_item(),
                ("Настройки Dock…".to_string(), DockMenuAction::DockSettings),
            ],
            self.pointer_location.x as f32,
            self.pointer_location.y as f32,
            &mut self.fonts,
        );
    }

    fn dock_target_key(&self, target: DockTarget) -> Option<AppKey> {
        match target {
            DockTarget::App(i) => Some(AppKey::App(i)),
            DockTarget::Window(id) | DockTarget::Minimized(id) => self
                .windows
                .iter()
                .find(|w| w.id == id)
                .map(|w| self.app_key(w)),
            DockTarget::Trash => None,
        }
    }

    /// Asks every window of an app to close (builtin windows close immediately)
    pub fn quit_app(&mut self, key: AppKey) {
        let ids: Vec<u64> = self
            .windows
            .iter()
            .filter(|w| w.mapped && self.app_key(w) == key)
            .map(|w| w.id)
            .collect();
        for id in ids {
            if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
                match self.windows[pos].backend {
                    WindowBackend::Wayland(ref t) => t.send_close(),
                    WindowBackend::Builtin(_) => {
                        self.windows.remove(pos);
                    }
                }
            }
        }
        self.refresh_focus();
    }

    pub fn toggle_launchpad(&mut self) {
        tracing::debug!(
            "toggle_launchpad: открыт={}",
            self.shell.launchpad.is_some()
        );
        if self.shell.launchpad.take().is_none() {
            self.shell.close_menus();
            self.shell.launchpad = Some(crate::launchpad::Launchpad::new(
                &self.app_registry,
                self.shell.screen_w,
                self.shell.screen_h,
            ));
        }
        self.needs_redraw = true;
    }

    pub fn notification_update(&mut self, update: crate::notifications::Update) {
        match update {
            crate::notifications::Update::Show(n) => {
                self.shell.show_notification(*n, &self.app_registry)
            }
            crate::notifications::Update::Close(id) => {
                self.shell.close_notification(id);
            }
        }
        if std::mem::take(&mut self.shell.notify_apps_changed) {
            self.save_settings();
            self.mark_settings_dirty();
        }
        self.flush_notification_events();
        self.needs_redraw = true;
    }

    /// Hands banner closes/actions to the D-Bus worker; an action gets an activation
    /// token first so the app may raise its window.
    pub fn flush_notification_events(&mut self) {
        for event in std::mem::take(&mut self.shell.notification_events) {
            if let crate::shell::NotificationEvent::Sound(sound) = event {
                if !self.lock.active && !self.shell.dnd_active() && self.shell.notify_sounds {
                    if let Some(sounds) = &self.sounds {
                        sounds.play(sound, 100);
                    }
                }
                continue;
            }
            let Some(server) = &self.notifications else {
                continue;
            };
            match event {
                crate::shell::NotificationEvent::Closed(id, reason) => server.closed(id, reason),
                crate::shell::NotificationEvent::Sound(_) => unreachable!(),
                crate::shell::NotificationEvent::Invoked(id, key) => {
                    let token = self
                        .xdg_activation_state
                        .create_external_token(None)
                        .0
                        .clone();
                    let value = token.as_str().to_string();
                    let _ = self.loop_handle.insert_source(
                        Timer::from_duration(Duration::from_secs(10)),
                        move |_, _, state| {
                            state.xdg_activation_state.remove_token(&token);
                            TimeoutAction::Drop
                        },
                    );
                    server.invoked(id, key, Some(value));
                }
            }
        }
    }

    pub fn execute_shell_action(&mut self, action: ShellClickAction) {
        self.needs_redraw = true;
        self.flush_notification_events();
        // On Larvis's desktop the front window is his desktop itself, not an app of the user:
        // closing or hiding it returns to the user's desktop, nothing else applies to it
        if self.larvis_shown {
            match action {
                ShellClickAction::CloseFocused | ShellClickAction::MinimizeFocused => {
                    return self.leave_larvis_desktop()
                }
                ShellClickAction::QuitFocusedApp
                | ShellClickAction::ZoomFocused
                | ShellClickAction::FullscreenFocused
                | ShellClickAction::TileFocused(_)
                | ShellClickAction::TogglePinFocused
                | ShellClickAction::CycleSpaceMode
                | ShellClickAction::SetSpaceMode(_)
                | ShellClickAction::CycleTapeWidth
                | ShellClickAction::EqualizeSpaceLayout
                | ShellClickAction::ToggleDropShelf
                | ShellClickAction::OpenMenuHud
                | ShellClickAction::TogglePipFocused
                | ShellClickAction::TogglePipGhostFocused
                | ShellClickAction::TopbarPipClick(_) => return,
                _ => {}
            }
        }
        match action {
            ShellClickAction::ToggleLarvisDesktop => self.toggle_larvis_desktop(),
            ShellClickAction::SystemSettings(action) => self.apply_system_setting(action),
            ShellClickAction::None => {}
            ShellClickAction::ToggleDoNotDisturb => {
                self.apply_system_setting(crate::system_settings::Action::DoNotDisturb)
            }
            ShellClickAction::SetBrightness(v) => self.set_brightness(v),
            ShellClickAction::Tray { key, action, x, y } => {
                self.shell.close_menus();
                let token = if matches!(
                    action,
                    crate::tray::Action::Activate | crate::tray::Action::Secondary
                ) {
                    let token = self
                        .xdg_activation_state
                        .create_external_token(None)
                        .0
                        .clone();
                    let value = token.as_str().to_string();
                    let _ = self.loop_handle.insert_source(
                        Timer::from_duration(Duration::from_secs(10)),
                        move |_, _, state| {
                            state.xdg_activation_state.remove_token(&token);
                            TimeoutAction::Drop
                        },
                    );
                    Some(value)
                } else {
                    None
                };
                if let Some(tray) = &mut self.tray {
                    let context = matches!(action, crate::tray::Action::Context);
                    let generation = tray.interact(key.clone(), action, x, y, token);
                    if context {
                        self.shell.prepare_tray_menu(key, generation, x as f32);
                    }
                }
            }
            ShellClickAction::TrayMenu { generation, id } => {
                if let Some(tray) = &self.tray {
                    tray.click(generation, id, self.start_time.elapsed().as_millis() as u32);
                }
            }
            ShellClickAction::TrayOverflow => {
                let items = self
                    .shell
                    .tray_items
                    .iter()
                    .enumerate()
                    .map(|(index, i)| {
                        (
                            (if i.title.is_empty() { &i.key } else { &i.title })
                                .chars()
                                .take(48)
                                .collect(),
                            DockMenuAction::Tray(index),
                        )
                    })
                    .collect();
                self.shell.open_context_menu(
                    items,
                    self.pointer_location.x as f32,
                    TOP_BAR_HEIGHT as f32 + 4.0,
                    &mut self.fonts,
                );
            }
            ShellClickAction::LaunchpadLaunch(app) => {
                self.shell.launchpad = None;
                self.pointer_focus_dirty = true;
                self.launch_app_instance(app);
            }
            ShellClickAction::Control(command) => {
                if let Some(controls) = &self.controls {
                    if let Err(e) = controls.send(command) {
                        self.shell.cc.error = Some(e.into());
                        self.shell.overlay_dirty = true;
                    }
                }
            }
            ShellClickAction::NetworkSettings => {
                self.shell.close_menus();
                self.apply_system_setting(crate::system_settings::Action::Page(
                    crate::system_settings::Page::Network,
                ));
            }
            ShellClickAction::BluetoothSettings => {
                self.shell.close_menus();
                self.apply_system_setting(crate::system_settings::Action::Page(
                    crate::system_settings::Page::Bluetooth,
                ));
            }
            ShellClickAction::SoundSettings => {
                self.shell.close_menus();
                self.apply_system_setting(crate::system_settings::Action::Page(
                    crate::system_settings::Page::Sound,
                ));
            }
            ShellClickAction::AppMenuActivate { generation, id } => {
                self.appmenus
                    .click(generation, id, self.start_time.elapsed().as_millis() as u32);
            }
            ShellClickAction::LaunchApp(app_action, app_name) => match app_action {
                AppAction::Exec(cmd) => {
                    let token = self.mint_activation_token();
                    if let Some(sid) = crate::apps::spawn_wayland_app_with_token(
                        &cmd,
                        &self.wayland_socket_name,
                        Some(&token),
                    ) {
                        self.watch_launch(sid, cmd.clone());
                        self.shell.notify(
                            format!("Запуск: {}", app_name),
                            format!("Команда `{}` запущена на {}", cmd, self.wayland_socket_name),
                        );
                    } else {
                        self.shell.notify(
                            format!("Не удалось запустить {}", app_name),
                            format!("Проверьте наличие пакета `{}` в системе", cmd),
                        );
                    }
                }
                AppAction::BuiltinWindow(kind) => self.open_or_focus_builtin(kind),
                AppAction::HotReloadShell => self.trigger_hot_reload(),
                AppAction::OpenLaunchpad => self.toggle_launchpad(),
                AppAction::OpenScreenRecorder => self.toggle_screen_recorder(),
            },
            ShellClickAction::ToggleScreenRecorder => self.toggle_screen_recorder(),
            ShellClickAction::StopRecording => self.stop_screen_recording(),
            ShellClickAction::DockPress(target) => {
                self.shell.anchor_dock_target(target);
                // Executed on release if the icon was not dragged, or as a direct click.
                // Toggle only the frontmost window; activation from Alt+Tab/menus stays explicit.
                if let Some(key) = self.dock_target_key(target).filter(|key| {
                    !matches!(target, DockTarget::Minimized(_)) && self.focused_app() == Some(*key)
                }) {
                    // Several windows: bring the next one forward; one window: minimize it
                    let visible: Vec<usize> = (0..self.windows.len())
                        .filter(|&i| {
                            self.windows[i].is_visible() && self.app_key(&self.windows[i]) == key
                        })
                        .collect();
                    if visible.len() > 1 {
                        let w = self.windows.remove(visible[0]);
                        self.windows.push(w);
                        self.refresh_focus();
                    } else if let Some(pos) = self.windows.iter().rposition(|w| w.is_visible()) {
                        self.minimize_window(pos);
                    } else {
                        self.refresh_focus();
                    }
                    return;
                }
                let action = match target {
                    DockTarget::App(i) => ShellClickAction::ActivateApp(i),
                    DockTarget::Window(_) => {
                        if let Some(key) = self.dock_target_key(target) {
                            self.activate_app(key);
                        }
                        return;
                    }
                    DockTarget::Minimized(id) => ShellClickAction::RestoreMinimizedWindow(id),
                    DockTarget::Trash => {
                        self.open_trash();
                        return;
                    }
                };
                self.execute_shell_action(action);
            }
            ShellClickAction::DockMenu(DockMenuAction::Desktop(action), _) => {
                self.desktop_menu_action(action)
            }
            ShellClickAction::DockMenu(DockMenuAction::Tile(id, step), _) => {
                self.tile_window_id(id, step)
            }
            ShellClickAction::DockMenu(action, target) => match action {
                DockMenuAction::Tray(index) => {
                    if let Some(item) = self.shell.tray_items.get(index) {
                        self.execute_shell_action(ShellClickAction::Tray {
                            key: item.key.clone(),
                            action: crate::tray::Action::Context,
                            x: self.pointer_location.x as i32,
                            y: TOP_BAR_HEIGHT,
                        });
                    }
                }
                DockMenuAction::Open if target == DockTarget::Trash => self.open_trash(),
                DockMenuAction::EmptyTrash => self.confirm_empty_trash(),
                DockMenuAction::ToggleDockLock => {
                    self.dock_locked = !self.dock_locked;
                    self.save_settings();
                }
                DockMenuAction::ToggleMinimizeToApp => {
                    let on = !crate::theme::dock_minimize_to_app();
                    crate::theme::set_dock_minimize_to_app(on);
                    self.dock_model_dirty = true;
                    self.shell.dock_dirty = true;
                    self.mark_builtin_windows_dirty();
                    self.needs_redraw = true;
                    self.save_settings();
                }
                DockMenuAction::RestoreAllWindows => {
                    if let Some(key) = self.dock_target_key(target) {
                        self.leave_larvis_desktop();
                        let ids: Vec<u64> = self
                            .windows
                            .iter()
                            .filter(|w| w.mapped && w.minimized && self.app_key(w) == key)
                            .map(|w| w.id)
                            .collect();
                        for id in ids {
                            if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
                                let mut win = self.windows.remove(pos);
                                win.minimized = false;
                                win.space = self.spaces.current;
                                win.off_space = false;
                                self.windows.push(win);
                            }
                        }
                        self.shell.dock_dirty = true;
                        self.refresh_focus();
                    }
                }
                DockMenuAction::DockSettings => {
                    self.execute_shell_action(ShellClickAction::OpenSettingsPage(
                        crate::system_settings::Page::Desktop,
                    ));
                }
                DockMenuAction::Open => {
                    if let Some(key) = self.dock_target_key(target) {
                        self.activate_app(key);
                    }
                    if let DockTarget::Minimized(id) = target {
                        self.execute_shell_action(ShellClickAction::RestoreMinimizedWindow(id));
                    }
                }
                DockMenuAction::KeepInDock => {
                    if let DockTarget::App(i) = target {
                        let id = self.app_registry.apps[i].id.clone();
                        self.pin_app(&id, None);
                    }
                }
                DockMenuAction::RemoveFromDock => {
                    if let DockTarget::App(i) = target {
                        let id = self.app_registry.apps[i].id.clone();
                        self.unpin_app(&id);
                    }
                }
                DockMenuAction::Quit => {
                    if let Some(key) = self.dock_target_key(target) {
                        self.quit_app(key);
                    }
                }
                DockMenuAction::Window(id) => {
                    let minimized = self.windows.iter().any(|w| w.id == id && w.minimized);
                    self.execute_shell_action(if minimized {
                        ShellClickAction::RestoreMinimizedWindow(id)
                    } else {
                        ShellClickAction::ActivateWindow(id)
                    });
                }
                DockMenuAction::NewWindow => {
                    if let DockTarget::App(i) = target {
                        self.launch_app_instance(i);
                    }
                }
                DockMenuAction::Desktop(_) | DockMenuAction::Tile(..) => {}
            },
            ShellClickAction::ActivateApp(idx) => self.activate_app(AppKey::App(idx)),
            ShellClickAction::TaskManager => {
                self.shell.close_menus();
                if let Some(i) = self.app_registry.index_of("builtin.monitor") {
                    self.activate_app(AppKey::App(i));
                }
            }
            ShellClickAction::ActivateWindow(win_id) => {
                self.execute_shell_action(ShellClickAction::FocusWindow(win_id));
            }
            ShellClickAction::ToggleAppearance => self.toggle_appearance(),
            ShellClickAction::RestoreMinimizedWindow(win_id) => {
                self.leave_larvis_desktop();
                if let Some(pos) = self.windows.iter().position(|w| w.id == win_id) {
                    let mut win = self.windows.remove(pos);
                    win.minimized = false;
                    // Restored onto the desktop in front, like on macOS
                    win.space = self.spaces.current;
                    win.off_space = false;
                    self.windows.push(win);
                    self.restore_minimized_child_dialogs(win_id);
                    self.shell.dock_dirty = true;
                    self.refresh_focus();
                }
            }
            ShellClickAction::Media(command) => {
                if command == crate::mpris::Command::Raise {
                    self.shell.close_menus();
                }
                if let Some(mpris) = &self.mpris {
                    mpris.send(command);
                }
            }
            ShellClickAction::ToggleLayout => {
                self.select_input_source(
                    (self.active_layout_index + 1) % self.keyboard_config.layouts.len(),
                );
            }
            ShellClickAction::CycleTheme => {
                self.shell.wallpaper_prefs.changed = crate::wallpaper::unix_now();
                self.shell.wallpaper_image = None;
                self.shell.theme = self.shell.theme.next();
                self.shell.invalidate_wallpaper();
                self.mark_builtin_windows_dirty();
                self.save_settings();
            }
            ShellClickAction::CycleHiDpiScale => {
                let steps = [1.0, 1.25, 1.5, 1.75, 2.0];
                let cur = self.scale_factor;
                let next = steps
                    .iter()
                    .copied()
                    .find(|&s| s > cur + 0.05)
                    .unwrap_or(1.0);
                self.explicit_scale = Some(next);
                self.apply_hidpi_scale(next);
                self.save_settings();
                self.shell.notify(
                    format!("Масштаб HiDPI Retina: {}%", (next * 100.0).round() as i32),
                    "Векторный интерфейс и wp_fractional_scale_v1 обновлены на лету",
                );
            }
            ShellClickAction::ToggleDockZoom => {
                self.shell.dock_zoom_enabled = !self.shell.dock_zoom_enabled;
                self.shell.dock_dirty = true;
                self.mark_builtin_windows_dirty();
                self.save_settings();
            }
            ShellClickAction::HotReloadShell => self.trigger_hot_reload(),
            ShellClickAction::MinimizeAllWindows => {
                for w in &mut self.windows {
                    w.minimized = true;
                }
                self.shell.dock_dirty = true;
                self.refresh_focus();
            }
            ShellClickAction::SleepSystem => self.sleep_system(),
            ShellClickAction::ConfirmRestart => self.confirm_restart(),
            ShellClickAction::ConfirmPowerOff => self.confirm_power_off(),
            ShellClickAction::LockScreen => self.lock_session(),
            ShellClickAction::QuitCompositor => {
                self.freeze_window_memory();
                self.loop_signal.stop();
            }
            ShellClickAction::HideApp => {
                if let Some(key) = self.focused_app() {
                    self.set_app_minimized(|k| k == key);
                }
            }
            ShellClickAction::HideOthers => {
                if let Some(key) = self.focused_app() {
                    self.set_app_minimized(|k| k != key);
                }
            }
            ShellClickAction::ShowAllWindows => {
                for w in &mut self.windows {
                    w.minimized = false;
                }
                self.refresh_focus();
            }
            ShellClickAction::QuitFocusedApp => {
                if let Some(key) = self.focused_app() {
                    self.quit_app(key);
                }
            }
            ShellClickAction::MinimizeFocused => {
                if let Some(pos) = self.windows.iter().rposition(|w| w.is_visible()) {
                    self.minimize_window(pos);
                }
            }
            ShellClickAction::TileFocused(step) => self.tile_focused(step),
            ShellClickAction::PasteClip(clip) => {
                self.clip_history.push(clip.clone());
                self.paste_clip(clip);
            }
            ShellClickAction::PasteEmoji(ch) => {
                let recent = &mut self.clip_history.recent_emoji;
                recent.retain(|c| *c != ch);
                recent.insert(0, ch);
                recent.truncate(crate::clipboard::EMOJI_COLUMNS);
                self.paste_clip(crate::clipboard::Clip {
                    mime: "text/plain;charset=utf-8".into(),
                    data: ch.to_string(),
                });
            }
            ShellClickAction::ToggleCaffeine => self.toggle_caffeine(),
            ShellClickAction::ToggleScratch => self.toggle_scratch(),
            ShellClickAction::CycleSpaceMode => self.cycle_current_space_mode(),
            ShellClickAction::SetSpaceMode(mode) => {
                self.set_space_mode(self.spaces.current, mode, true)
            }
            ShellClickAction::CycleTapeWidth => self.space_layout_cycle_tape_width(),
            ShellClickAction::EqualizeSpaceLayout => self.space_layout_equalize(),
            ShellClickAction::ToggleDropShelf => self.toggle_drop_shelf(),
            ShellClickAction::OpenMenuHud => self.open_picker(crate::shell::SpotlightMode::MenuHud),
            ShellClickAction::TogglePipFocused => self.toggle_focused_pip(),
            ShellClickAction::TogglePipGhostFocused => self.toggle_focused_pip_ghost(),
            ShellClickAction::TopbarPipClick(left) => self.click_topbar_pip(left),
            ShellClickAction::ZoomFocused => {
                if let Some(i) = self.windows.iter().rposition(|w| w.is_visible()) {
                    if self.windows[i].pip {
                        let id = self.windows[i].id;
                        let _ = self.set_window_pip_state(id, false, false, true);
                    } else if self.windows[i].space == crate::scratch::SCRATCH_SPACE {
                        self.scratch_toggle_zoom();
                    } else if self.windows[i].managed_layout && self.current_space_managed() {
                        self.space_layout_toggle_zoom();
                    } else {
                        let r = self.window_monitor(i);
                        let w = &mut self.windows[i];
                        w.resize_anchor = None;
                        w.maximize_on(!w.maximized, r);
                    }
                }
            }
            ShellClickAction::OpenSettingsPage(page) => {
                self.open_or_focus_builtin(BuiltinWindowKind::SystemSettings);
                self.apply_system_setting(crate::system_settings::Action::Page(page));
            }
            ShellClickAction::OpenPath(path) => {
                let quoted = path.to_string_lossy().replace('\'', "'\\''");
                crate::apps::spawn_wayland_command(
                    &format!("xdg-open '{quoted}'"),
                    &self.wayland_socket_name,
                );
            }
            ShellClickAction::FullscreenFocused => {
                if let Some(i) = self.windows.iter().rposition(|w| w.is_visible()) {
                    let r = self.window_monitor(i);
                    self.windows[i].resize_anchor = None;
                    let on = !self.windows[i].fullscreen;
                    self.set_window_fullscreen(i, on, r);
                }
            }
            ShellClickAction::CloseFocused => {
                if let Some(idx) = self.windows.iter().rposition(|w| w.is_visible()) {
                    match self.windows[idx].backend {
                        WindowBackend::Wayland(ref t) => t.send_close(),
                        WindowBackend::Builtin(_) => {
                            self.windows.remove(idx);
                            self.refresh_focus();
                        }
                    }
                }
            }
            ShellClickAction::FocusWindow(id) => {
                self.reveal_window_space(id);
                if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
                    let mut w = self.windows.remove(pos);
                    w.minimized = false;
                    self.windows.push(w);
                    self.restore_minimized_child_dialogs(id);
                    self.refresh_focus();
                }
            }
            ShellClickAction::ToggleShowAbout => {
                self.show_about = !self.show_about;
                self.mark_builtin_windows_dirty();
                self.needs_redraw = true;
                self.save_settings();
            }
            ShellClickAction::TogglePinFocused => {
                if let Some(AppKey::App(i)) = self.focused_app() {
                    let id = self.app_registry.apps[i].id.clone();
                    if self.is_pinned(i) {
                        self.unpin_app(&id);
                    } else {
                        self.pin_app(&id, None);
                    }
                }
            }
            ShellClickAction::ShowShortcuts => {
                self.open_or_focus_builtin(BuiltinWindowKind::ShortcutsGuide);
            }
            ShellClickAction::ToggleShortcutsGuide => {
                let top_is_guide = self
                    .windows
                    .iter()
                    .rev()
                    .find(|w| w.is_visible() && !w.pip_ghost)
                    .is_some_and(|w| {
                        matches!(
                            w.backend,
                            WindowBackend::Builtin(BuiltinWindowKind::ShortcutsGuide)
                        )
                    });
                if top_is_guide {
                    self.close_top_window();
                } else {
                    self.open_or_focus_builtin(BuiltinWindowKind::ShortcutsGuide);
                }
            }
            ShellClickAction::FirstRun(action) => {
                use crate::first_run::Action as FA;
                match action {
                    FA::Next => {
                        self.first_run.step =
                            (self.first_run.step + 1).min(crate::first_run::STEP_COUNT - 1);
                        self.mark_builtin_windows_dirty();
                        self.needs_redraw = true;
                    }
                    FA::Back => {
                        self.first_run.step = self.first_run.step.saturating_sub(1);
                        self.mark_builtin_windows_dirty();
                        self.needs_redraw = true;
                    }
                    FA::Step(s) => {
                        self.first_run.step = s.min(crate::first_run::STEP_COUNT - 1);
                        self.mark_builtin_windows_dirty();
                        self.needs_redraw = true;
                    }
                    FA::Finish => {
                        self.first_run_completed = true;
                        self.first_run.step = 0;
                        self.save_settings();
                        if let Some(pos) = self
                            .windows
                            .iter()
                            .position(|w| w.app_id == "builtin.welcome")
                        {
                            self.windows.remove(pos);
                            self.dock_model_dirty = true;
                            self.refresh_focus();
                        }
                        self.needs_redraw = true;
                    }
                    FA::Language(lang) => {
                        self.apply_system_setting(crate::system_settings::Action::Language(lang));
                    }
                    FA::Region(reg) => {
                        if crate::theme::region() != reg {
                            crate::theme::set_region(reg);
                            self.shell.last_clock_str = crate::shell::MacShell::format_ru_clock();
                            self.shell.topbar_dirty = true;
                            self.mark_builtin_windows_dirty();
                            self.lock.repaint();
                            self.save_settings();
                            self.needs_redraw = true;
                        }
                    }
                    FA::Toggle24h => {
                        self.apply_system_setting(crate::system_settings::Action::Use24HourTime);
                        self.mark_builtin_windows_dirty();
                    }
                    FA::Appearance(app) => {
                        self.apply_system_setting(crate::system_settings::Action::Appearance(app));
                    }
                    FA::Accent(ac) => {
                        self.apply_system_setting(crate::system_settings::Action::AccentColor(ac));
                    }
                    FA::TextSize(ts) => {
                        self.apply_system_setting(crate::system_settings::Action::TextSize(ts));
                    }
                    FA::Shortcut(sc) => {
                        self.apply_system_setting(crate::system_settings::Action::Shortcut(sc));
                    }
                    FA::ToggleLayout(id) => {
                        if let Some(pos) =
                            self.keyboard_config.layouts.iter().position(|s| *s == id)
                        {
                            if self.keyboard_config.layouts.len() > 1 {
                                self.apply_system_setting(
                                    crate::system_settings::Action::RemoveSource(pos),
                                );
                            }
                        } else {
                            self.apply_system_setting(crate::system_settings::Action::AddSource(
                                id.to_string(),
                            ));
                        }
                    }
                    FA::OpenShortcuts => {
                        self.open_or_focus_builtin(BuiltinWindowKind::ShortcutsGuide);
                    }
                }
            }
        }
    }

    pub fn trigger_hot_reload(&mut self) {
        self.app_registry = AppRegistry::new();
        self.shell.reload_count += 1;
        self.shell.invalidate_all();
        self.drop_shelf.mark_dirty();
        self.dock_model_dirty = true;
        for w in &mut self.windows {
            w.dirty = true;
        }
        self.shell.notify(
            "Оболочка перезагружена",
            "Список приложений, иконки и оформление обновлены без закрытия окон",
        );
    }

    /// Safety net in case a client vanished without destroying its toplevel cleanly
    /// Clock, RSS, toasts, schedules. Every second only while something on screen counts
    /// seconds or expires; otherwise when the clock's minute changes. Returns the next delay.
    fn housekeeping_tick(&mut self) -> Duration {
        let dnd = self.shell.dnd_active();
        let night = self.night.active();
        self.night_tick();
        if self.night.active() != night {
            self.mark_settings_dirty();
        }
        let ticked = self.shell.tick();
        if self.screencast_tick() {
            self.needs_redraw = true;
        }
        // A scheduled «Не беспокоить» started or ended: the Settings switch follows
        if self.shell.dnd_active() != dnd {
            self.mark_settings_dirty();
        }
        if self.lock.clock_stale() {
            self.needs_redraw = true;
        }
        self.flush_notification_events();
        if ticked {
            self.needs_redraw = true;
            if self.system_settings.page == crate::system_settings::Page::DateTime {
                self.mark_settings_dirty();
            }
        }
        self.prune_dead_windows();
        crate::apps::trim_session_logs();
        self.next_housekeeping()
    }

    fn needs_second_tick(&self) -> bool {
        self.shell.needs_second_tick()
            || self.lock.active
            || self.screencast.recording.is_some()
            || self.screencast.panel.is_some()
            // Settings (date and time, memory in «Об этом компьютере») and other own windows
            || self.windows.iter().any(|w| w.is_builtin() && w.is_visible())
    }

    fn next_housekeeping(&mut self) -> Duration {
        if self.needs_second_tick() {
            self.housekeeping_wall_due = None;
            return Duration::from_secs(1);
        }
        use chrono::Timelike;
        let now = chrono::Local::now();
        let into_minute = Duration::from_secs(now.second() as u64)
            + Duration::from_nanos((now.nanosecond() % 1_000_000_000) as u64);
        // Just past the boundary, so the minute has surely turned
        let delay = Duration::from_secs(60).saturating_sub(into_minute) + Duration::from_millis(20);
        self.housekeeping_wall_due = Some(SystemTime::now() + delay);
        delay
    }

    /// From the idle callback: a slow wait must end now when something started counting
    /// seconds (a toast, an open menu) or its wall-clock time passed while the monotonic
    /// timer stood still (suspend). One comparison per dispatch, no syscall beyond vDSO.
    fn refresh_housekeeping(&mut self) {
        let Some(due) = self.housekeeping_wall_due else {
            return;
        };
        if self.needs_second_tick() || SystemTime::now() >= due {
            arm_housekeeping(self, Duration::ZERO);
        }
    }

    fn prune_dead_windows(&mut self) {
        let before = self.windows.len();
        self.windows.retain(|w| match w.backend {
            WindowBackend::Wayland(ref toplevel) => toplevel.alive(),
            WindowBackend::Builtin(_) => true,
        });
        if self.windows.len() != before {
            self.shell.topbar_dirty = true;
            self.shell.dock_dirty = true;
            self.refresh_focus();
        }
        self.popups.cleanup();
    }

    fn on_resized(&mut self, size: Size<i32, Physical>, host_scale: f64) {
        if let Some(connectors) = &mut self.virtual_displays {
            if let Some(mode) = connectors.first_mut().and_then(|c| c.mode.as_mut()) {
                mode.width = size.w.max(640);
                mode.height = size.h.max(480);
            }
            self.sync_virtual_displays();
            return;
        }
        self.phys_w = size.w.max(640);
        self.phys_h = size.h.max(480);
        if let Some(m) = self.monitors.iter_mut().find(|m| m.info.primary) {
            m.info.mode.width = self.phys_w;
            m.info.mode.height = self.phys_h;
        }
        self.damage_tracker = OutputDamageTracker::new(size, 1.0, Transform::Flipped180);

        let scale = self
            .explicit_scale
            .unwrap_or_else(|| auto_scale_for_resolution(self.phys_w, host_scale));
        let recenter = !self.user_interacted;
        let saved_overlay = recenter.then_some((
            self.shell.open_menu,
            self.shell.control_center_open,
            self.shell.center_open,
            self.shell.cc.page,
        ));
        self.apply_hidpi_scale(scale);
        if let Some((open_menu, cc_open, center_open, cc_page)) = saved_overlay {
            self.shell.open_menu = open_menu;
            self.shell.control_center_open = cc_open;
            self.shell.center_open = center_open;
            self.shell.cc.page = cc_page;
            self.shell.topbar_dirty = true;
            self.shell.overlay_dirty = true;
        }

        let (sw, sh) = (self.shell.screen_w, self.shell.screen_h);
        for (idx, win) in self.windows.iter_mut().enumerate() {
            if win.maximized || win.fullscreen {
                continue;
            }
            if recenter {
                let offset = ((idx as i32) % 5) * 28;
                win.x = ((sw - win.width) / 2 + offset).max(0);
                win.y = ((sh - win.total_height()) / 2 - 20 + offset).max(TOP_BAR_HEIGHT + 8);
            } else {
                win.x = win.x.clamp(-(win.width - 80), sw - 80);
                win.y = win.y.clamp(TOP_BAR_HEIGHT, (sh - 40).max(TOP_BAR_HEIGHT));
            }
        }
    }

    fn set_larvis_manual_input(&mut self, enabled: bool) {
        self.release_all_input();
        self.pointer_capture_suspended = false;
        self.larvis_manual_input = enabled;
        self.api_invalidate_view();
        if enabled {
            self.apply_cursor(self.cursor.status.clone());
        } else if let crate::backend::Backend::Winit(backend) = &self.backend {
            backend.window().set_cursor_visible(false);
        }
        self.needs_redraw = true;
    }

    fn larvis_host_input<B: smithay::backend::input::InputBackend>(
        &mut self,
        input: smithay::backend::input::InputEvent<B>,
    ) {
        use smithay::backend::input::{InputEvent, KeyState, KeyboardKeyEvent};
        if let InputEvent::Keyboard { event } = &input {
            // Winit reports physical evdev keys with the XKB offset.
            let key = event.key_code().raw().saturating_sub(8);
            let pressed = event.state() == KeyState::Pressed;
            let changed = if pressed {
                self.larvis_held_keys.insert(key)
            } else {
                self.larvis_held_keys.remove(&key)
            };
            if self.larvis_wait_for_release {
                self.larvis_wait_for_release = !self.larvis_held_keys.is_empty();
                return;
            }
            let super_held = [125, 126]
                .iter()
                .any(|key| self.larvis_held_keys.contains(key));
            let shift_held = [42, 54]
                .iter()
                .any(|key| self.larvis_held_keys.contains(key));
            let extra_held = [29, 97, 56, 100]
                .iter()
                .any(|key| self.larvis_held_keys.contains(key));
            if pressed && changed && key == 22 && super_held && shift_held && !extra_held {
                self.set_larvis_manual_input(!self.larvis_manual_input);
                self.larvis_wait_for_release = true;
                return;
            }
        }
        if self.larvis_manual_input && !self.larvis_wait_for_release {
            self.handle_input(input);
        }
    }

    pub fn handle_winit_event(&mut self, event: WinitEvent) {
        match event {
            WinitEvent::Resized { size, scale_factor } => {
                self.on_resized(size, scale_factor);
                self.lock_resized();
            }
            WinitEvent::Input(event) if self.larvis_desktop => self.larvis_host_input(event),
            WinitEvent::Input(event) if !self.debug_input_only => self.handle_input(event),
            WinitEvent::Input(_) => {}
            // Rendering is driven by our own damage; the host's redraw event only tells us
            // that the previous frame was presented and the next one may go out
            WinitEvent::Redraw => self.on_host_frame(),
            WinitEvent::CloseRequested => self.loop_signal.stop(),
            WinitEvent::Focus(false) if self.larvis_desktop => {
                if self.larvis_manual_input {
                    self.set_larvis_manual_input(false);
                }
                self.larvis_held_keys.clear();
                self.larvis_wait_for_release = false;
            }
            WinitEvent::Focus(false) if !self.debug_input_only => self.release_all_input(),
            WinitEvent::Focus(true) if !self.debug_input_only => {
                self.pointer_capture_suspended = false;
                self.pointer_focus_dirty = true;
            }
            WinitEvent::Focus(_) => {}
        }
    }
}

fn parse_explicit_scale() -> Option<f64> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--scale") {
        if let Some(val) = args.get(pos + 1).and_then(|s| s.parse::<f64>().ok()) {
            return Some(val.clamp(1.0, 2.5));
        }
    }
    std::env::var("FEATHER_SCALE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| v.clamp(1.0, 2.5))
}

fn auto_scale_for_resolution(phys_w: i32, host_scale: f64) -> f64 {
    if phys_w >= 3000 || host_scale >= 1.8 {
        2.0
    } else if phys_w >= 2400 || host_scale >= 1.35 {
        1.5
    } else {
        1.0
    }
}

/// Name of the GL driver actually in use (to detect a software fallback like llvmpipe)
fn gl_renderer_name(renderer: &mut GlesRenderer) -> String {
    renderer
        .with_context(|gl| unsafe {
            let ptr = gl.GetString(smithay::backend::renderer::gles::ffi::RENDERER);
            if ptr.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(ptr as *const std::ffi::c_char)
                    .to_string_lossy()
                    .into_owned()
            }
        })
        .unwrap_or_default()
}

/// Advertises linux-dmabuf v4 with the GPU's render node as main device. Mesa EGL clients
/// (GTK4, Firefox, Qt) need this to find the GPU; without it they silently fall back to
/// software rendering, which makes every client — browsers especially — sluggish.
fn setup_dmabuf(
    mut dmabuf_state: DmabufState,
    renderer: &mut GlesRenderer,
    node_hint: Option<DrmNode>,
    dh: &DisplayHandle,
) -> (DmabufState, Option<DmabufGlobal>) {
    let gl_name = gl_renderer_name(renderer);
    let software = ["llvmpipe", "softpipe", "swrast"]
        .iter()
        .any(|sw| gl_name.to_lowercase().contains(sw));
    if software {
        // Importing client GPU buffers into a software renderer is unreliable (and crashed
        // in tests); clients will use shared memory instead.
        tracing::warn!("Программный рендер ({gl_name}): dmabuf отключён");
        return (dmabuf_state, None);
    }
    tracing::info!("GPU: {gl_name}");

    // Только форматы, которые GLES умеет читать как обычную текстуру.
    // Внешние (external-only) сэмплеры отдают альфу 0, и окно становится чёрным.
    // DRM_FORMAT_MOD_INVALID рядом с настоящими модификаторами заставляет Firefox
    // и Zen выделить тайловый буфер и сэмплировать его как линейный — тоже чёрный квадрат.
    let render = renderer.egl_context().dmabuf_render_formats();
    let explicit: Vec<_> = render
        .iter()
        .filter(|fmt| fmt.modifier != Modifier::Invalid)
        .cloned()
        .collect();
    let formats: Vec<_> = if !explicit.is_empty() {
        explicit
    } else if render.iter().next().is_some() {
        render.iter().cloned().collect()
    } else {
        renderer.dmabuf_formats().iter().cloned().collect()
    };
    let render_node = node_hint
        .or_else(|| {
            EGLDevice::device_for_display(renderer.egl_context().display())
                .ok()
                .and_then(|dev| dev.try_get_render_node().ok().flatten())
        })
        .or_else(|| {
            // Fallback for EGL stacks without EGL_EXT_device_query: first render node
            let mut nodes: Vec<_> = std::fs::read_dir("/dev/dri")
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("renderD"))
                })
                .collect();
            nodes.sort();
            nodes.into_iter().find_map(|p| DrmNode::from_path(p).ok())
        });

    let feedback = render_node.and_then(|node| {
        DmabufFeedbackBuilder::new(node.dev_id(), formats.clone())
            .build()
            .ok()
    });
    let global = match feedback {
        Some(ref fb) => {
            dmabuf_state.create_global_with_default_feedback::<FeatherCompositor>(dh, fb)
        }
        None => {
            tracing::warn!("dmabuf feedback недоступен, используется dmabuf v3");
            dmabuf_state.create_global::<FeatherCompositor>(dh, formats)
        }
    };
    (dmabuf_state, Some(global))
}

fn arm_housekeeping(state: &mut FeatherCompositor, after: Duration) {
    if let Some(token) = state.housekeeping_timer.take() {
        state.loop_handle.remove(token);
    }
    state.housekeeping_wall_due = None;
    match state
        .loop_handle
        .insert_source(Timer::from_duration(after), |_, _, state| {
            TimeoutAction::ToDuration(state.housekeeping_tick())
        }) {
        Ok(token) => state.housekeeping_timer = Some(token),
        Err(e) => tracing::error!("Таймер обслуживания не запущен: {e}"),
    }
}

/// glibc keeps what it frees unless told otherwise: an arena per thread (and we have dozens of
/// mostly sleeping threads), and big buffers served from the heap once one has been freed.
/// With these limits a panel's big buffers go back to the system when it closes: a stress run of
/// all panels settles at 30 MiB instead of 50. Thresholds of 4 and 8 MiB leave frame times as they
/// were; at 256 KiB page faults on small buffers cost more than the budget. Must run before any
/// thread starts.
fn tune_malloc() {
    #[cfg(target_env = "gnu")]
    {
        const M_TRIM_THRESHOLD: libc::c_int = -1;
        const M_MMAP_THRESHOLD: libc::c_int = -3;
        const M_ARENA_MAX: libc::c_int = -8;
        // SAFETY: called first thing in main, with documented parameters only
        unsafe {
            libc::mallopt(M_ARENA_MAX, 2);
            libc::mallopt(M_MMAP_THRESHOLD, 4 * 1024 * 1024);
            libc::mallopt(M_TRIM_THRESHOLD, 8 * 1024 * 1024);
        }
    }
}

/// The loop is single-threaded: a step longer than a frame is a visible stutter (and libinput's
/// "event processing lagging behind" in the log). Such a step is named in the log, at most once
/// in five seconds, so that a stutter seen in a real session can be traced to its cause.
/// Costs one comparison per step otherwise.
#[derive(Default)]
pub struct SlowSteps {
    reported: Option<Instant>,
    skipped: u32,
}

impl SlowSteps {
    const LIMIT: Duration = Duration::from_millis(16);
    const QUIET: Duration = Duration::from_secs(5);

    pub fn note(&mut self, took: Duration, what: std::fmt::Arguments<'_>) {
        if took < Self::LIMIT {
            return;
        }
        let now = Instant::now();
        if self
            .reported
            .is_some_and(|at| now.duration_since(at) < Self::QUIET)
        {
            self.skipped += 1;
            return;
        }
        tracing::warn!(
            "Долгий шаг цикла: {what} — {:.1} мс (ещё таких с прошлого сообщения: {})",
            took.as_secs_f64() * 1e3,
            self.skipped
        );
        self.reported = Some(now);
        self.skipped = 0;
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tune_malloc();
    let args_os: Vec<_> = std::env::args_os().collect();
    if args_os.get(1).is_some_and(|a| a == "--file-portal") {
        return file_portal::run();
    }
    if args_os.get(1).is_some_and(|a| a == "--open-terminal") {
        return system_preferences::launch_terminal(std::path::Path::new(
            args_os.get(2).ok_or("missing directory")?,
        ));
    }
    let args: Vec<_> = args_os
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if args.get(1).is_some_and(|a| a == "--decode-wallpaper") {
        return wallpaper::helper(&args);
    }
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    run_compositor()
}

pub fn run_compositor() -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop: EventLoop<'static, FeatherCompositor> = EventLoop::try_new()?;
    let display: Display<FeatherCompositor> = Display::new()?;
    let dh = display.handle();

    let _idle_inhibit =
        smithay::wayland::idle_inhibit::IdleInhibitManagerState::new::<FeatherCompositor>(&dh);
    let compositor_state = CompositorState::new::<FeatherCompositor>(&dh);
    let xdg_shell_state = XdgShellState::new::<FeatherCompositor>(&dh);
    let xdg_decoration_state = XdgDecorationState::new::<FeatherCompositor>(&dh);
    // Default "server": GTK windows without their own header bar then leave the frame to us
    let kde_decoration_state = smithay::wayland::shell::kde::decoration::KdeDecorationState::new::<FeatherCompositor>(
        &dh,
        smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode::Server,
    );
    let xdg_activation_state = XdgActivationState::new::<FeatherCompositor>(&dh);
    let xdg_foreign_state =
        smithay::wayland::xdg_foreign::XdgForeignState::new::<FeatherCompositor>(&dh);
    let xdg_dialog_state =
        smithay::wayland::shell::xdg::dialog::XdgDialogState::new::<FeatherCompositor>(&dh);
    // RGBA byte order (tiny-skia, Feather's own clients) uploads without a channel swap
    let shm_state = ShmState::new::<FeatherCompositor>(
        &dh,
        vec![
            smithay::reexports::wayland_server::protocol::wl_shm::Format::Abgr8888,
            smithay::reexports::wayland_server::protocol::wl_shm::Format::Xbgr8888,
        ],
    );
    let mut seat_state = SeatState::new();
    let mut seat = seat_state.new_wl_seat(&dh, "feather-seat");
    let data_device_state = DataDeviceState::new::<FeatherCompositor>(&dh);
    let primary_selection_state = PrimarySelectionState::new::<FeatherCompositor>(&dh);
    let session_locked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let locked_ext = session_locked.clone();
    let locked_wlr = session_locked.clone();
    let ext_data_control_state =
        smithay::wayland::selection::ext_data_control::DataControlState::new::<FeatherCompositor, _>(
            &dh,
            Some(&primary_selection_state),
            move |_| !locked_ext.load(std::sync::atomic::Ordering::Acquire),
        );
    let wlr_data_control_state =
        smithay::wayland::selection::wlr_data_control::DataControlState::new::<FeatherCompositor, _>(
            &dh,
            Some(&primary_selection_state),
            move |_| !locked_wlr.load(std::sync::atomic::Ordering::Acquire),
        );
    let layer_shell_state =
        smithay::wayland::shell::wlr_layer::WlrLayerShellState::new::<FeatherCompositor>(&dh);
    let foreign_list_state = smithay::wayland::foreign_toplevel_list::ForeignToplevelListState::new::<
        FeatherCompositor,
    >(&dh);
    dh.create_global::<FeatherCompositor, smithay::reexports::wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1, _>(3, ());
    // Input methods (fcitx5, ibus): text-input for programs, input-method and a virtual keyboard
    // for the engine. Idle globals until such a client binds.
    smithay::wayland::text_input::TextInputManagerState::new::<FeatherCompositor>(&dh);
    smithay::wayland::input_method::InputMethodManagerState::new::<FeatherCompositor, _>(
        &dh,
        |_| true,
    );
    smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState::new::<FeatherCompositor, _>(
        &dh,
        |_| true,
    );
    let output_manager_state = OutputManagerState::new_with_xdg_output::<FeatherCompositor>(&dh);
    let viewporter_state = ViewporterState::new::<FeatherCompositor>(&dh);
    let presentation_state = smithay::wayland::presentation::PresentationState::new::<
        FeatherCompositor,
    >(&dh, libc::CLOCK_MONOTONIC as u32);
    let fractional_scale_state = FractionalScaleManagerState::new::<FeatherCompositor>(&dh);
    let cursor_shape_state = CursorShapeManagerState::new::<FeatherCompositor>(&dh);
    let relative_pointer_state =
        smithay::wayland::relative_pointer::RelativePointerManagerState::new::<FeatherCompositor>(
            &dh,
        );
    let pointer_constraints_state =
        smithay::wayland::pointer_constraints::PointerConstraintsState::new::<FeatherCompositor>(
            &dh,
        );

    let args: Vec<String> = std::env::args().collect();
    let larvis_desktop = args.iter().any(|a| a == "--larvis-desktop");
    let is_windowed = larvis_desktop || args.iter().any(|a| a == "--windowed");
    let virtual_displays = args.iter().any(|a| a == "--windowed")
        && args.iter().any(|a| a == "--virtual-displays")
        && !larvis_desktop;
    let is_standalone = args.iter().any(|a| a == "--standalone");

    // Directly on the GPU when started from a TTY / display manager without a host compositor
    let nested =
        std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    let use_drm =
        !larvis_desktop && (args.iter().any(|a| a == "--drm") || (!nested && !is_windowed));
    if larvis_desktop {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return Err("Larvis desktop requires a Wayland host".into());
        }
        let profile =
            std::env::var_os("FEATHER_LARVIS_PROFILE").ok_or("missing Larvis profile path")?;
        crate::apps::prepare_larvis_profiles(std::path::Path::new(&profile))?;
    }

    let saved = crate::settings::Settings::load();
    // Before the shell exists: its Dock buffer is sized from these
    crate::theme::set_dock_icon(saved.dock_size);
    crate::theme::set_dock_autohide(saved.dock_autohide);
    crate::theme::set_dock_minimize_to_app(saved.dock_minimize_to_app);
    crate::game_mode::set_game_mode_enabled(saved.game_mode);
    crate::theme::set_dock_edge(saved.dock_edge);
    let mut winit_loop = None;
    let mut drm_info = None;
    let mut backend = if use_drm {
        let d = crate::drm_backend::init(
            &event_loop.handle(),
            saved.display.as_ref(),
            &saved.output_preferences,
        )?;
        drm_info = Some((
            d.size,
            d.refresh,
            d.physical_mm,
            d.connector_name.clone(),
            d.render_node,
        ));
        crate::backend::Backend::Drm(Box::new(d))
    } else {
        let window_attrs = if larvis_desktop {
            use smithay::reexports::winit::platform::wayland::WindowAttributesExtWayland;
            smithay::reexports::winit::window::Window::default_attributes()
                .with_name(LARVIS_DESKTOP_ID, LARVIS_DESKTOP_ID)
                .with_inner_size(smithay::reexports::winit::dpi::LogicalSize::new(
                    1440.0, 900.0,
                ))
                .with_title("Рабочий стол Ларвиса")
                .with_decorations(false)
        } else if is_windowed {
            smithay::reexports::winit::window::Window::default_attributes()
                .with_inner_size(smithay::reexports::winit::dpi::LogicalSize::new(
                    1440.0, 900.0,
                ))
                .with_title("Пёрышко DE (Windowed)")
                .with_visible(true)
        } else {
            smithay::reexports::winit::window::Window::default_attributes()
                .with_title("Пёрышко DE")
                .with_decorations(false)
                .with_fullscreen(Some(
                    smithay::reexports::winit::window::Fullscreen::Borderless(None),
                ))
                .with_visible(true)
        };
        let (b, l) = winit::init_from_attributes::<GlesRenderer>(window_attrs)?;
        if larvis_desktop {
            b.window().set_cursor_visible(false);
        } else if std::env::var_os("FEATHER_DEBUG_INPUT_ONLY").is_some() {
            // Internal test input does not need host hit testing. An empty input
            // region also keeps host pointer motion out of idle CPU measurements.
            b.window().set_cursor_hittest(false)?;
        }
        winit_loop = Some(l);
        crate::backend::Backend::Winit(b)
    };

    let rounded_program = crate::rounded::compile(backend.renderer());
    let glass_enabled = !larvis_desktop
        && std::env::var("FEATHER_GLASS")
            .map(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "0" | "off" | "false"
                )
            })
            .unwrap_or(true);
    let glass = glass_enabled
        .then(|| crate::glass::GlassState::compile(backend.renderer()))
        .flatten();
    crate::glass::set_live_glass_enabled(glass.is_some());
    let dmabuf_state = DmabufState::new();
    let node_hint = drm_info.as_ref().and_then(|i| i.4);
    let (dmabuf_state, dmabuf_global) =
        setup_dmabuf(dmabuf_state, backend.renderer(), node_hint, &dh);
    let drm_syncobj_state = match &backend {
        crate::backend::Backend::Drm(d)
            if smithay::wayland::drm_syncobj::supports_syncobj_eventfd(&d.fd) =>
        {
            Some(smithay::wayland::drm_syncobj::DrmSyncobjState::new::<
                FeatherCompositor,
            >(&dh, d.fd.clone()))
        }
        _ => None,
    };

    let (initial_size, host_scale, refresh_mhz) = match &backend {
        crate::backend::Backend::Winit(b) => (b.window_size(), b.scale_factor(), 60_000),
        crate::backend::Backend::Drm(d) => (Size::from(d.size), 1.0, d.refresh.max(1000)),
    };
    let phys_w = initial_size.w.max(640);
    let phys_h = initial_size.h.max(480);

    set_appearance(saved.appearance);
    crate::theme::set_accent_color(saved.accent_color);
    crate::theme::set_highlight_choice(saved.highlight_color);
    crate::theme::set_text_size(saved.text_size);
    crate::theme::set_high_contrast(saved.high_contrast);
    crate::theme::set_reduce_transparency(saved.reduce_transparency);
    crate::theme::set_lang(saved.language);
    crate::theme::set_region(saved.region);
    crate::theme::set_use_24h_time(saved.use_24h_time);
    crate::theme::set_first_weekday_monday(saved.first_weekday_monday);
    crate::theme::set_metric_units(saved.metric_units);
    crate::screenshot::set_format(saved.screenshot_format);
    crate::screenshot::set_custom_dir(saved.screenshot_dir.clone());
    let explicit_scale = parse_explicit_scale().or(saved.scale);
    let init_scale =
        explicit_scale.unwrap_or_else(|| auto_scale_for_resolution(phys_w, host_scale));
    set_ui_scale(init_scale as f32);
    let (min_w, min_h) = if use_drm || virtual_displays {
        (1.0, 1.0)
    } else {
        (640.0, 480.0)
    };
    let logical_w = ((phys_w as f64) / init_scale).round().max(min_w) as i32;
    let logical_h = ((phys_h as f64) / init_scale).round().max(min_h) as i32;

    let (output_name, physical_mm) = match &drm_info {
        Some((_, _, mm, name, _)) if mm.0 > 0 => (name.clone(), *mm),
        Some((_, _, _, name, _)) => (name.clone(), (600, 340)),
        None => ("Feather-Display-1".to_string(), (600, 340)),
    };
    let output = Output::new(
        output_name,
        PhysicalProperties {
            size: physical_mm.into(),
            subpixel: Subpixel::HorizontalRgb,
            make: "Feather DE".into(),
            model: "Display".into(),
        },
    );
    let _output_global = output.create_global::<FeatherCompositor>(&dh);
    let mode = OutputMode {
        size: (phys_w, phys_h).into(),
        refresh: refresh_mhz,
    };
    output.change_current_state(
        Some(mode),
        Some(Transform::Normal),
        Some(OutputScale::Fractional(init_scale)),
        Some((0, 0).into()),
    );
    output.set_preferred(mode);

    let socket = ListeningSocketSource::new_auto()?;
    let socket_name = socket.socket_name().to_string_lossy().into_owned();

    println!(
        "🪶 Пёрышко DE (Feather Wayland Compositor) запущен на WAYLAND_DISPLAY={} (HiDPI Scale: {:.2}x, Physical: {}x{})",
        socket_name, init_scale, phys_w, phys_h
    );

    let (keyboard_layouts, keyboard_variants) = saved.keyboard.layout_variant();
    let xkb_config = XkbConfig {
        rules: "",
        model: "pc105",
        layout: &keyboard_layouts,
        variant: &keyboard_variants,
        options: Some(saved.keyboard.options()),
    };
    let keyboard = seat.add_keyboard(
        xkb_config,
        saved.keyboard.repeat_delay as i32,
        saved.keyboard.repeat_rate as i32,
    )?;
    let pointer = seat.add_pointer();

    let handle = event_loop.handle();

    // New Wayland clients
    handle.insert_source(
        socket,
        |stream, _, state: &mut FeatherCompositor| match state
            .display_handle
            .insert_client(stream, Arc::new(ClientState::default()))
        {
            Ok(client) => {
                if let Ok(credentials) = client.get_credentials(&state.display_handle) {
                    let cs = client.get_data::<ClientState>().unwrap();
                    cs.pid
                        .store(credentials.pid as u32, std::sync::atomic::Ordering::Relaxed);
                    if state.xwayland.as_ref().and_then(|x| x.running_pid)
                        == Some(credentials.pid as u32)
                    {
                        cs.xwayland
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
            Err(err) => tracing::warn!("Не удалось принять клиента: {err}"),
        },
    )?;

    // Client requests are dispatched as soon as they arrive, not once per frame
    handle.insert_source(
        Generic::new(display, Interest::READ, Mode::Level),
        |_, display, state| {
            // SAFETY: the display is never dropped while the event loop runs
            let started = Instant::now();
            let res = unsafe { display.get_mut().dispatch_clients(state) };
            if let Err(err) = res {
                tracing::warn!("Ошибка обработки клиентов: {err}");
            }
            state
                .slow_steps
                .note(started.elapsed(), format_args!("запросы клиентов"));
            Ok(PostAction::Continue)
        },
    )?;

    if let Some(winit_loop) = winit_loop {
        handle.insert_source(winit_loop, |event, _, state| {
            state.handle_winit_event(event)
        })?;
    }

    let (screenshot_tx, screenshot_rx) = crate::screenshot::channel_source();
    event_loop
        .handle()
        .insert_source(screenshot_rx, |event, _, state| {
            if let smithay::reexports::calloop::channel::Event::Msg(finished) = event {
                state.install_screenshot(finished);
            }
        })?;
    let (screencast_tx, screencast_rx) = crate::screencast::channel_source();
    event_loop
        .handle()
        .insert_source(screencast_rx, |event, _, state| {
            if let smithay::reexports::calloop::channel::Event::Msg(finished) = event {
                state.install_recording(finished);
            }
        })?;

    // Only used by the nested backend; DRM has its own damage tracking per output
    let damage_tracker = OutputDamageTracker::new(initial_size, 1.0, Transform::Flipped180);

    crate::gtk_shell::create_global(&dh);
    smithay::wayland::xdg_system_bell::XdgSystemBellState::new::<FeatherCompositor>(&dh);
    let appmenus = crate::appmenu::AppMenus::new(
        &dh,
        &handle,
        is_standalone || use_drm || std::env::var_os("FEATHER_APPMENU_REGISTRAR").is_some(),
    )?;
    let pending_autostart = args
        .iter()
        .position(|a| a == "--autostart")
        .and_then(|pos| args.get(pos + 1))
        .cloned();

    let mut state = FeatherCompositor {
        debug_input_only: larvis_desktop || std::env::var_os("FEATHER_DEBUG_INPUT_ONLY").is_some(),
        larvis_desktop,
        larvis_manual_input: false,
        larvis_held_keys: Default::default(),
        larvis_wait_for_release: false,
        larvis_shown: false,
        controls: None,
        mpris: None,
        modal_keyboard_focus: false,
        session_locked,
        auth: Default::default(),
        polkit: None,
        lock: Default::default(),
        power: crate::power::Power::new(saved.power),
        idle_notifier: smithay::wayland::idle_notify::IdleNotifierState::new(&dh,event_loop.handle()),
        session_lock_state: smithay::wayland::session_lock::SessionLockManagerState::new::<FeatherCompositor,_>(&dh, |_|true),
        trash_full: false,
        trash_watcher: None,
        trash_tx: None,
        app_watchers: Vec::new(),
        apps_tx: None,
        apps_reload_armed: false,
        apps_pending: None,
        display_handle: dh,
        loop_handle: handle,
        loop_signal: event_loop.get_signal(),
        backend,
        cursor: {
            let mut cm = crate::cursor::CursorManager::new(saved.pointer.cursor_theme.as_deref(), saved.pointer.cursor_size);
            if use_drm || larvis_desktop {
                cm.preload(init_scale);
            }
            cm
        },
        pointer_config: saved.pointer.clone(),
        show_about: !larvis_desktop && saved.show_about,
        pointer_managed: false,
        input_devices: Vec::new(),
        refresh_mhz,
        rounded_program,
        glass,
        drop_shelf: Default::default(),
        damage_tracker,
        needs_redraw: true,
        animations: crate::animation::Animations::default(),
        appmenus,
        tray: None,
        notifications: None,
        api: None,
        sounds: None,
        sound_preferences: saved.sounds,
        xwayland: None,
        xwayland_missing: false,
        hot_corners: crate::hot_corners::HotCorners::new(saved.hot_corners),
        spaces: Default::default(),
        mission: None,
        night: crate::night::NightShift::new(saved.night),
        brightness: None,
        gtk_theme: saved.gtk_theme,
        own_session: false,
        pending_autostart,
        appmenu_ready: false,
        autostart_launched: false,
        idle_frame_timer_armed: false,
        housekeeping_timer: None,
        housekeeping_wall_due: None,
        shown_windows: Vec::new(),
        hidden_frame_timer_armed: false,
        frame_heads: Vec::new(),
        idle_heads: Vec::new(),
        idle_frame_heads: None,
        frame_cost: Duration::ZERO,
        slow_steps: SlowSteps::default(),
        render_deadline_armed: None,
        frame_pending: false,
        frame_seq: 0,
        swap_interval_disabled: false,
        start_time: Instant::now(),
        compositor_state,
        xdg_shell_state,
        xdg_decoration_state,
        kde_decoration_state,
        xdg_activation_state,
        xdg_foreign_state,
        xdg_dialog_state,
        shm_state,
        dmabuf_state,
        dmabuf_global,
        drm_syncobj_state,
        seat_state,
        data_device_state,
        primary_selection_state,
        ext_data_control_state,
        wlr_data_control_state,
        layer_shell_state,
        layer_focus: None,
        foreign_list_state,
        foreign: Default::default(),
        output_manager_state,
        viewporter_state,
        presentation_state,
        fractional_scale_state,
        cursor_shape_state,
        relative_pointer_state,
        pointer_constraints_state,
        active_constraint: None,
        pointer_capture_suspended: false,
        popups: PopupManager::default(),
        seat,
        keyboard,
        pointer,
        monitors: vec![crate::monitors::Monitor{info:crate::monitors::Info{name:output.name(),rect:crate::monitors::Rect{x:0,y:0,w:logical_w,h:logical_h},mode:crate::system_settings::Mode{width:phys_w,height:phys_h,refresh:refresh_mhz},primary:true,rotation:crate::monitors::Rotation::Normal},output:output.clone(),global:_output_global}],
        monitor_preferences: saved.monitor_layout.clone(),
        output_preferences: saved.output_preferences.clone(),
        output_change: None,
        virtual_displays: (virtual_displays && !use_drm)
            .then(|| crate::monitors::virtual_connectors(phys_w, phys_h, refresh_mhz)),
        monitor_layout_loaded: false,
        preview_monitor: None,
        output,
        phys_w,
        phys_h,
        scale_factor: init_scale,
        xwayland_hidpi: saved.xwayland_hidpi,
        explicit_scale,
        wayland_socket_name: socket_name.clone(),
        fonts: FontSystem::new(),
        app_registry: AppRegistry::new(),
        shell: {
            let mut shell = MacShell::new(logical_w, logical_h);
            shell.theme = saved.wallpaper;
            shell.dock_zoom_enabled = saved.dock_zoom;
            shell.dnd_enabled = saved.do_not_disturb;
            shell.dock_hidden = saved.dock_autohide;
            shell.dnd_schedule = saved.dnd_schedule;
            shell.notify_apps = saved.notify_apps.clone();
            shell.notify_sounds = saved.notify_sounds;
            shell.dnd_urgent = saved.dnd_urgent;
            shell
        },
        windows: Vec::new(),
        next_win_id: 1,
        pointer_location: Point::from((logical_w as f64 * 0.5, logical_h as f64 * 0.5)),
        active_drag: None,
        green_hover: None,
        window_memory: crate::window_memory::WindowMemory::load(),
        game_mode: crate::game_mode::GameMode::default(),
        disk_search: crate::spotlight::DiskSearch::new(&event_loop.handle())?,
        clip_history: crate::clipboard::ClipHistory::new(saved.clipboard_history, &event_loop.handle())?,
        restore_session: saved.restore_session,
        last_titlebar_click: None,
        pressed_buttons: Vec::new(),
        pointer_focus_dirty: false,
        frame_stats: std::env::var_os("FEATHER_PROFILE").map(|_| crate::render::FrameStats::default()),
        screenshot_request: None,
        screenshot_select: None,
        desktop_tx: None,
        desktop_focus_top: None,
        client_clipboard_mimes: Vec::new(),
        screenshot_tx,
        screencast: crate::screencast::ScreenRecorderState::new(screencast_tx),
        casts: Default::default(),
        consumed_buttons: Vec::new(),
        compositor_cursor: None,
        user_interacted: false,
        dock_model_dirty: true,
        dock_pins: Vec::new(),
        dock_locked: saved.dock_locked,
        icon_drag: None,
        active_layout_name: "EN".to_string(),
        active_layout_index: 0,
        keyboard_config: saved.keyboard.clone(),
        typing_sound: Default::default(),
        keybindings: saved.keybindings.clone(),
        key_repeat: Default::default(),
        sticky_keys: saved.sticky_keys,
        super_tap: Default::default(),
        physically_held_modifiers: Default::default(),
        latched_modifiers: Default::default(),
        caps_hold: None,
        modifier_used_while_held: false,
        gestures: Default::default(),
        audio_hud: Default::default(),
        banner: Default::default(),
        scratch: Default::default(),
        space_layouts: Default::default(),
        activation_deferred: false,
        preferences: None,
        wallpaper_picker: None,
        wallpaper_cycle_timer: None,
        system_settings: crate::system_settings::Panel {keybindings:saved.keybindings.clone(),..Default::default()},
        first_run: Default::default(),
        shortcuts_guide: Default::default(),
        first_run_completed: saved.first_run_completed,
        system_preferences: crate::system_preferences::State{browser:saved.default_browser.clone(),terminal:saved.default_terminal.clone().unwrap_or_else(||"feather-terminal.desktop".into()),file_manager:saved.default_file_manager.clone().unwrap_or_else(||"feather-files.desktop".into()),..Default::default()},
        system_worker: None,
        display_modes: Vec::new(),display_name: String::new(),pending_display: None,display_generation: 0,
        display_preference: saved.display.clone(),
        screen_capture_policy: saved.screen_capture_policy,
        screen_capture_cursor: saved.screen_capture_cursor,
        screen_capture_apps: saved.screen_capture_apps.clone(),
        notes_buffer: "Привет из Пёрышко DE!\nНажмите Alt + Shift для переключения языка (RU / EN).\nНажмите Super + Space для вызова Spotlight.\nНажмите Super + = для переключения HiDPI Retina масштаба!".to_string(),
    };

    state.preferences = Some(crate::settings::Worker::new(&state.loop_handle)?);
    if !state.larvis_desktop && !state.window_memory.space_modes.is_empty() {
        let modes = state.window_memory.space_modes.clone();
        if let Some(max_s) = modes.iter().map(|&(s, _)| s).max() {
            state.spaces.count = state
                .spaces
                .count
                .max((max_s + 1).min(crate::spaces::MAX_SPACES));
        }
        state.space_layouts.load_modes(&modes);
        state.space_layout_sync();
    }
    state.wallpaper_picker = Some(crate::wallpaper::Picker::new(
        &state.loop_handle,
        state.wayland_socket_name.clone(),
    )?);
    state.shell.wallpaper_image = saved.wallpaper_image.clone();
    state.shell.wallpaper_prefs = saved.wallpaper_prefs;
    state.start_wallpaper_cycle();
    state.system_worker = Some(crate::system_preferences::Worker::new(
        &state.loop_handle,
        saved.default_browser.clone(),
        saved.default_terminal.clone(),
        saved.default_file_manager.clone(),
    )?);
    state.refresh_input_source(0);
    state.sync_typing_sound();
    crate::animation::set_speed(saved.animation_speed);
    crate::tray_icon::set_colored(saved.tray_colored_icons);
    state
        .animations
        .set_enabled(saved.animations, &state.windows, &state.shell);
    if let crate::backend::Backend::Drm(d) = &state.backend {
        let specs = d.specs();
        state.sync_monitors(specs);
    } else if state.virtual_displays.is_some() {
        state.sync_virtual_displays();
    }
    state.refresh_display_choices();

    let raster = crate::raster::RasterSender::new(&state.loop_handle, state.fonts.for_worker())?;
    state.shell.attach_raster(raster);
    if crate::theme::dock_autohide() {
        // Starts hidden: one short slide out of the way at login
        state.animations.set_dock_hidden(true);
    }
    state.start_desktop()?;
    state.start_drop_shelf()?;
    state.drop_shelf.set_pos(saved.drop_shelf_pos);
    state.start_trash()?;
    state.start_app_watch()?;
    crate::apps::set_cursor_env(
        crate::cursor::theme_name(state.pointer_config.cursor_theme.as_deref()),
        state.pointer_config.cursor_size,
    );
    if is_standalone && !state.backend.is_drm() {
        crate::labwc::apply(state.pointer_config.clone(), state.scale_factor);
    }
    state.controls = Some(crate::controls::Controls::new(&state.loop_handle)?);
    if !state.sound_preferences.auto_headphones {
        if let Some(c) = &state.controls {
            let _ = c.send(crate::controls::Control::AutoHeadphones(false));
        }
    }
    state.mpris = crate::mpris::Mpris::new(&state.loop_handle)
        .map_err(|e| tracing::warn!("MPRIS: {e}"))
        .ok();
    state.sounds = Some(crate::sounds::Sounds::new(&state.loop_handle)?);
    if is_standalone || use_drm || std::env::var_os("FEATHER_DEBUG_TRAY").is_some() {
        state.tray = Some(crate::tray::Tray::new(&state.loop_handle)?);
    }
    // X11 programs: our own display, satellite only once an X client connects.
    // FEATHER_XWAYLAND=0 turns it off; =1 enables it in a nested run.
    let xwayland = std::env::var("FEATHER_XWAYLAND").ok();
    if xwayland.as_deref() != Some("0")
        && (is_standalone || use_drm || xwayland.as_deref() == Some("1"))
    {
        state.start_xwayland(is_standalone || use_drm);
    }
    // Real hardware: only our own session (a nested run must not dim the host's monitor)
    if is_standalone || use_drm || std::env::var_os("FEATHER_DEBUG_BRIGHTNESS").is_some() {
        state.brightness = crate::brightness::Brightness::new(&state.loop_handle).ok();
        crate::battery::start(&state.loop_handle);
    }
    // Nested runs share the host's session bus: they never serve its notifications.
    if is_standalone || use_drm || std::env::var_os("FEATHER_DEBUG_NOTIFY").is_some() {
        state.notifications = Some(crate::notifications::Notifications::new(
            &state.loop_handle,
        )?);
    }
    // Desktop API: a nested run serves it only while the name is free; FEATHER_API=0 turns it off
    if std::env::var("FEATHER_API").as_deref() != Ok("0") {
        state.api = crate::api::Api::new(&state.loop_handle, is_standalone || use_drm)
            .map_err(|e| tracing::warn!("API: {e}"))
            .ok();
    }

    // Start Polkit Authentication Agent (for MouseVPN / pkexec password prompts) and D-Bus env
    if larvis_desktop {
        let ready =
            std::env::var_os("FEATHER_LARVIS_READY").ok_or("missing Larvis readiness path")?;
        let bus = std::env::var("DBUS_SESSION_BUS_ADDRESS")?;
        std::fs::write(ready, format!("{bus}\n{socket_name}\n"))?;
    } else {
        spawn_session_services(&socket_name, is_standalone);
    }
    state.own_session = is_standalone || use_drm;
    if state.own_session && !state.debug_input_only && !larvis_desktop {
        crate::game_mode::boost_compositor_priority();
    }
    state.shell.topbar_hidden = larvis_desktop;
    crate::gtk_theme::set_enabled(state.gtk_theme);
    if state.own_session && state.gtk_theme {
        crate::gtk_theme::apply(appearance() == Appearance::Dark);
    }
    // Own polkit agent in a real session; FEATHER_POLKIT_AGENT=1 forces it (tests),
    // FEATHER_POLKIT=lxqt keeps the external agent.
    let own_agent = std::env::var("FEATHER_POLKIT").as_deref() != Ok("lxqt")
        && (is_standalone || std::env::var_os("FEATHER_POLKIT_AGENT").is_some());
    if own_agent {
        match crate::polkit_agent::Agent::start(&state.loop_handle, is_standalone) {
            Ok(agent) => state.polkit = Some(agent),
            Err(e) => {
                tracing::warn!("polkit: {e}");
                crate::apps::spawn_polkit_fallback(&socket_name);
            }
        }
    } else if is_standalone {
        crate::apps::spawn_polkit_fallback(&socket_name);
    }

    state.dock_pins = saved
        .dock
        .clone()
        .unwrap_or_else(|| state.app_registry.default_pins());
    // Keep insertion indices identical to the visible pinned order for legacy configs.
    if !state
        .dock_pins
        .iter()
        .any(|id| id == crate::apps::AppRegistry::PERMANENT)
    {
        state
            .dock_pins
            .insert(0, crate::apps::AppRegistry::PERMANENT.into());
    }

    state.pointer_managed = state.backend.is_drm() || crate::labwc::host_pid().is_some();
    if saved.caffeine && !state.larvis_desktop {
        state.shell.caffeine = true;
        state.sync_idle_inhibit();
    }
    if state.show_about {
        state.open_or_focus_builtin(BuiltinWindowKind::AboutFeather);
    }
    if !state.first_run_completed
        && (state.own_session
            || args.iter().any(|a| a == "--first-run")
            || std::env::var_os("FEATHER_FIRST_RUN").is_some())
        && std::env::var_os("FEATHER_DEBUG_OPEN").is_none()
    {
        state.open_or_focus_builtin(BuiltinWindowKind::FirstRun);
    }
    if std::env::var_os("FEATHER_DEBUG_ANIMATIONS").is_some() {
        // Deterministic lifecycle exercise in our own compositor; no synthetic host input.
        for step in 0..8u64 {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(1000 + step * 1000)),
                move |_, _, state| {
                    match step {
                        0 | 1 => {
                            if let Some(win) = state.windows.iter().rev().find(|w| w.mapped) {
                                let target = match state.app_key(win) {
                                    AppKey::App(i) => DockTarget::App(i),
                                    AppKey::Window(id) => DockTarget::Window(id),
                                };
                                state.execute_shell_action(ShellClickAction::DockPress(target));
                            }
                        }
                        2 => {
                            state.shell.open_menu = Some(crate::shell::TopMenu::App);
                            state.shell.overlay_dirty = true;
                        }
                        3 => {
                            state.shell.close_menus();
                            state.shell.control_center_open = true;
                            state.shell.overlay_dirty = true;
                        }
                        4 => {
                            state.shell.close_menus();
                            state.shell.spotlight_open = true;
                            state.shell.overlay_dirty = true;
                        }
                        5 => {
                            state.shell.close_menus();
                            state.toggle_launchpad();
                        }
                        6 => state.toggle_launchpad(),
                        _ => {}
                    }
                    state.needs_redraw = true;
                    TimeoutAction::Drop
                },
            )?;
        }
    }
    if std::env::var_os("FEATHER_DEBUG_RASTER_STRESS").is_some() {
        // Own-state stress only: change snapshots while jobs are queued, no host input.
        for step in 0..18u64 {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(300 + step * 60)),
                move |_, _, state| {
                    if step == 17 {
                        set_appearance(Appearance::Dark);
                        state.shell.theme = WallpaperTheme::TahoeNight;
                        state.apply_hidpi_scale(1.5);
                        state.shell.launchpad = Some(crate::launchpad::Launchpad::new(
                            &state.app_registry,
                            state.shell.screen_w,
                            state.shell.screen_h,
                        ));
                    } else {
                        match step % 3 {
                            0 => {
                                state.shell.theme = state.shell.theme.next();
                                state.shell.invalidate_all();
                                state.drop_shelf.mark_dirty();
                            }
                            1 => state.apply_hidpi_scale(if step % 2 == 0 { 2.0 } else { 1.25 }),
                            _ => {
                                if state.shell.launchpad.is_some() {
                                    state.toggle_launchpad();
                                }
                                state.toggle_launchpad();
                                if let Some(lp) = state.shell.launchpad.as_mut() {
                                    lp.set_query(
                                        &state.app_registry,
                                        if step % 2 == 0 {
                                            "term".into()
                                        } else {
                                            String::new()
                                        },
                                    );
                                    lp.set_page(1);
                                }
                            }
                        }
                    }
                    state.needs_redraw = true;
                    TimeoutAction::Drop
                },
            )?;
        }
    }
    if let Ok(path) = std::env::var("FEATHER_DEBUG_APPMENU") {
        let activate = std::env::var_os("FEATHER_DEBUG_APPMENU_ACTIVATE").is_some();
        let delay = std::env::var("FEATHER_DEBUG_APPMENU_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1500);
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(delay)),
            move |_, _, state| {
                let action =
                    state
                        .shell
                        .debug_client_menu_path(&path, activate, &state.app_registry);
                if let Some(action) = action {
                    state.execute_shell_action(action);
                } else {
                    tracing::warn!("Отладочное меню не найдено: {path}");
                }
                state.needs_redraw = true;
                TimeoutAction::Drop
            },
        )?;
    }
    if std::env::var_os("FEATHER_DEBUG_DESKTOP").is_some() {
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(1500)),
            |_, _, state| {
                let screen = (state.shell.screen_w, state.shell.screen_h);
                state.shell.desktop.debug_select(screen);
                state.needs_redraw = true;
                TimeoutAction::Drop
            },
        )?;
    }
    debug_checks::install(&mut state)?;
    if std::env::var_os("FEATHER_DEBUG_DND").is_some()
        && std::env::var("FEATHER_DEBUG_DND").as_deref() != Ok("resize-all")
    {
        // Desktop "drag-me.txt" → Files window, then Files' first item → empty desktop.
        // Pointer events go only to our own nested compositor and its test client.
        // FEATHER_DEBUG_DND=move: only drag the desktop icon to another place on the desktop
        let mode = std::env::var("FEATHER_DEBUG_DND").unwrap_or_default();
        let steps: Vec<(u64, &'static str)> = if mode == "resize" {
            vec![
                (3000, "edge-press"),
                (3300, "drag-right"),
                (3700, "release"),
                (4500, "report"),
            ]
        } else if mode == "menu" {
            vec![(3000, "menu")]
        } else if mode == "move" {
            vec![
                (3000, "desk-press"),
                (3400, "move-left"),
                (3800, "release"),
                (5000, "report"),
            ]
        } else {
            vec![
                (4000, "desk-press"),
                (4600, "move-files"),
                (5200, "release"),
                (7000, "files-press"),
                (7600, "move-desk"),
                (8200, "release"),
                (9500, "report"),
            ]
        };
        for (at, step) in steps {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(at)),
                move |_, _, state| {
                    let files_win = state
                        .windows
                        .iter()
                        .find(|w| w.app_id == "feather-files" && w.is_visible())
                        .map(|w| (w.x as f64, w.y as f64, w.width as f64, w.height as f64));
                    match step {
                        "desk-press" => {
                            let screen = (state.shell.screen_w, state.shell.screen_h);
                            state.shell.desktop.ensure_layout(screen);
                            if let Some(i) = state.shell.desktop.debug_index("drag-me.txt") {
                                let (x, y) = state.shell.desktop.position(i, screen);
                                state.debug_pointer_motion(x + 48.0, y + 30.0);
                                state.debug_pointer_button(0x110, true);
                            }
                        }
                        "files-press" => {
                            if let Some((x, y, _, _)) = files_win {
                                // First icon of the grid: sidebar 220 + padding, toolbar 52 + 10
                                state.debug_pointer_motion(
                                    x + 220.0 + 8.0 + 55.0,
                                    y + 52.0 + 10.0 + 38.0,
                                );
                                state.debug_pointer_button(0x110, true);
                            }
                        }
                        "move-left" => {
                            let from = (state.pointer_location.x, state.pointer_location.y);
                            for k in 1..=10 {
                                state.debug_pointer_motion(
                                    from.0 - 20.0 * k as f64,
                                    from.1 + 10.0 * k as f64,
                                );
                            }
                        }
                        "move-files" | "move-desk" => {
                            let from = (state.pointer_location.x, state.pointer_location.y);
                            let to = match (step, files_win) {
                                ("move-files", Some((x, y, w, h))) => (x + w * 0.6, y + h * 0.6),
                                // Empty desktop above the Files window
                                (_, Some((x, y, w, _))) => (x + w * 0.3, (y - 70.0).max(80.0)),
                                _ => (300.0, 120.0),
                            };
                            for k in 1..=12 {
                                let t = k as f64 / 12.0;
                                state.debug_pointer_motion(
                                    from.0 + (to.0 - from.0) * t,
                                    from.1 + (to.1 - from.1) * t,
                                );
                            }
                        }
                        "release" => state.debug_pointer_button(0x110, false),
                        "edge-press" => {
                            if let Some(w) = state
                                .windows
                                .iter()
                                .find(|w| w.app_id == "feather-terminal" && w.is_visible())
                            {
                                let (x, y) = (
                                    (w.x + w.width) as f64 - 2.0,
                                    w.y as f64 + w.height as f64 * 0.5,
                                );
                                state.debug_pointer_motion(x, y);
                                state.debug_pointer_button(0x110, true);
                            }
                        }
                        "drag-right" => {
                            let from = (state.pointer_location.x, state.pointer_location.y);
                            for k in 1..=10 {
                                state.debug_pointer_motion(
                                    from.0 - 15.0 * k as f64,
                                    from.1 + 8.0 * k as f64,
                                );
                            }
                        }
                        "menu" => {
                            let screen = (state.shell.screen_w, state.shell.screen_h);
                            state.shell.desktop.ensure_layout(screen);
                            if let Some(i) = state.shell.desktop.debug_index("drag-me.txt") {
                                let (x, y) = state.shell.desktop.position(i, screen);
                                state.debug_pointer_motion(x + 48.0, y + 30.0);
                                state.debug_pointer_button(0x111, true);
                                state.debug_pointer_button(0x111, false);
                            }
                        }
                        _ => eprintln!("[feather-dnd-test] done"),
                    }
                    TimeoutAction::Drop
                },
            )?;
        }
    }
    // Screenshot pipeline test without synthetic input: FEATHER_DEBUG_CAPTURE=screen|window|area
    if let Ok(kind) = std::env::var("FEATHER_DEBUG_CAPTURE") {
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(2500)),
            move |_, _, state| {
                if kind == "select" {
                    // Shows the selection UI with a fixed anchor; the pointer is where the host left it
                    state.start_screenshot_selection();
                    if let Some(sel) = state.screenshot_select.as_mut() {
                        sel.debug_anchor((120.0, 90.0));
                    }
                    state.screenshot_motion();
                    return TimeoutAction::Drop;
                }
                let target = match kind.as_str() {
                    "window" => state.window_target(|_| true),
                    "area" => Some(crate::screenshot::Target::Area {
                        x: 100.0,
                        y: 50.0,
                        w: 300.5,
                        h: 200.0,
                        radius: 0.0,
                    }),
                    _ => None,
                };
                state.take_screenshot(target.unwrap_or(crate::screenshot::Target::Screen));
                TimeoutAction::Drop
            },
        )?;
    }
    // Screen video recording pipeline test without synthetic input: FEATHER_DEBUG_RECORD=1,
    // or FEATHER_DEBUG_RECORD=<seconds> for a longer recording
    if let Some(value) = std::env::var_os("FEATHER_DEBUG_RECORD") {
        let secs = value
            .to_str()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|s| *s > 1.0)
            .unwrap_or(1.4);
        // As when the HUD opens before recording
        crate::screencast::warm_up_encoder_probe();
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(800)),
            |_, _, state| {
                state.start_screen_recording(None);
                TimeoutAction::Drop
            },
        )?;
        let stop_at = Duration::from_millis(800) + Duration::from_secs_f64(secs);
        state
            .loop_handle
            .insert_source(Timer::from_duration(stop_at), |_, _, state| {
                state.stop_screen_recording();
                TimeoutAction::Drop
            })?;
    }
    if (args.iter().any(|a| a == "--boot-splash")
        || ((is_standalone || use_drm) && std::env::var_os("FEATHER_NO_BOOT_SPLASH").is_none()))
        && std::env::var_os("FEATHER_DEBUG_OPEN").is_none()
    {
        state.start_boot_splash(None);
    }
    if args.iter().any(|a| a == "--login" || a == "--greeter")
        || std::env::var_os("FEATHER_LOGIN").is_some()
    {
        state.open_login_screen();
    }
    if std::env::var_os("FEATHER_DEBUG_LOCK").is_some() {
        state.lock_session();
    }
    // Visual tests: FEATHER_DEBUG_SCREENSHOT=/path.png captures our own output after 2.5 s
    if let Some(path) = std::env::var_os("FEATHER_DEBUG_SCREENSHOT") {
        let path = std::path::PathBuf::from(path);
        let delay = std::env::var("FEATHER_DEBUG_SCREENSHOT_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2500);
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(delay)),
            move |_, _, state| {
                state.screenshot_request = Some(path.clone());
                state.needs_redraw = true;
                TimeoutAction::Drop
            },
        )?;
    }
    // Development aid for screenshot tests: FEATHER_DEBUG_OPEN=launchpad
    match std::env::var("FEATHER_DEBUG_OPEN").as_deref() {
        Ok("launchpad") => state.toggle_launchpad(),
        Ok("screencap" | "screencast") => state.toggle_screen_recorder(),
        Ok("boot-splash") => state.start_boot_splash(Some(0.68)),
        Ok("login") => state.open_login_screen(),
        Ok("confirm-restart") => state.confirm_restart(),
        Ok("confirm-poweroff") => state.confirm_power_off(),
        Ok("menu-feather") => state.shell.open_menu = Some(crate::shell::TopMenu::Feather),
        Ok("menu-app") => state.shell.open_menu = Some(crate::shell::TopMenu::App),
        Ok("menu-window") => state.shell.open_menu = Some(crate::shell::TopMenu::Window),
        Ok("cc") => state.shell.control_center_open = true,
        Ok("ring") => {
            // Кольцо открывается, когда появятся окна (--autostart): ждём, пока они нарисуются
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(
                    std::env::var("FEATHER_DEBUG_RING_MS")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(1500),
                )),
                |_, _, state| {
                    state.open_ring();
                    TimeoutAction::Drop
                },
            )?;
            // Щелчок по выбранному сектору через настоящую обработку мыши: переход виден по D-Bus
            if let Some(ms) = std::env::var("FEATHER_DEBUG_RING_CLICK_MS")
                .ok()
                .and_then(|s| s.parse().ok())
            {
                state.loop_handle.insert_source(
                    Timer::from_duration(Duration::from_millis(ms)),
                    |_, _, state| {
                        if let Some((x, y)) =
                            state.shell.ring.as_ref().map(|r| r.slot_center(r.selected))
                        {
                            let o = state
                                .primary_monitor()
                                .map_or((0, 0), |m| (m.info.rect.x, m.info.rect.y));
                            state.debug_pointer_motion(
                                f64::from(x) + f64::from(o.0),
                                f64::from(y) + f64::from(o.1),
                            );
                            state.debug_pointer_button(0x110, true);
                            state.debug_pointer_button(0x110, false);
                        }
                        TimeoutAction::Drop
                    },
                )?;
            }
        }
        Ok("center") => state.shell.toggle_center(),
        Ok("dock-minimized") => {
            if let Some(w) = state.windows.last_mut() {
                w.minimized = true;
            }
            state.dock_model_dirty = true;
            state.refresh_focus();
        }
        Ok("cc-wifi") => {
            state.shell.control_center_open = true;
            state.shell.cc.open(crate::control_panel::Page::Wifi);
        }
        Ok("cc-bluetooth") => {
            state.shell.control_center_open = true;
            state.shell.cc.open(crate::control_panel::Page::Bluetooth);
        }
        Ok("cc-sound") => {
            state.shell.control_center_open = true;
            state.shell.cc.open(crate::control_panel::Page::Sound);
        }
        Ok("menu-hud") => {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(1400)),
                |_, _, s| {
                    s.shell.toasts.clear();
                    s.open_or_focus_builtin(BuiltinWindowKind::QuickNotes);
                    if let Some(w) = s.windows.iter_mut().find(|w| w.app_id == "builtin.notes") {
                        w.x = 76;
                        w.y = 66;
                    }
                    let item =
                        |id: i32,
                         label: &str,
                         shortcut: &str,
                         checked: bool,
                         children: Vec<crate::appmenu::MenuNode>| {
                            crate::appmenu::MenuNode {
                                id,
                                label: label.into(),
                                shortcut: shortcut.into(),
                                enabled: true,
                                visible: true,
                                separator: false,
                                checked,
                                radio: false,
                                submenu: !children.is_empty(),
                                children,
                            }
                        };
                    let root = item(
                        0,
                        "",
                        "",
                        false,
                        vec![
                            item(
                                1,
                                "Файл",
                                "",
                                false,
                                vec![
                                    item(10, "Сохранить заметку", "⌘S", false, vec![]),
                                    item(
                                        11,
                                        "Экспорт",
                                        "",
                                        false,
                                        vec![
                                            item(
                                                12,
                                                "Экспортировать как PDF…",
                                                "⇧⌘E",
                                                false,
                                                vec![],
                                            ),
                                            item(
                                                13,
                                                "Экспортировать в Markdown…",
                                                "⌥⌘M",
                                                false,
                                                vec![],
                                            ),
                                        ],
                                    ),
                                ],
                            ),
                            item(
                                2,
                                "Правка",
                                "",
                                false,
                                vec![item(20, "Найти и заменить…", "⌥⌘F", false, vec![])],
                            ),
                            item(
                                3,
                                "Вид",
                                "",
                                false,
                                vec![item(30, "Режим фокуса", "⌃⌘F", true, vec![])],
                            ),
                        ],
                    );
                    s.shell.client_menu = Some(std::sync::Arc::new(root));
                    s.shell.client_generation = 1;
                    s.open_picker(crate::shell::SpotlightMode::MenuHud);
                    if let Ok(q) = std::env::var("FEATHER_DEBUG_HUD_QUERY") {
                        s.shell.spotlight_query = q;
                        s.spotlight_refresh();
                    }
                    s.needs_redraw = true;
                    TimeoutAction::Drop
                },
            )?;
        }
        Ok("pip") => {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(1600)),
                |_, _, s| {
                    s.shell.toasts.clear();
                    s.open_or_focus_builtin(BuiltinWindowKind::SystemSettings);
                    if let Some(w) = s
                        .windows
                        .iter_mut()
                        .find(|w| w.app_id == "builtin.settings")
                    {
                        w.x = (s.shell.screen_w - w.width - 170).max(48);
                        w.y = 76;
                    }
                    s.open_or_focus_builtin(BuiltinWindowKind::QuickNotes);
                    if let Some(id) = s
                        .windows
                        .iter()
                        .find(|w| w.app_id == "builtin.notes")
                        .map(|w| w.id)
                    {
                        let _ = s.set_window_pip_state(id, true, true, true);
                    }
                    s.needs_redraw = true;
                    TimeoutAction::Drop
                },
            )?;
        }
        Ok("space-banner") => {
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(1800)),
                |_, _, s| {
                    s.shell.toasts.clear();
                    s.spaces = crate::spaces::Spaces {
                        current: 1,
                        count: 3,
                    };
                    s.set_space_mode(1, crate::space_layout::SpaceMode::Tape, false);
                    s.show_space_banner(false);
                    TimeoutAction::Drop
                },
            )?;
        }
        Ok("sound-mixer") => {
            state.controls = None;
            state.loop_handle.insert_source(
                Timer::from_duration(Duration::from_millis(1400)),
                |_, _, s| {
                    s.shell.toasts.clear();
                    let vol = |pct: u32| vec![(pct * 65536 + 50) / 100; 2];
                    s.shell.cc.audio = crate::controls::Audio {
                        default: "alsa_output.speakers".into(),
                        sinks: vec![
                            crate::controls::Sink {
                                index: 1,
                                name: "alsa_output.speakers".into(),
                                label: "Динамики MacBook Pro".into(),
                                channels: vol(72),
                                ..Default::default()
                            },
                            crate::controls::Sink {
                                index: 2,
                                name: "alsa_output.usb_dac".into(),
                                label: "USB ЦАП · Наушники".into(),
                                channels: vol(58),
                                headphones: true,
                                ..Default::default()
                            },
                        ],
                        streams: vec![
                            crate::controls::AudioStream {
                                index: 41,
                                name: "Google Chrome".into(),
                                subtitle: "YouTube — 4K HDR".into(),
                                sink_index: 1,
                                sink_name: "alsa_output.speakers".into(),
                                channels: vol(85),
                                ..Default::default()
                            },
                            crate::controls::AudioStream {
                                index: 42,
                                name: "Telegram Desktop".into(),
                                subtitle: "Голосовой чат".into(),
                                sink_index: 2,
                                sink_name: "alsa_output.usb_dac".into(),
                                channels: vol(64),
                                ..Default::default()
                            },
                            crate::controls::AudioStream {
                                index: 43,
                                name: "Музыка".into(),
                                subtitle: "Lossless FLAC".into(),
                                sink_index: 1,
                                sink_name: "alsa_output.speakers".into(),
                                channels: vol(40),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    };
                    s.open_or_focus_builtin(BuiltinWindowKind::SystemSettings);
                    s.apply_system_setting(crate::system_settings::Action::Page(
                        crate::system_settings::Page::Sound,
                    ));
                    s.system_settings.scroll = 640.0;
                    if let Some(w) = s
                        .windows
                        .iter_mut()
                        .find(|w| w.app_id == "builtin.settings")
                    {
                        w.x = 40;
                        w.y = 48;
                    }
                    s.mark_settings_dirty();
                    s.shell.control_center_open = true;
                    s.shell.cc.open(crate::control_panel::Page::Sound);
                    s.shell.cc.sound_only = true;
                    s.shell.topbar_dirty = true;
                    s.shell.overlay_dirty = true;
                    s.needs_redraw = true;
                    TimeoutAction::Drop
                },
            )?;
        }
        Ok("settings-displays") => state.apply_system_setting(
            crate::system_settings::Action::Page(crate::system_settings::Page::Displays),
        ),
        Ok("settings-network") => state.apply_system_setting(crate::system_settings::Action::Page(
            crate::system_settings::Page::Network,
        )),
        Ok("settings-bluetooth") => state.apply_system_setting(
            crate::system_settings::Action::Page(crate::system_settings::Page::Bluetooth),
        ),
        Ok("settings-defaults") => state.apply_system_setting(
            crate::system_settings::Action::Page(crate::system_settings::Page::Defaults),
        ),
        Ok("settings-keyboard") => {
            state.apply_system_setting(crate::system_settings::Action::Page(
                crate::system_settings::Page::Keyboard,
            ));
            state.system_settings.scroll = 420.0;
        }
        Ok("settings-browser-picker") => {
            state.apply_system_setting(crate::system_settings::Action::Page(
                crate::system_settings::Page::Defaults,
            ));
            state.apply_system_setting(crate::system_settings::Action::AppPicker(
                crate::system_preferences::DefaultKind::Browser,
            ));
        }
        Ok("settings-privacy") => state.apply_system_setting(crate::system_settings::Action::Page(
            crate::system_settings::Page::Privacy,
        )),
        Ok("settings-accessibility") => state.apply_system_setting(
            crate::system_settings::Action::Page(crate::system_settings::Page::Accessibility),
        ),
        Ok("settings-language") => state.apply_system_setting(
            crate::system_settings::Action::Page(crate::system_settings::Page::Language),
        ),
        Ok("settings-screenshots") => {
            state.apply_system_setting(crate::system_settings::Action::Page(
                crate::system_settings::Page::Desktop,
            ));
            state.system_settings.scroll = 320.0;
            state.mark_settings_dirty();
        }
        Ok("about") => state.open_or_focus_builtin(BuiltinWindowKind::AboutFeather),
        Ok("shortcuts" | "shortcuts-guide") => {
            state.open_or_focus_builtin(BuiltinWindowKind::ShortcutsGuide);
        }
        Ok("first-run" | "welcome" | "first-run-0") => {
            state.first_run.step = 0;
            state.open_or_focus_builtin(BuiltinWindowKind::FirstRun);
        }
        Ok("first-run-1") => {
            state.first_run.step = 1;
            state.open_or_focus_builtin(BuiltinWindowKind::FirstRun);
        }
        Ok("first-run-2") => {
            state.first_run.step = 2;
            state.open_or_focus_builtin(BuiltinWindowKind::FirstRun);
        }
        Ok("first-run-3") => {
            state.first_run.step = 3;
            state.open_or_focus_builtin(BuiltinWindowKind::FirstRun);
        }
        Ok("preview") => {
            if let Some(cmd) = crate::apps::preview_command() {
                crate::apps::spawn_wayland_command(
                    &format!("{cmd} --sample-pdf /tmp/feather-sample-preview.pdf"),
                    &state.wayland_socket_name,
                );
            }
        }
        Ok("textedit") => {
            if let Some(cmd) = crate::apps::textedit_command() {
                crate::apps::spawn_wayland_command(
                    &format!("{cmd} --sample /tmp/feather-sample-textedit.md"),
                    &state.wayland_socket_name,
                );
            }
        }
        Ok("calc") => {
            if let Some(cmd) = crate::apps::calc_command() {
                crate::apps::spawn_wayland_command(
                    &format!("{cmd} --demo"),
                    &state.wayland_socket_name,
                );
            }
        }
        _ => {}
    }

    state.start_power();
    // Slow housekeeping: clock, RSS, toasts. Nothing else polls.
    arm_housekeeping(&mut state, Duration::from_secs(1));
    // Event-driven main loop: sleeps until input, a client request or a timer fires,
    // and only renders when something actually changed.
    event_loop.run(None, &mut state, |state| {
        state.refresh_housekeeping();
        let settings_visible = state
            .windows
            .iter()
            .any(|w| w.app_id == "builtin.settings" && w.is_visible());
        let network_settings_open =
            settings_visible && state.system_settings.page == crate::system_settings::Page::Network;
        let bluetooth_settings_open = settings_visible
            && state.system_settings.page == crate::system_settings::Page::Bluetooth;
        let defaults_settings_open = settings_visible
            && state.system_settings.page == crate::system_settings::Page::Defaults;
        let privacy_settings_open =
            settings_visible && state.system_settings.page == crate::system_settings::Page::Privacy;
        if !network_settings_open && state.system_settings.wifi_target.is_some() {
            state.system_settings.wifi_target = None;
            state.system_settings.wifi_password.clear();
        }
        if !defaults_settings_open && state.system_settings.autostart_picker {
            state.system_settings.autostart_picker = false;
            state.system_settings.autostart_query.clear();
        }
        if !privacy_settings_open && state.system_settings.privacy_picker {
            state.system_settings.privacy_picker = false;
            state.system_settings.privacy_query.clear();
        }
        if let Some(controls) = &mut state.controls {
            let sound_settings_open = settings_visible
                && state.system_settings.page == crate::system_settings::Page::Sound;
            let wifi_open = (state.shell.control_center_open
                && matches!(
                    state.shell.cc.page,
                    crate::control_panel::Page::Wifi | crate::control_panel::Page::Password
                ))
                || network_settings_open;
            let bluetooth_open = (state.shell.control_center_open
                && state.shell.cc.page == crate::control_panel::Page::Bluetooth)
                || bluetooth_settings_open;
            let sound_streams_open = (state.shell.control_center_open
                && state.shell.cc.page == crate::control_panel::Page::Sound)
                || sound_settings_open;
            controls.sync(
                state.shell.control_center_open || sound_settings_open,
                wifi_open,
                bluetooth_open,
                sound_streams_open,
            );
        }
        if !state.shell.control_center_open {
            state.shell.cc.close();
        }
        state.sync_modal_keyboard_focus();
        state.flush_appmenu_commands();
        if let Some(tray) = &mut state.tray {
            tray.sync_menu(state.shell.tray_open_ids());
        }
        if state.pointer_focus_dirty {
            state.refresh_pointer_focus();
        }
        state.sync_pointer_constraint();
        state.refresh_lock();
        state.sync_idle_inhibit();
        state.flush_hotplug();
        state.flush_output_change();
        state.flush_display_mode();
        state.render_if_needed();
        if let Err(err) = state.display_handle.flush_clients() {
            tracing::warn!("Ошибка flush_clients: {err}");
        }
    })?;

    state.game_mode.shutdown();
    // Logout: our programs run in sessions of their own and would outlive us
    let ended = feather_ui::process::end_sessions(Duration::from_millis(1500));
    tracing::info!("Выход: завершено программ сеанса: {ended}");
    Ok(())
}

/// Reorders bottom-to-top window IDs in `order` so that for every `(child, parent)` edge in
/// `edges`, `child` appears strictly above (`index >`) `parent`, while preserving sibling order
/// and leaving unrelated windows stacked above `parent` untouched.
pub(crate) fn enforce_child_dialog_order(order: &mut Vec<u64>, edges: &[(u64, u64)]) -> bool {
    if edges.is_empty() || order.len() < 2 {
        return false;
    }
    let mut changed = false;
    for _ in 0..4 {
        let mut pass_moved = false;
        let snapshot = order.clone();
        for parent_id in snapshot {
            let Some(p_idx) = order.iter().position(|&id| id == parent_id) else {
                continue;
            };
            let below: Vec<u64> = order[..p_idx]
                .iter()
                .copied()
                .filter(|&cid| edges.iter().any(|&(c, p)| c == cid && p == parent_id))
                .collect();
            if below.is_empty() {
                continue;
            }
            order.retain(|id| !below.contains(id));
            if let Some(new_p_idx) = order.iter().position(|&id| id == parent_id) {
                let mut insert_at = new_p_idx + 1;
                for cid in below {
                    order.insert(insert_at, cid);
                    insert_at += 1;
                }
                pass_moved = true;
                changed = true;
            }
        }
        if !pass_moved {
            break;
        }
    }
    changed
}

#[cfg(test)]
mod dialog_stack_tests {
    use super::enforce_child_dialog_order;

    #[test]
    fn raises_buried_child_dialog_above_clicked_parent_to_top() {
        // Parent (48) was clicked and moved to top above its dialog (50) and unrelated (13)
        let mut order = vec![50, 13, 48];
        assert!(enforce_child_dialog_order(&mut order, &[(50, 48)]));
        assert_eq!(order, vec![13, 48, 50]);
    }

    #[test]
    fn keeps_background_parent_child_above_parent_without_stealing_top_window() {
        // Unrelated window 13 is focused on top; dialog 50 slipped under parent 48
        let mut order = vec![50, 48, 13];
        assert!(enforce_child_dialog_order(&mut order, &[(50, 48)]));
        assert_eq!(order, vec![48, 50, 13]);
        // Already ordered: no-op
        assert!(!enforce_child_dialog_order(&mut order, &[(50, 48)]));
    }

    #[test]
    fn handles_nested_child_chains_and_sibling_order() {
        let mut chain = vec![3, 2, 1];
        assert!(enforce_child_dialog_order(&mut chain, &[(2, 1), (3, 2)]));
        assert_eq!(chain, vec![1, 2, 3]);

        let mut siblings = vec![10, 20, 99, 1];
        assert!(enforce_child_dialog_order(
            &mut siblings,
            &[(10, 1), (20, 1)]
        ));
        assert_eq!(siblings, vec![99, 1, 10, 20]);
    }
}
