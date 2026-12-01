use std::time::{Duration, Instant};

use smithay::{
    backend::renderer::{
        element::{
            memory::MemoryRenderBufferRenderElement,
            render_elements,
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            utils::{CropRenderElement, Relocate, RelocateRenderElement, RescaleRenderElement},
            Element, Kind,
        },
        gles::GlesRenderer,
        Color32F,
    },
    desktop::{PopupManager, WindowSurfaceType},
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Physical, Point, Scale},
    wayland::compositor::{with_surface_tree_downward, SurfaceAttributes, TraversalAction},
};

use crate::{
    shell::MacShell,
    theme::ui_scale,
    window::{BuiltinContext, ManagedWindow},
    FeatherCompositor,
};

/// Per-frame timings, enabled with FEATHER_PROFILE=1 and printed every 2 seconds
#[derive(Default)]
pub struct FrameStats {
    window_start: Option<Instant>,
    renders: u32,
    submits: u32,
    commits: u32,
    pub direct_scanouts: u32,
    cpu_ms: f64,
    gpu_ms: f64,
    swap_ms: f64,
    worst_ms: f64,
    /// Key press → first submitted frame after the focused client reacted
    pub key_pressed_at: Option<Instant>,
    pub key_answered: bool,
    key_latency_ms: Vec<f64>,
    animation: Option<AnimationStats>,
}

#[derive(Default)]
struct AnimationStats {
    frames: u32,
    first_cpu_ms: f64,
    cpu_ms: f64,
    gpu_ms: f64,
    worst_gpu_ms: f64,
    start: Option<Instant>,
}

impl FrameStats {
    pub fn record_commit(&mut self) {
        self.commits += 1;
        if self.key_pressed_at.is_some() {
            self.key_answered = true;
        }
    }

    pub fn record_key(&mut self) {
        self.key_pressed_at = Some(Instant::now());
        self.key_answered = false;
    }

    fn record_animation(&mut self, active: bool, cpu: Duration, gpu: Duration) {
        if !active && self.animation.is_none() {
            return;
        }
        let stats = self.animation.get_or_insert_with(AnimationStats::default);
        stats.start.get_or_insert_with(Instant::now);
        if stats.frames == 0 {
            stats.first_cpu_ms = cpu.as_secs_f64() * 1e3;
        } else {
            stats.cpu_ms += cpu.as_secs_f64() * 1e3;
        }
        stats.frames += 1;
        stats.gpu_ms += gpu.as_secs_f64() * 1e3;
        stats.worst_gpu_ms = stats.worst_gpu_ms.max(gpu.as_secs_f64() * 1e3);
        if !active {
            let stats = self.animation.take().unwrap();
            let n = stats.frames as f64;
            let elapsed = stats.start.unwrap().elapsed().as_secs_f64();
            eprintln!("[feather-profile] анимация: {} кадров, {:.0}/с | CPU первый {:.2} мс, следующие {:.3} мс | сцена+GL {:.2} мс, худший {:.2} мс | пружины остановлены",
                stats.frames, (n - 1.0) / elapsed.max(0.001), stats.first_cpu_ms,
                stats.cpu_ms / (n - 1.0).max(1.0), stats.gpu_ms / n, stats.worst_gpu_ms);
        }
    }

    fn record(&mut self, cpu: Duration, gpu: Duration, swap: Option<Duration>) {
        let start = *self.window_start.get_or_insert_with(Instant::now);
        self.renders += 1;
        self.cpu_ms += cpu.as_secs_f64() * 1e3;
        self.gpu_ms += gpu.as_secs_f64() * 1e3;
        let total = (cpu + gpu).as_secs_f64() * 1e3;
        if let Some(swap) = swap {
            self.submits += 1;
            self.swap_ms += swap.as_secs_f64() * 1e3;
            if self.key_answered {
                if let Some(t) = self.key_pressed_at.take() {
                    self.key_latency_ms.push(t.elapsed().as_secs_f64() * 1e3);
                }
                self.key_answered = false;
            }
        }
        self.worst_ms = self.worst_ms.max(total);
        let elapsed = start.elapsed().as_secs_f64();
        if elapsed >= 2.0 {
            let n = self.renders.max(1) as f64;
            let scanout_note = if self.direct_scanouts > 0 {
                format!(", scanout {}/{}", self.direct_scanouts, self.submits)
            } else {
                String::new()
            };
            eprintln!(
                "[feather-profile] кадров {:.0}/с (с изменениями {:.0}/с{scanout_note}), коммитов {:.0}/с | CPU-буферы {:.2} мс, сцена+GL {:.2} мс, худший {:.2} мс, swap {:.2} мс",
                self.renders as f64 / elapsed,
                self.submits as f64 / elapsed,
                self.commits as f64 / elapsed,
                self.cpu_ms / n,
                self.gpu_ms / n,
                self.worst_ms,
                self.swap_ms / self.submits.max(1) as f64,
            );
            if !self.key_latency_ms.is_empty() {
                let n = self.key_latency_ms.len() as f64;
                let avg = self.key_latency_ms.iter().sum::<f64>() / n;
                let max = self.key_latency_ms.iter().cloned().fold(0.0, f64::max);
                eprintln!(
                    "[feather-profile] клавиша → кадр (до отправки хосту): среднее {avg:.1} мс, худшее {max:.1} мс, нажатий {}",
                    self.key_latency_ms.len()
                );
            }
            let animation = self.animation.take();
            *self = FrameStats::default();
            self.animation = animation;
        }
    }
}

render_elements! {
    pub SceneElement<=GlesRenderer>;
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
    Surface=RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>,
    Rounded=crate::rounded::RoundedSurfaceElement,
    Texture=smithay::backend::renderer::element::texture::TextureRenderElement<smithay::backend::renderer::gles::GlesTexture>,
    Glass=crate::glass::GlassElement,
}

render_elements! {
    pub FeatherElement<=GlesRenderer>;
    Animated=RelocateRenderElement<RescaleRenderElement<SceneElement>>,
}

type VirtualOutputElement = CropRenderElement<
    RelocateRenderElement<RescaleRenderElement<RelocateRenderElement<FeatherElement>>>,
>;

render_elements! {
    pub OutputElement<=GlesRenderer>;
    View=RelocateRenderElement<FeatherElement>,
    Virtual=VirtualOutputElement,
}
fn output_elements(
    elements: Vec<FeatherElement>,
    rect: crate::monitors::Rect,
    scale: f64,
) -> Vec<OutputElement> {
    let offset = (
        -(rect.x as f64 * scale).round() as i32,
        -(rect.y as f64 * scale).round() as i32,
    );
    elements
        .into_iter()
        .map(|e| {
            OutputElement::View(RelocateRenderElement::from_element(
                e,
                offset,
                Relocate::Relative,
            ))
        })
        .collect()
}

impl crate::animation::Visual {
    pub(crate) fn element(self, element: SceneElement, scale: f64) -> FeatherElement {
        let pivot = (
            (self.center.0 * scale).round() as i32,
            (self.center.1 * scale).round() as i32,
        )
            .into();
        let offset = (
            (self.offset.0 * scale).round() as i32,
            (self.offset.1 * scale).round() as i32,
        );
        FeatherElement::Animated(RelocateRenderElement::from_element(
            RescaleRenderElement::from_element(element, pivot, self.scale),
            offset,
            Relocate::Relative,
        ))
    }
}

impl From<SceneElement> for FeatherElement {
    fn from(element: SceneElement) -> Self {
        crate::animation::Visual::default().element(element, 1.0)
    }
}

pub(crate) const CLEAR_COLOR: Color32F = Color32F::new(0.06, 0.07, 0.12, 1.0);
/// Frame callbacks of idle (no-damage) frames are paced to roughly 60 Hz
const IDLE_FRAME_INTERVAL: Duration = Duration::from_millis(16);
/// Frame callbacks of mapped windows that no output draws (see `schedule_hidden_frame_callbacks`)
const HIDDEN_FRAME_INTERVAL: Duration = Duration::from_secs(1);
/// If the host stops sending frame events (window hidden), don't stall forever
const HOST_FRAME_TIMEOUT: Duration = Duration::from_millis(40);

/// Wayland surface elements are produced at scale 1.0 (logical size at a physical location) and
/// rescaled around their own origin, so the whole scene renders with a single damage tracker
/// at scale 1.0 next to our physical-pixel shell buffers.
pub(crate) fn push_surface_tree(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    location: Point<i32, Physical>,
    scale: f64,
    visual: crate::animation::Visual,
) {
    push_window_surfaces(out, renderer, surface, location, scale, None, None, visual);
}

/// Texture size in pixels and whether the buffer has an alpha channel.
/// Rotated or flipped buffers are left out (the corner shader assumes a normal transform).
fn surface_tex_info(
    surface: &WlSurface,
) -> Vec<(
    smithay::backend::renderer::element::Id,
    smithay::utils::Size<i32, smithay::utils::Buffer>,
    bool,
)> {
    // Returns (id, tex_size, has_alpha).
    // replace_alpha is only for opaque formats. Forcing alpha on an ARGB dmabuf turns a
    // transparent parent (Firefox/Zen) into an opaque black plate over the content subsurface.
    use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
    let mut out = Vec::new();
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |s, states, &()| {
            if let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() {
                let data = data.lock().unwrap();
                if data.buffer_transform() == smithay::utils::Transform::Normal {
                    if let Some(size) = data.buffer_size() {
                        let scale = data.buffer_scale();
                        let has_alpha = match data.buffer() {
                            Some(buf) => {
                                smithay::backend::renderer::buffer_has_alpha(buf).unwrap_or(true)
                            }
                            None => true,
                        };
                        out.push((
                            smithay::backend::renderer::element::Id::from_wayland_resource(s),
                            (size.w * scale, size.h * scale).into(),
                            has_alpha,
                        ));
                    }
                }
            }
        },
        |_, _, &()| true,
    );
    out
}

/// Surface tree of a window; with `clip`, surfaces get GPU-rounded corners
fn push_window_surfaces(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    location: Point<i32, Physical>,
    scale: f64,
    clip: Option<crate::rounded::Clip>,
    program: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    visual: crate::animation::Visual,
) {
    let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = render_elements_from_surface_tree(
        renderer,
        surface,
        location,
        scale,
        visual.alpha,
        Kind::Unspecified,
    );
    let infos = if program.is_some() {
        surface_tex_info(surface)
    } else {
        Vec::new()
    };
    for elem in elems {
        let local = elem.geometry(Scale::from(1.0));
        let info = infos.iter().find(|(id, _, _)| id == elem.id());
        let tex = info.map(|(_, size, _)| *size);
        // Opaque buffers only. An external sampler can still return alpha 0 for XRGB;
        // an ARGB buffer keeps its real alpha so a transparent parent does not cover the page.
        let replace_alpha = matches!(info, Some(&(_, _, false)));
        let origin = local.loc;
        let rescaled = RescaleRenderElement::from_element(elem, origin, scale);
        // Opaque dmabufs (Firefox/Zen XRGB) go through our shader even without rounded
        // corners: the stock external sampler keeps a zero alpha and the window is black.
        let element = match (program, tex, clip) {
            (Some(program), Some(tex), Some(clip)) => {
                SceneElement::Rounded(crate::rounded::RoundedSurfaceElement::new(
                    rescaled,
                    program.clone(),
                    clip,
                    tex,
                    replace_alpha,
                ))
            }
            (Some(program), Some(tex), None) if replace_alpha => {
                SceneElement::Rounded(crate::rounded::RoundedSurfaceElement::new(
                    rescaled,
                    program.clone(),
                    crate::rounded::Clip {
                        geo: local,
                        radius: 0.0,
                        all_corners: false,
                    },
                    tex,
                    true,
                ))
            }
            _ => SceneElement::Surface(rescaled),
        };
        out.push(visual.element(element, scale));
    }
}

/// wp_presentation feedback of the windows (and their popups) a frame on `output` drew
pub(crate) fn take_presentation_feedback(
    output: &smithay::output::Output,
    windows: &[ManagedWindow],
    drawn: &[u64],
    states: &smithay::backend::renderer::element::RenderElementStates,
) -> smithay::desktop::utils::OutputPresentationFeedback {
    use smithay::desktop::utils::{
        surface_presentation_feedback_flags_from_states, take_presentation_feedback_surface_tree,
        OutputPresentationFeedback,
    };
    let mut feedback = OutputPresentationFeedback::new(output);
    for win in windows.iter().filter(|w| drawn.contains(&w.id)) {
        let Some(surface) = win.wl_surface() else {
            continue;
        };
        let popups = PopupManager::popups_for_surface(surface).map(|(p, _)| p.wl_surface().clone());
        for s in std::iter::once(surface.clone()).chain(popups) {
            take_presentation_feedback_surface_tree(
                &s,
                &mut feedback,
                |_, _| Some(output.clone()),
                |s, _| surface_presentation_feedback_flags_from_states(s, states),
            );
        }
    }
    feedback
}

/// Duration of one refresh at `mhz` (millihertz), if known
pub(crate) fn refresh_period(mhz: i32) -> Option<Duration> {
    (mhz > 0).then(|| Duration::from_nanos(1_000_000_000_000 / mhz as u64))
}

/// Pointer image for the DRM backend (front-most elements)
pub(crate) fn cursor_elements(
    renderer: &mut GlesRenderer,
    cursor: &mut crate::cursor::CursorManager,
    pointer: (f64, f64),
    scale: f64,
) -> Vec<FeatherElement> {
    use smithay::input::pointer::CursorImageStatus;
    let mut out = Vec::new();
    let px = (
        (pointer.0 * scale).round() as i32,
        (pointer.1 * scale).round() as i32,
    );
    match cursor.status.clone() {
        CursorImageStatus::Hidden => {}
        CursorImageStatus::Named(icon) => {
            if let Some((buf, hot)) = cursor.named(icon, scale) {
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    ((px.0 - hot.x) as f64, (px.1 - hot.y) as f64),
                    buf,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                ) {
                    out.push(SceneElement::Memory(e).into());
                }
            }
        }
        CursorImageStatus::Surface(surface) => {
            if smithay::utils::IsAlive::alive(&surface) {
                let hot = crate::cursor::surface_hotspot(&surface);
                let loc = Point::from((
                    px.0 - (hot.x as f64 * scale).round() as i32,
                    px.1 - (hot.y as f64 * scale).round() as i32,
                ));
                let elems: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
                    render_elements_from_surface_tree(
                        renderer,
                        &surface,
                        loc,
                        scale,
                        1.0,
                        Kind::Cursor,
                    );
                for elem in elems {
                    let origin = elem.geometry(Scale::from(1.0)).loc;
                    out.push(
                        SceneElement::Surface(RescaleRenderElement::from_element(
                            elem, origin, scale,
                        ))
                        .into(),
                    );
                }
            } else {
                cursor.status = CursorImageStatus::default_named();
            }
        }
    }
    out
}

fn to_phys_point(x: i32, y: i32, scale: f64) -> Point<i32, Physical> {
    Point::from((
        (x as f64 * scale).round() as i32,
        (y as f64 * scale).round() as i32,
    ))
}

pub(crate) fn is_auxiliary_game_window(windows: &[ManagedWindow], w: &ManagedWindow) -> bool {
    w.app_id.eq_ignore_ascii_case("steam_app_default")
        && w.title == "Окно Wayland"
        && windows.iter().any(|other| {
            other.mapped
                && other.app_id.eq_ignore_ascii_case("steam_app_default")
                && other.title != "Окно Wayland"
        })
}

pub(crate) fn top_window_on<'a>(
    windows: &'a [ManagedWindow],
    view: crate::monitors::Rect,
) -> Option<&'a ManagedWindow> {
    windows.iter().rev().find(|w| {
        w.is_visible()
            && !w.pip
            && !is_auxiliary_game_window(windows, w)
            && crate::monitors::Rect {
                x: w.x,
                y: w.y,
                w: w.width,
                h: w.total_height(),
            }
            .intersection(view)
                > 0
    })
}

pub(crate) fn scene_windows_front_to_back(
    windows: &[ManagedWindow],
) -> impl Iterator<Item = &ManagedWindow> {
    windows
        .iter()
        .rev()
        .filter(|w| w.space == crate::scratch::SCRATCH_SPACE)
        .chain(
            windows
                .iter()
                .rev()
                .filter(|w| w.space != crate::scratch::SCRATCH_SPACE && w.pip),
        )
        .chain(
            windows
                .iter()
                .rev()
                .filter(|w| w.space != crate::scratch::SCRATCH_SPACE && !w.pip),
        )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_glass_specs(
    shell: &MacShell,
    windows: &[ManagedWindow],
    animations: &crate::animation::Animations,
    view: crate::monitors::Rect,
    banner: &crate::banner::Banner,
    audio_hud: &crate::audio_hud::Hud,
    screencast: &crate::screencast::ScreenRecorderState,
    drop_shelf: &crate::drop_shelf::DropShelf,
) -> Vec<crate::glass::GlassSpec> {
    use crate::glass::*;
    let primary = view.x == 0 && view.y == 0;
    if !primary || !live_glass_active() {
        return Vec::new();
    }
    let screen = (shell.screen_w, shell.screen_h);
    let mut specs = Vec::with_capacity(12);

    if let Some(s) = banner.glass_spec(screen) {
        specs.push(s);
    }
    if let Some(s) = audio_hud.glass_spec(screen) {
        specs.push(s);
    }
    if let Some(s) = screencast.glass_spec() {
        specs.push(s);
    }
    if let Some(s) = drop_shelf.glass_spec(screen) {
        specs.push(s);
    }

    let top = top_window_on(windows, view);
    let fullscreen_top = top.is_some_and(|w| w.fullscreen && animations.window(w).identity());
    let larvis_top = top.is_some_and(|w| w.larvis);

    if shell.switcher.as_ref().is_some_and(|s| s.visible) {
        let r = shell.switcher_rect;
        specs.push(GlassSpec {
            key: KEY_SWITCHER,
            rect: crate::shell::R::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0),
            radius: 24.0,
            strength: 1.0,
            visual: crate::animation::Visual::default(),
        });
    }
    if let Some(ring) = shell.ring_shown() {
        let dr = crate::ring::disc_radius(ring.len());
        specs.push(GlassSpec {
            key: KEY_RING,
            rect: crate::shell::R::new(ring.center.0 - dr, ring.center.1 - dr, dr * 2.0, dr * 2.0),
            radius: dr,
            strength: 1.0,
            visual: animations.ring(shell),
        });
    }
    if shell.has_visible_overlay() {
        if shell.mission_title_region().is_some() {
            if let Some(pill) = shell.mission_title_glass {
                specs.push(GlassSpec {
                    key: KEY_MISSION_TITLE,
                    rect: pill,
                    radius: 13.0,
                    strength: 0.9,
                    visual: crate::animation::Visual::default(),
                });
            }
        }
        if shell.toast_region().is_some() {
            for (idx, r) in shell.toast_rects().into_iter().enumerate() {
                specs.push(GlassSpec {
                    key: KEY_TOAST_BASE + idx as u64,
                    rect: r,
                    radius: 18.0,
                    strength: 0.95,
                    visual: crate::animation::Visual::default(),
                });
            }
        }
        if shell.overlay_region().is_some() {
            let ov_vis = animations.overlay(shell);
            for (idx, &(r, radius, strength)) in shell.overlay_glass.iter().enumerate() {
                specs.push(GlassSpec {
                    key: KEY_OVERLAY_BASE + idx as u64,
                    rect: r,
                    radius,
                    strength,
                    visual: ov_vis,
                });
            }
        }
    }

    let launchpad_open = shell.launchpad.is_some();
    if (!fullscreen_top || larvis_top)
        && !launchpad_open
        && !shell.topbar_hidden
        && !shell.scratch_open
    {
        specs.push(GlassSpec {
            key: KEY_TOPBAR,
            rect: crate::shell::R::new(
                0.0,
                0.0,
                shell.screen_w as f32,
                crate::theme::TOP_BAR_HEIGHT as f32,
            ),
            radius: 0.0,
            strength: 0.72,
            visual: crate::animation::Visual::default(),
        });
    }
    if (!fullscreen_top || launchpad_open) && !shell.scratch_open {
        use crate::theme::DockEdge;
        let edge = crate::theme::dock_edge();
        let (sx, sy) = shell.dock_shown_origin();
        let hide = animations.dock_hidden() * ((crate::theme::dock_icon() + 24.0) as f64 + 8.0);
        let (hx, hy) = match edge {
            DockEdge::Bottom => (0.0, hide),
            DockEdge::Left => (-hide, 0.0),
            DockEdge::Right => (hide, 0.0),
        };
        let ox = sx + hx as f32;
        let oy = sy + hy as f32;
        if let Some(&(b, radius)) = shell.dock_glass.first() {
            specs.push(GlassSpec {
                key: KEY_DOCK,
                rect: crate::shell::R::new(b.x + ox, b.y + oy, b.w, b.h),
                radius,
                strength: 0.95,
                visual: crate::animation::Visual::default(),
            });
        }
        if let Some(&(lr, lrad)) = shell.dock_glass.get(1) {
            specs.push(GlassSpec {
                key: KEY_DOCK_LABEL,
                rect: crate::shell::R::new(lr.x + ox, lr.y + oy, lr.w, lr.h),
                radius: lrad,
                strength: 0.9,
                visual: crate::animation::Visual::default(),
            });
        }
    }
    specs
}

fn hash_surface_tree(surface: &WlSurface, h: &mut impl std::hash::Hasher) {
    use smithay::backend::renderer::utils::{CommitCounter, RendererSurfaceStateUserData};
    use std::hash::Hash;
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |s, states, &()| {
            smithay::backend::renderer::element::Id::from_wayland_resource(s).hash(h);
            if let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() {
                let data = data.lock().unwrap();
                data.current_commit()
                    .distance(Some(CommitCounter::default()))
                    .unwrap_or(0)
                    .hash(h);
                data.buffer_size().map(|sz| (sz.w, sz.h)).hash(h);
            }
        },
        |_, _, &()| true,
    );
}

fn window_opaque_rects(
    win: &ManagedWindow,
    visual: crate::animation::Visual,
) -> Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
    use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
    use smithay::utils::{Logical, Point, Rectangle, Transform};
    if !visual.identity() || win.minimized || win.pip_ghost {
        return Vec::new();
    }
    let round = !win.maximized && !win.fullscreen && (win.has_titlebar() || !win.client_shadow);
    if win.is_builtin() {
        return clip_opaque_rounded_corners(
            vec![win.frame_rect()],
            win.x,
            win.y,
            win.width,
            win.total_height(),
            round,
        );
    }
    let Some(surface) = win.wl_surface() else {
        return Vec::new();
    };
    let mut raw: Vec<Rectangle<i32, Logical>> = Vec::new();
    // Apply `view.offset` inside the filter callback (matching Smithay's `bbox_from_surface_tree`)
    // so child subsurfaces with non-zero positions (e.g. Chromium/Electron `primary_subsurface`)
    // record their opaque regions at exact global logical coordinates.
    with_surface_tree_downward(
        surface,
        win.surface_origin(),
        |_, states, loc: &Point<i32, Logical>| {
            if let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() {
                let data = data.lock().unwrap();
                if let Some(view) = data.view() {
                    let cur = *loc + view.offset;
                    if data.buffer_transform() == Transform::Normal {
                        if let Some(regions) = data.opaque_regions() {
                            for r in regions {
                                if !r.is_empty() {
                                    raw.push(Rectangle::new(cur + r.loc, r.size));
                                }
                            }
                        }
                    }
                    return TraversalAction::DoChildren(cur);
                }
            }
            TraversalAction::SkipChildren
        },
        |_, _, _| {},
        |_, _, _| true,
    );
    if raw.is_empty() {
        return Vec::new();
    }
    if win.has_titlebar() && win.width > 0 {
        raw.push(Rectangle::new(
            (win.x, win.y).into(),
            (win.width, crate::theme::TITLEBAR_HEIGHT).into(),
        ));
    }
    let clipped =
        clip_opaque_rounded_corners(raw, win.x, win.y, win.width, win.total_height(), round);
    maybe_fill_maximized_opaque(clipped, win.frame_rect(), win.maximized)
}

/// If a maximized opaque window leaves ≤ 2% of its frame uncovered (e.g. 1–2 px HiDPI rounding
/// or tiny CSD corner bevels in Chromium/Electron/Firefox), treat the full maximized frame as
/// opaque so hidden maximized apps behind it are properly occluded and stop burning CPU/GPU.
/// Semi-transparent terminals/widgets report empty opaque regions and are never affected.
fn maybe_fill_maximized_opaque(
    clipped: Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    frame: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    maximized: bool,
) -> Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
    if !maximized || clipped.is_empty() || frame.size.w <= 0 || frame.size.h <= 0 {
        return clipped;
    }
    let uncovered: i64 = frame
        .subtract_rects(clipped.iter().copied())
        .into_iter()
        .map(|r| (r.size.w.max(0) as i64) * (r.size.h.max(0) as i64))
        .sum();
    let total = (frame.size.w as i64) * (frame.size.h as i64);
    if uncovered > 0 && uncovered * 50 <= total {
        vec![frame]
    } else {
        clipped
    }
}

fn clip_opaque_rounded_corners(
    rects: Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    round: bool,
) -> Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
    use smithay::utils::{Logical, Rectangle};
    // Clip to the logical frame so stale oversize surface geometry never claims extra coverage
    let frame = Rectangle::<i32, Logical>::new((x, y).into(), (w.max(0), h.max(0)).into());
    let clipped: Vec<Rectangle<i32, Logical>> = rects
        .into_iter()
        .filter_map(|r| r.intersection(frame))
        .filter(|r| !r.is_empty())
        .collect();
    if !round {
        return clipped;
    }
    let cr = (crate::theme::WINDOW_CORNER_RADIUS.ceil() as i32 + 2)
        .min(w / 2)
        .min(h / 2);
    if cr <= 0 {
        return clipped;
    }
    let corners = [
        Rectangle::new((x, y).into(), (cr, cr).into()),
        Rectangle::new((x + w - cr, y).into(), (cr, cr).into()),
        Rectangle::new((x, y + h - cr).into(), (cr, cr).into()),
        Rectangle::new((x + w - cr, y + h - cr).into(), (cr, cr).into()),
    ];
    clipped
        .into_iter()
        .flat_map(|r| r.subtract_rects(corners))
        .filter(|r| !r.is_empty())
        .collect()
}

fn rect_fully_occluded(
    bounds: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
    opaque: &[smithay::utils::Rectangle<i32, smithay::utils::Logical>],
) -> bool {
    !bounds.is_empty()
        && !opaque.is_empty()
        && bounds.subtract_rects(opaque.iter().copied()).is_empty()
}

fn window_occluded_by(
    win: &ManagedWindow,
    visual: crate::animation::Visual,
    view: crate::monitors::Rect,
    with_shadow: bool,
    has_tile_preview: bool,
    opaque: &[smithay::utils::Rectangle<i32, smithay::utils::Logical>],
) -> bool {
    use smithay::utils::{Logical, Rectangle};
    if opaque.is_empty() || !visual.identity() || has_tile_preview {
        return false;
    }
    if let Some(surface) = win.wl_surface() {
        if PopupManager::popups_for_surface(surface).next().is_some() {
            return false;
        }
    }
    let mut bounds = if win.maximized || win.fullscreen {
        // Maximized/fullscreen windows fill the work area / output without visible outer shadows;
        // do not let overhanging CSD shadow buffers under the Dock/top bar defeat occlusion.
        win.frame_rect()
    } else {
        let pad = if with_shadow && win.draws_shadow() {
            crate::theme::SHADOW_PAD
        } else {
            0
        };
        let mut b = Rectangle::<i32, Logical>::new(
            (win.x - pad, win.y - pad).into(),
            (
                (win.width + pad * 2).max(0),
                (win.total_height() + pad * 2).max(0),
            )
                .into(),
        );
        if let Some(surface) = win.wl_surface() {
            let surf_bbox =
                smithay::desktop::utils::bbox_from_surface_tree(surface, win.surface_origin());
            if !surf_bbox.is_empty() {
                b = b.merge(surf_bbox);
            }
        }
        b
    };
    let view_rect =
        Rectangle::<i32, Logical>::new((view.x, view.y).into(), (view.w, view.h).into());
    let Some(visible_bounds) = bounds.intersection(view_rect) else {
        return true;
    };
    bounds = visible_bounds;
    rect_fully_occluded(bounds, opaque)
}

fn build_world_snap(
    shell: &MacShell,
    windows: &[ManagedWindow],
    animations: &crate::animation::Animations,
    view: crate::monitors::Rect,
) -> crate::glass::WorldSnap {
    use smithay::wayland::shell::wlr_layer::Layer;
    use std::hash::{Hash, Hasher};
    let primary = view.x == 0 && view.y == 0;
    let mut gh = std::collections::hash_map::DefaultHasher::new();
    view.x.hash(&mut gh);
    view.y.hash(&mut gh);
    view.w.hash(&mut gh);
    view.h.hash(&mut gh);
    shell.wallpaper_texture_size.hash(&mut gh);
    if let Some(tb) = &shell.wallpaper_texture {
        smithay::backend::renderer::element::texture::TextureRenderElement::from_texture_buffer(
            (0.0, 0.0),
            tb,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .id()
        .hash(&mut gh);
    } else {
        0u8.hash(&mut gh);
    }
    if primary {
        shell.desktop.visual_fingerprint().hash(&mut gh);
        animations.mission_progress().to_bits().hash(&mut gh);
    }
    animations
        .scratch_progress()
        .clamp(0.0, 1.0)
        .to_bits()
        .hash(&mut gh);
    for item in shell
        .layers
        .iter()
        .filter(|l| matches!(l.layer, Layer::Bottom | Layer::Background) && l.monitor == view)
    {
        item.loc.hash(&mut gh);
        hash_surface_tree(&item.surface, &mut gh);
        for (popup, offset) in PopupManager::popups_for_surface(&item.surface) {
            offset.x.hash(&mut gh);
            offset.y.hash(&mut gh);
            hash_surface_tree(popup.wl_surface(), &mut gh);
        }
    }

    let l0_size = crate::glass::head_l0_size(view);
    let sx = l0_size.0 as f64 / view.w.max(1) as f64;
    let sy = l0_size.1 as f64 / view.h.max(1) as f64;
    let mut win_snaps = Vec::with_capacity(windows.len());
    let mut opaque_front: Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>> = Vec::new();
    for win in scene_windows_front_to_back(windows) {
        let v = animations.window(win);
        if !animations.draws_window(win)
            || (v.identity()
                && crate::monitors::Rect {
                    x: win.x,
                    y: win.y,
                    w: win.width,
                    h: win.total_height(),
                }
                .intersection(view)
                    == 0)
        {
            continue;
        }
        if window_occluded_by(win, v, view, false, false, &opaque_front) {
            continue;
        }
        // In the blur pass we skip window shadows (`!blur_pass`), only padding slightly for CSD/popups
        let pad = if win.client_shadow { 32.0 } else { 4.0 };
        let fx = win.x as f64 - pad;
        let fy = win.y as f64 - pad;
        let fw = (win.width as f64 + pad * 2.0).max(1.0);
        let fh = (win.total_height() as f64 + pad * 2.0).max(1.0);
        let wx0 = v.center.0 + (fx - v.center.0) * v.scale + v.offset.0 - view.x as f64;
        let wy0 = v.center.1 + (fy - v.center.1) * v.scale + v.offset.1 - view.y as f64;
        let ww = (fw * v.scale).max(1.0);
        let wh = (fh * v.scale).max(1.0);
        let lx0 = ((wx0 * sx).floor() as i32).clamp(0, l0_size.0);
        let ly0 = ((wy0 * sy).floor() as i32).clamp(0, l0_size.1);
        let lx1 = (((wx0 + ww) * sx).ceil() as i32).clamp(0, l0_size.0);
        let ly1 = (((wy0 + wh) * sy).ceil() as i32).clamp(0, l0_size.1);
        let l0_rect = smithay::utils::Rectangle::new(
            (lx0, ly0).into(),
            ((lx1 - lx0).max(0), (ly1 - ly0).max(0)).into(),
        );

        let mut whash = std::collections::hash_map::DefaultHasher::new();
        (
            win.x,
            win.y,
            win.width,
            win.total_height(),
            win.fullscreen,
            win.maximized,
            win.ssd,
            win.painted_focused,
            win.deco_gen,
            win.phys_buf_w,
            win.phys_buf_h,
        )
            .hash(&mut whash);
        (
            v.scale.to_bits(),
            v.alpha.to_bits(),
            v.center.0.to_bits(),
            v.center.1.to_bits(),
            v.offset.0.to_bits(),
            v.offset.1.to_bits(),
        )
            .hash(&mut whash);
        if let Some(surface) = win.wl_surface() {
            hash_surface_tree(surface, &mut whash);
            for (popup, offset) in PopupManager::popups_for_surface(surface) {
                offset.x.hash(&mut whash);
                offset.y.hash(&mut whash);
                hash_surface_tree(popup.wl_surface(), &mut whash);
            }
        }
        win_snaps.push((win.id, l0_rect, whash.finish()));

        if win.fullscreen
            && !win.minimized
            && v.identity()
            && win.x <= view.x
            && win.y <= view.y
            && win.x + win.width >= view.x + view.w
            && win.y + win.total_height() >= view.y + view.h
        {
            break;
        }
        opaque_front.extend(window_opaque_rects(win, v));
    }

    crate::glass::WorldSnap {
        globals_hash: gh.finish(),
        windows: win_snaps,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_glass<'a>(
    glass: Option<&mut crate::glass::GlassState>,
    get_renderer: impl FnOnce() -> &'a mut GlesRenderer,
    head_name: &str,
    view: crate::monitors::Rect,
    scale: f64,
    shell: &MacShell,
    windows: &[ManagedWindow],
    rounded: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    animations: &crate::animation::Animations,
    banner: &crate::banner::Banner,
    audio_hud: &crate::audio_hud::Hud,
    screencast: &crate::screencast::ScreenRecorderState,
    drop_shelf: &crate::drop_shelf::DropShelf,
) {
    let Some(glass) = glass else { return };
    if !crate::glass::live_glass_active() {
        return;
    }
    let specs = collect_glass_specs(
        shell, windows, animations, view, banner, audio_hud, screencast, drop_shelf,
    );
    if specs.is_empty() {
        return;
    }
    let out_size = (
        ((view.w as f64 * scale).round() as i32).max(1),
        ((view.h as f64 * scale).round() as i32).max(1),
    );
    let snap = build_world_snap(shell, windows, animations, view);
    glass.prepare(
        head_name,
        out_size,
        view,
        scale,
        &specs,
        snap,
        get_renderer,
        |r, blur_scale| {
            let mut dummy_drawn = Vec::new();
            let world = build_world_scene(
                r,
                shell,
                windows,
                blur_scale,
                rounded,
                animations,
                view,
                &mut dummy_drawn,
                true,
            );
            output_elements(world, view, blur_scale)
        },
    );
}

/// Builds the world behind shell panels (windows, scratch backdrop, bottom/background layers,
/// desktop icons and wallpaper) front-to-back.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_world_scene(
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    windows: &[ManagedWindow],
    scale: f64,
    rounded: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    animations: &crate::animation::Animations,
    view: crate::monitors::Rect,
    drawn: &mut Vec<u64>,
    blur_pass: bool,
) -> Vec<FeatherElement> {
    let mut out: Vec<FeatherElement> = Vec::with_capacity(48);
    let primary = view.x == 0 && view.y == 0;
    let screen_scaled = (
        ((shell.screen_w as f64 * scale).round() as i32).max(1),
        ((shell.screen_h as f64 * scale).round() as i32).max(1),
    );
    let launchpad_open = primary && shell.launchpad.is_some();
    if !blur_pass && launchpad_open && shell.launchpad_bg_key.is_some() {
        // Opaque frosted wallpaper hides every window: nothing below needs drawing
        let src = shell
            .launchpad_bg_key
            .map(|(_, w, h, _)| smithay::utils::Rectangle::from_size((w as f64, h as f64).into()));
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (0.0, 0.0),
            &shell.launchpad_bg,
            Some(animations.launchpad(shell).alpha),
            src,
            Some(screen_scaled.into()),
            Kind::Unspecified,
        ) {
            out.push(SceneElement::Memory(e).into());
        }
        if animations.launchpad(shell).identity() {
            return out;
        }
    }

    let backdrop = animations.scratch_progress().clamp(0.0, 1.0);
    let mut backdrop_due = backdrop > 0.0;
    let mut opaque_front: Vec<smithay::utils::Rectangle<i32, smithay::utils::Logical>> = Vec::new();
    for win in scene_windows_front_to_back(windows) {
        // Everything below the Подложка's windows is seen through its backdrop
        if backdrop_due && win.space != crate::scratch::SCRATCH_SPACE {
            backdrop_due = false;
            push_scratch_backdrop(&mut out, renderer, shell, backdrop, view, scale);
        }
        if !animations.draws_window(win)
            || (animations.window(win).identity()
                && crate::monitors::Rect {
                    x: win.x,
                    y: win.y,
                    w: win.width,
                    h: win.total_height(),
                }
                .intersection(view)
                    == 0)
        {
            continue;
        }
        let visual = animations.window(win);
        let has_preview = !blur_pass
            && shell
                .tile_preview
                .target
                .is_some_and(|(id, frame, _)| id == win.id && frame.intersection(view) > 0);
        if window_occluded_by(win, visual, view, !blur_pass, has_preview, &opaque_front) {
            continue;
        }
        push_window(&mut out, renderer, win, visual, scale, rounded, !blur_pass);
        drawn.push(win.id);
        if !blur_pass {
            if let Some((id, frame, _)) = shell.tile_preview.target {
                if id == win.id && frame.intersection(view) > 0 {
                    out.extend(
                        shell
                            .tile_preview
                            .elements(renderer, frame, scale)
                            .into_iter()
                            .map(|e| FeatherElement::from(SceneElement::Memory(e))),
                    );
                }
            }
        }

        if win.fullscreen
            && !win.minimized
            && visual.identity()
            && win.x <= view.x
            && win.y <= view.y
            && win.x + win.width >= view.x + view.w
            && win.y + win.total_height() >= view.y + view.h
        {
            // Nothing below a fullscreen window is visible
            return out;
        }
        opaque_front.extend(window_opaque_rects(win, visual));
    }

    if backdrop_due {
        push_scratch_backdrop(&mut out, renderer, shell, backdrop, view, scale);
    }
    push_layers(
        &mut out,
        renderer,
        shell,
        smithay::wayland::shell::wlr_layer::Layer::Bottom,
        view,
        scale,
    );

    // Mission Control dims the desktop behind the spread windows
    let dim = if primary {
        animations.mission_progress()
    } else {
        0.0
    };
    if dim > 0.0 {
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (0.0, 0.0),
            &shell.mission_dim,
            Some((0.35 * dim) as f32),
            Some(smithay::utils::Rectangle::from_size((4.0, 4.0).into())),
            Some(screen_scaled.into()),
            Kind::Unspecified,
        ) {
            out.push(SceneElement::Memory(e).into());
        }
    }
    if primary {
        out.extend(
            shell
                .desktop
                .elements(renderer, (shell.screen_w, shell.screen_h), scale),
        );
    }
    push_layers(
        &mut out,
        renderer,
        shell,
        smithay::wayland::shell::wlr_layer::Layer::Background,
        view,
        scale,
    );
    let wp_size = (
        ((view.w as f64 * scale).round() as i32).max(1),
        ((view.h as f64 * scale).round() as i32).max(1),
    );
    // The source rect must be the (low-res) buffer itself; by default Smithay would use the
    // destination size and sample outside the texture
    if let Some(texture) = &shell.wallpaper_texture {
        let (w, h) = shell.wallpaper_texture_size;
        out.push(
            SceneElement::Texture(
                smithay::backend::renderer::element::texture::TextureRenderElement::from_texture_buffer(
                    (view.x as f64 * scale, view.y as f64 * scale),
                    texture,
                    None,
                    Some(smithay::utils::Rectangle::from_size((w as f64, h as f64).into())),
                    Some(wp_size.into()),
                    Kind::Unspecified,
                ),
            )
            .into(),
        );
    }
    out
}

/// Builds the scene front-to-back (first element is on top), as the damage tracker expects.
/// `drawn` gets the ids of the windows that are part of it (they get frame callbacks).
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_scene(
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    windows: &[ManagedWindow],
    scale: f64,
    pointer: (f64, f64),
    rounded: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    animations: &crate::animation::Animations,
    view: crate::monitors::Rect,
    drawn: &mut Vec<u64>,
    drop_shelf: &crate::drop_shelf::DropShelf,
    mut glass: Option<(&mut crate::glass::GlassState, &str)>,
) -> Vec<FeatherElement> {
    use crate::glass::*;
    let mut out: Vec<FeatherElement> = Vec::with_capacity(72);
    let primary = view.x == 0 && view.y == 0;
    if primary {
        push_space_thumbnails(
            &mut out, renderer, shell, windows, scale, rounded, animations, drawn,
        );
    }
    // Pictures of the hidden Подложка are uploaded as soon as its programs repaint, while nothing
    // moves: otherwise they all arrive in the first frame of its slide and cost it a frame
    if primary
        && shell.scratch_count > 0
        && !shell.scratch_open
        && animations.scratch_progress() == 0.0
    {
        for surface in windows
            .iter()
            .filter(|w| w.space == crate::scratch::SCRATCH_SPACE && w.mapped)
            .filter_map(|w| w.wl_surface())
        {
            let _ = smithay::backend::renderer::utils::import_surface_tree(renderer, surface);
        }
    }
    if !shell.layers.is_empty() {
        use smithay::wayland::shell::wlr_layer::Layer;
        push_layers(&mut out, renderer, shell, Layer::Overlay, view, scale);
        let covered = top_window_on(windows, view).is_some_and(|w| w.fullscreen);
        if !covered {
            push_layers(&mut out, renderer, shell, Layer::Top, view, scale);
        }
    }
    let top = top_window_on(windows, view);
    let fullscreen_top = top.is_some_and(|w| w.fullscreen && animations.window(w).identity());
    // Larvis's desktop is fullscreen under our menu bar (its item switches back); its own Dock stays
    let larvis_top = top.is_some_and(|w| w.larvis);

    if primary {
        if shell.ghost.is_some() {
            let half = crate::shell::GHOST_SIZE as f64 * 0.5;
            if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (
                    ((pointer.0 - half) * scale).round(),
                    ((pointer.1 - half) * scale).round(),
                ),
                &shell.ghost_buffer,
                Some(1.0),
                None,
                None,
                Kind::Unspecified,
            ) {
                out.push(SceneElement::Memory(e).into());
            }
        }

        let mut push_glass = |out: &mut Vec<FeatherElement>, spec: GlassSpec| {
            if let Some((g, head)) = glass.as_mut() {
                if let Some(el) = g.element(head, &spec, scale) {
                    out.push(spec.visual.element(SceneElement::Glass(el), scale));
                }
            }
        };

        let mut mem = |out: &mut Vec<FeatherElement>,
                       loc: (f64, f64),
                       buf,
                       src,
                       visual: crate::animation::Visual| {
            if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                loc,
                buf,
                Some(visual.alpha),
                src,
                None,
                Kind::Unspecified,
            ) {
                out.push(visual.element(SceneElement::Memory(e), scale));
            }
        };

        if shell.switcher.as_ref().is_some_and(|s| s.visible) {
            let r = shell.switcher_rect;
            mem(
                &mut out,
                ((r.x as f64 * scale).round(), (r.y as f64 * scale).round()),
                &shell.switcher_buffer,
                None,
                crate::animation::Visual::default(),
            );
            push_glass(
                &mut out,
                GlassSpec {
                    key: KEY_SWITCHER,
                    rect: crate::shell::R::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0),
                    radius: 24.0,
                    strength: 1.0,
                    visual: crate::animation::Visual::default(),
                },
            );
        }
        if let Some(ring) = shell.ring_shown() {
            // Спереди назад: подпись, иконки, подсветка с огоньком, стекло. Всё движение — GPU:
            // буферы не перерисовываются, пока кольцо открывается, гаснет или подсветка едет.
            let n = ring.len();
            let open = animations.ring_open();
            let disc = animations.ring(shell);
            let at =
                |r: crate::shell::R| ((r.x as f64 * scale).round(), (r.y as f64 * scale).round());
            let g = &shell.ring_gfx;
            mem(&mut out, at(ring.label_rect()), &g.label, None, disc);
            let c = (ring.center.0 as f64, ring.center.1 as f64);
            for (i, buf) in g.icons.iter().enumerate().take(n) {
                let (travel, s, alpha) = crate::ring::icon_motion(
                    n,
                    i,
                    open,
                    animations.ring_selected(i, ring.selected),
                );
                let (x, y) = ring.slot_center(i);
                let (x, y) = (x as f64, y as f64);
                let visual = crate::animation::Visual {
                    scale: s,
                    alpha,
                    center: (x, y),
                    offset: ((c.0 - x) * (1.0 - travel), (c.1 - y) * (1.0 - travel)),
                };
                mem(&mut out, at(ring.icon_rect(i)), buf, None, visual);
            }
            let a = animations
                .ring_mark_angle()
                .unwrap_or_else(|| crate::ring::angle(n, ring.selected));
            let mark = crate::animation::Visual {
                alpha: disc.alpha * open.clamp(0.0, 1.0) as f32,
                ..disc
            };
            mem(&mut out, at(ring.pip_rect_at(a)), &g.pip, None, mark);
            mem(&mut out, at(ring.mark_rect_at(a)), &g.mark, None, mark);
            mem(&mut out, at(ring.rect()), &g.base, None, disc);
            let dr = crate::ring::disc_radius(n);
            push_glass(
                &mut out,
                GlassSpec {
                    key: KEY_RING,
                    rect: crate::shell::R::new(
                        ring.center.0 - dr,
                        ring.center.1 - dr,
                        dr * 2.0,
                        dr * 2.0,
                    ),
                    radius: dr,
                    strength: 1.0,
                    visual: disc,
                },
            );
        }
        if shell.has_visible_overlay() {
            if let Some(r) = shell.mission_title_region() {
                mem(
                    &mut out,
                    (r.loc.x as f64, r.loc.y as f64),
                    &shell.mission_title_buffer,
                    None,
                    crate::animation::Visual::default(),
                );
                if let Some(pill) = shell.mission_title_glass {
                    push_glass(
                        &mut out,
                        GlassSpec {
                            key: KEY_MISSION_TITLE,
                            rect: pill,
                            radius: 13.0,
                            strength: 0.9,
                            visual: crate::animation::Visual::default(),
                        },
                    );
                }
            }
            if let Some(r) = shell.toast_region() {
                mem(
                    &mut out,
                    (r.loc.x as f64, r.loc.y as f64),
                    &shell.toast_buffer,
                    None,
                    crate::animation::Visual::default(),
                );
                for (idx, tr) in shell.toast_rects().into_iter().enumerate() {
                    push_glass(
                        &mut out,
                        GlassSpec {
                            key: KEY_TOAST_BASE + idx as u64,
                            rect: tr,
                            radius: 18.0,
                            strength: 0.95,
                            visual: crate::animation::Visual::default(),
                        },
                    );
                }
            }
            if let Some(r) = shell.overlay_region() {
                let ov_vis = animations.overlay(shell);
                mem(
                    &mut out,
                    (r.loc.x as f64, r.loc.y as f64),
                    &shell.overlay_buffer,
                    None,
                    ov_vis,
                );
                for (idx, &(or, radius, strength)) in shell.overlay_glass.iter().enumerate() {
                    push_glass(
                        &mut out,
                        GlassSpec {
                            key: KEY_OVERLAY_BASE + idx as u64,
                            rect: or,
                            radius,
                            strength,
                            visual: ov_vis,
                        },
                    );
                }
            }
        }
        let launchpad_open = shell.launchpad.is_some();
        if (!fullscreen_top || larvis_top)
            && !launchpad_open
            && !shell.topbar_hidden
            && !shell.scratch_open
        {
            mem(
                &mut out,
                (0.0, 0.0),
                &shell.topbar_buffer,
                None,
                crate::animation::Visual::default(),
            );
            push_glass(
                &mut out,
                GlassSpec {
                    key: KEY_TOPBAR,
                    rect: crate::shell::R::new(
                        0.0,
                        0.0,
                        shell.screen_w as f32,
                        crate::theme::TOP_BAR_HEIGHT as f32,
                    ),
                    radius: 0.0,
                    strength: 0.72,
                    visual: crate::animation::Visual::default(),
                },
            );
        }
        if (!fullscreen_top || launchpad_open) && !shell.scratch_open {
            use crate::theme::DockEdge;
            let edge = crate::theme::dock_edge();
            let (sx, sy) = shell.dock_shown_origin();
            // Auto-hide: the bar slides beyond its screen edge (GPU offset of the same buffer)
            let hide = animations.dock_hidden() * ((crate::theme::dock_icon() + 24.0) as f64 + 8.0);
            let (hx, hy) = match edge {
                DockEdge::Bottom => (0.0, hide),
                DockEdge::Left => (-hide, 0.0),
                DockEdge::Right => (hide, 0.0),
            };
            let (dock_x, dock_y) = (
                ((sx as f64 + hx) * scale).round(),
                ((sy as f64 + hy) * scale).round(),
            );
            if let Some(b) = shell.bounce.as_ref() {
                if let Some((x, y, size)) = shell.dock_slot_global(b.target) {
                    let (lift, _) = b.offset(Instant::now());
                    // Keep the edge-dependent resting position, but always bounce upwards on screen.
                    let base_size = (b.px as f64 / scale).max(1.0);
                    let inset = (size as f64 - base_size) * 0.5;
                    let lift = lift as f64;
                    let (x, y) = (x as f64, y as f64);
                    let (lx, ly) = match edge {
                        DockEdge::Bottom => (x + inset, y + inset * 2.0 - lift),
                        DockEdge::Left => (x, y + inset - lift),
                        DockEdge::Right => (x + inset * 2.0, y + inset - lift),
                    };
                    let src = smithay::utils::Rectangle::new(
                        (0.0, 0.0).into(),
                        (b.px as f64, b.px as f64).into(),
                    );
                    mem(
                        &mut out,
                        ((lx * scale).round(), (ly * scale).round()),
                        &b.buffer,
                        Some(src),
                        crate::animation::Visual::default(),
                    );
                }
            }
            for (r, key) in &shell.dock_gpu_icons {
                let Some(texture) = shell.dock_icon_textures.get(key) else {
                    continue;
                };
                let loc = (
                    dock_x + (r.x as f64 * scale).round(),
                    dock_y + (r.y as f64 * scale).round(),
                );
                let size = (
                    (r.w as f64 * scale).round() as i32,
                    (r.h as f64 * scale).round() as i32,
                );
                let src =
                    smithay::utils::Rectangle::from_size((key.px as f64, key.px as f64).into());
                out.push(
                    SceneElement::Texture(
                        smithay::backend::renderer::element::texture::TextureRenderElement::from_texture_buffer(
                            loc,
                            texture,
                            None,
                            Some(src),
                            Some(size.into()),
                            Kind::Unspecified,
                        ),
                    )
                    .into(),
                );
            }
            mem(
                &mut out,
                (dock_x, dock_y),
                &shell.dock_buffer,
                None,
                crate::animation::Visual::default(),
            );
            let ox = sx + hx as f32;
            let oy = sy + hy as f32;
            if let Some(&(lr, lrad)) = shell.dock_glass.get(1) {
                push_glass(
                    &mut out,
                    GlassSpec {
                        key: KEY_DOCK_LABEL,
                        rect: crate::shell::R::new(lr.x + ox, lr.y + oy, lr.w, lr.h),
                        radius: lrad,
                        strength: 0.9,
                        visual: crate::animation::Visual::default(),
                    },
                );
            }
            if let Some(&(b, radius)) = shell.dock_glass.first() {
                push_glass(
                    &mut out,
                    GlassSpec {
                        key: KEY_DOCK,
                        rect: crate::shell::R::new(b.x + ox, b.y + oy, b.w, b.h),
                        radius,
                        strength: 0.95,
                        visual: crate::animation::Visual::default(),
                    },
                );
            }
        }
        out.extend(drop_shelf.elements(
            renderer,
            scale,
            (shell.screen_w, shell.screen_h),
            glass.as_mut().map(|(g, h)| (&mut **g, *h)),
        ));
        if let Some(lp) = shell.launchpad.as_ref() {
            let lp_vis = animations.launchpad(shell);
            for ((x, y), buf) in lp.elements() {
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    ((x as f64 * scale).round(), (y as f64 * scale).round()),
                    buf,
                    Some(lp_vis.alpha),
                    None,
                    None,
                    Kind::Unspecified,
                ) {
                    out.push(lp_vis.element(SceneElement::Memory(e), scale));
                }
            }
        }
    }

    out.extend(build_world_scene(
        renderer, shell, windows, scale, rounded, animations, view, drawn, false,
    ));
    out
}

/// Frosted wallpaper over the desktop, faintly letting it through; a plain dim until the
/// frosted picture is ready. Stretched on the GPU from a small buffer shared with Launchpad.
fn push_scratch_backdrop(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    progress: f64,
    view: crate::monitors::Rect,
    scale: f64,
) {
    let size = (
        (view.w as f64 * scale).round() as i32,
        (view.h as f64 * scale).round() as i32,
    );
    let loc = (view.x as f64 * scale, view.y as f64 * scale);
    let (buffer, src, alpha) = match shell.launchpad_bg_key {
        Some((_, w, h, _)) => (&shell.launchpad_bg, (w as f64, h as f64), 0.9 * progress),
        None => (&shell.mission_dim, (4.0, 4.0), 0.5 * progress),
    };
    if let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        loc,
        buffer,
        Some(alpha as f32),
        Some(smithay::utils::Rectangle::from_size(src.into())),
        Some(size.into()),
        Kind::Unspecified,
    ) {
        out.push(SceneElement::Memory(element).into());
    }
}

/// The surfaces of one layer on this monitor, front first
fn push_layers(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    layer: smithay::wayland::shell::wlr_layer::Layer,
    view: crate::monitors::Rect,
    scale: f64,
) {
    for item in shell
        .layers
        .iter()
        .filter(|l| l.layer == layer && l.monitor == view)
    {
        for (popup, offset) in PopupManager::popups_for_surface(&item.surface) {
            let loc = Point::<i32, smithay::utils::Logical>::from(item.loc) + offset
                - popup.geometry().loc;
            push_surface_tree(
                out,
                renderer,
                popup.wl_surface(),
                to_phys_point(loc.x, loc.y, scale),
                scale,
                crate::animation::Visual::default(),
            );
        }
        push_surface_tree(
            out,
            renderer,
            &item.surface,
            to_phys_point(item.loc.0, item.loc.1, scale),
            scale,
            crate::animation::Visual::default(),
        );
    }
}

/// One window: popups, surfaces (rounded corners), our titlebar and, optionally, shadow
pub(crate) fn push_window(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    win: &ManagedWindow,
    visual: crate::animation::Visual,
    scale: f64,
    rounded: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    with_shadow: bool,
) {
    let mut out = out;

    if let Some(surface) = win.wl_surface() {
        let origin = win.surface_origin();
        // Popups (menus, dropdowns, tooltips) sit above their toplevel
        for (popup, popup_offset) in PopupManager::popups_for_surface(surface) {
            let loc = origin + win.geo_loc + popup_offset - popup.geometry().loc;
            // Popups share the opaque-buffer shader: a password dialog is often its own surface
            push_window_surfaces(
                &mut out,
                renderer,
                popup.wl_surface(),
                to_phys_point(loc.x, loc.y, scale),
                scale,
                None,
                rounded,
                visual,
            );
        }
        // macOS corners: bottom ones under our titlebar, all four for square CSD apps. A
        // maximized X window goes through the shader too (no corners): it is the one most
        // often upscaled, and the shader samples a magnified buffer bicubically. Fullscreen
        // windows keep direct scan-out (X ones get the full scale there anyway).
        let round = !win.maximized && !win.fullscreen && (win.has_titlebar() || !win.client_shadow);
        let upscaled_x11 =
            win.maximized && !win.fullscreen && crate::xwayland::is_xwayland_surface(surface);
        let clip = (rounded.is_some() && (round || upscaled_x11)).then(|| {
            let (cx, cy) = win.client_origin();
            let geo = smithay::utils::Rectangle::new(
                to_phys_point(cx, cy, scale),
                (
                    (win.width as f64 * scale).round() as i32,
                    (win.height as f64 * scale).round() as i32,
                )
                    .into(),
            );
            crate::rounded::Clip {
                geo,
                radius: if round {
                    crate::theme::WINDOW_CORNER_RADIUS * scale as f32
                } else {
                    0.0
                },
                all_corners: !win.has_titlebar(),
            }
        });
        push_window_surfaces(
            &mut out,
            renderer,
            surface,
            to_phys_point(origin.x, origin.y, scale),
            scale,
            clip,
            rounded,
            visual,
        );
    }

    if win.has_titlebar() {
        let old = win.decoration_size();
        let resized = win.app_id == "builtin.settings"
            || (scale - crate::theme::ui_scale() as f64).abs() > 0.005;
        let deco_h = if win.is_builtin() {
            win.total_height()
        } else {
            crate::theme::TITLEBAR_HEIGHT
        };
        if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (
                (win.x as f64 * scale).round(),
                (win.y as f64 * scale).round(),
            ),
            &win.decoration_buffer,
            Some(visual.alpha),
            resized
                .then(|| smithay::utils::Rectangle::from_size((old.0 as f64, old.1 as f64).into())),
            resized.then(|| {
                (
                    ((win.width as f64 * scale).round() as i32).max(1),
                    ((deco_h as f64 * scale).round() as i32).max(1),
                )
                    .into()
            }),
            Kind::Unspecified,
        ) {
            out.push(visual.element(SceneElement::Memory(e), scale));
        }
    }

    if with_shadow && win.draws_shadow() {
        out.extend(
            win.shadow
                .elements(renderer, win.frame_rect(), scale, visual.alpha)
                .into_iter()
                .map(|e| visual.element(SceneElement::Memory(e), scale)),
        );
    }
}

/// Mission Control: windows of the other desktops, scaled into their strip tiles. The
/// current desktop's windows are already in the overview (drawing them twice would give
/// one element id two places), and desktops in a slide are drawn by the scene itself.
#[allow(clippy::too_many_arguments)]
fn push_space_thumbnails(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    windows: &[ManagedWindow],
    scale: f64,
    rounded: Option<&smithay::backend::renderer::gles::GlesTexProgram>,
    animations: &crate::animation::Animations,
    drawn: &mut Vec<u64>,
) {
    let Some(m) = shell.mission.as_ref() else {
        return;
    };
    let (sw, sh) = (shell.screen_w as f64, shell.screen_h as f64);
    for tile in m.tiles.iter().filter(|t| !t.current) {
        let space = tile.space.filter(|s| !animations.in_slide(*s));
        if space.is_none() && !tile.larvis {
            continue;
        }
        let r = tile.rect;
        let on_tile = |w: &&ManagedWindow| {
            if tile.larvis {
                w.larvis
            } else {
                !w.pip && Some(w.space) == space
            }
        };
        let (mut x_min, mut x_max) = (0.0_f64, sw);
        for win in windows
            .iter()
            .filter(|w| w.mapped && !w.minimized)
            .filter(on_tile)
        {
            x_min = x_min.min(win.x as f64);
            x_max = x_max.max((win.x + win.width) as f64);
        }
        let span_w = (x_max - x_min).max(1.0);
        let k = ((r.w as f64 - 8.0) / span_w).min((r.h as f64 - 8.0) / sh);
        let (ox, oy) = (
            r.x as f64 + (r.w as f64 - span_w * k) * 0.5,
            r.y as f64 + (r.h as f64 - sh * k) * 0.5,
        );
        for win in windows
            .iter()
            .rev()
            .filter(|w| w.mapped && !w.minimized)
            .filter(on_tile)
        {
            let center = (
                win.x as f64 + win.width as f64 * 0.5,
                win.y as f64 + win.total_height() as f64 * 0.5,
            );
            let visual = crate::animation::Visual {
                scale: k,
                alpha: animations.mission_progress() as f32,
                center,
                offset: (
                    ox + (center.0 - x_min) * k - center.0,
                    oy + center.1 * k - center.1,
                ),
            };
            push_window(out, renderer, win, visual, scale, rounded, false);
            drawn.push(win.id);
        }
    }
}

/// Above everything: dragged desktop icons, or the icon a program gave its drag
fn drag_overlay(
    out: &mut Vec<FeatherElement>,
    renderer: &mut GlesRenderer,
    shell: &MacShell,
    pointer: (f64, f64),
    scale: f64,
) {
    out.extend(
        shell
            .desktop
            .drag_elements((shell.screen_w, shell.screen_h), pointer, scale),
    );
    if let Some(icon) = shell
        .desktop
        .dnd_icon
        .as_ref()
        .filter(|s| smithay::reexports::wayland_server::Resource::is_alive(*s))
    {
        let location = to_phys_point(pointer.0 as i32, pointer.1 as i32, scale);
        push_surface_tree(
            out,
            renderer,
            icon,
            location,
            scale,
            crate::animation::Visual::default(),
        );
    }
}

/// Captures the same elements as the host window without reading its EGL back buffer.
fn save_screenshot(
    renderer: &mut GlesRenderer,
    elements: &[OutputElement],
    size: (i32, i32),
    clear: Color32F,
    path: &std::path::Path,
) {
    use smithay::backend::{
        allocator::Fourcc,
        renderer::{damage::OutputDamageTracker, Bind, ExportMem, Offscreen},
    };
    let saved = (|| {
        let mut texture: smithay::backend::renderer::gles::GlesTexture =
            renderer.create_buffer(Fourcc::Abgr8888, size.into()).ok()?;
        let mut fb = renderer.bind(&mut texture).ok()?;
        OutputDamageTracker::new(size, 1.0, smithay::utils::Transform::Normal)
            .render_output(renderer, &mut fb, 0, elements, clear)
            .ok()?;
        let region = smithay::utils::Rectangle::from_size(size.into());
        let map = renderer
            .copy_framebuffer(&fb, region, Fourcc::Abgr8888)
            .ok()?;
        // Offscreen output uses top-down rows, as in the compositor's screenshot path.
        let data = renderer.map_texture(&map).ok()?.to_vec();
        let size = tiny_skia::IntSize::from_wh(size.0 as u32, size.1 as u32)?;
        tiny_skia::Pixmap::from_vec(data, size)?.save_png(path).ok()
    })()
    .is_some();
    tracing::info!(
        "Скриншот {} → {}",
        path.display(),
        if saved {
            "сохранён"
        } else {
            "ошибка"
        }
    );
}

fn send_window_frames(win: &ManagedWindow, time: u32) {
    if let Some(surface) = win.wl_surface() {
        send_frames_surface_tree(surface, time);
        for (popup, _) in PopupManager::popups_for_surface(surface) {
            send_frames_surface_tree(popup.wl_surface(), time);
        }
    }
}

/// Some surface of the window (or of its popups) asked for a frame callback
pub(crate) fn window_waits_for_frame(win: &ManagedWindow) -> bool {
    let Some(surface) = win.wl_surface() else {
        return false;
    };
    std::iter::once(surface.clone())
        .chain(PopupManager::popups_for_surface(surface).map(|(p, _)| p.wl_surface().clone()))
        .any(|s| surface_waits_for_frame(&s))
}

fn surface_waits_for_frame(surface: &WlSurface) -> bool {
    let waits = std::cell::Cell::new(false);
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |_, states, &()| {
            if !states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .frame_callbacks
                .is_empty()
            {
                waits.set(true);
            }
        },
        |_, _, &()| !waits.get(),
    );
    waits.get()
}

pub fn send_frames_surface_tree(surface: &WlSurface, time: u32) {
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |_surf, states, &()| {
            for callback in states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .frame_callbacks
                .drain(..)
            {
                callback.done(time);
            }
        },
        |_, _, &()| true,
    );
}

impl FeatherCompositor {
    /// Rasterizes dirty shell/decoration buffers on the CPU (only when something changed)
    pub(crate) fn update_cpu_buffers(&mut self) {
        let mut profile = crate::cpu_profile::Batch::new();
        if self.lock.splash.active {
            self.lock.splash.paint(&mut self.fonts, self.scale_factor);
            profile.step("boot-splash");
        }
        if self.lock.active {
            self.shell.ensure_wallpaper_rendered();
            let status = crate::session_lock::LockStatus::new(
                self.shell.battery,
                self.shell
                    .cc
                    .wifi
                    .available
                    .then_some(self.shell.wifi_enabled),
            );
            self.lock.paint(
                &mut self.fonts,
                self.scale_factor,
                &self.active_layout_name,
                status,
                (self.shell.screen_w, self.shell.screen_h),
            );
            profile.step("lock");
            return;
        }
        let screen = (self.shell.screen_w, self.shell.screen_h);
        self.audio_hud
            .paint(&mut self.fonts, self.scale_factor, screen);
        self.banner
            .paint(&mut self.fonts, self.scale_factor, screen);
        self.drop_shelf
            .paint(&mut self.fonts, self.scale_factor, screen);
        // Kept while the Подложка has windows, so that it opens with its frosted glass at once
        self.shell.scratch_backdrop =
            self.animations.scratch_progress() > 0.0 || self.shell.scratch_count > 0;
        profile.step("audio-hud");
        let active_title = self.active_window_title();
        self.shell.ensure_wallpaper_rendered();
        self.shell.ensure_cc_backdrop();
        // The Подложка hides the menu bar and the Dock: they catch up when it goes away
        if !self.shell.scratch_open {
            if self.dock_model_dirty {
                self.dock_model_dirty = false;
                let items = self.build_dock_items();
                self.shell.set_dock_items(items);
                self.shell
                    .set_window_dock_targets(self.build_window_dock_targets());
                let ctx = self.build_menu_context();
                self.shell.set_menu_context(ctx);
            }
            profile.step("model");
            self.shell.ensure_topbar_rendered(
                &mut self.fonts,
                &active_title,
                &self.active_layout_name,
            );
            profile.step("topbar");
            self.shell.ensure_dock_rendered(&mut self.fonts);
            profile.step("dock");
        }
        self.shell.ensure_switcher_rendered(&mut self.fonts);
        // Пароль и блокировка забирают экран: кольцо не остаётся поверх
        if self.shell.ring_shown().is_some() && (self.auth.is_open() || self.lock.active) {
            self.close_ring();
            self.shell.ring_fading = None;
        }
        self.shell.ensure_ring_rendered(&mut self.fonts);
        self.shell.ensure_ghost_rendered(&mut self.fonts);
        profile.step("switcher/ghost");
        if self.shell.launchpad.is_some() || self.shell.scratch_backdrop {
            self.shell.ensure_launchpad_bg();
        }
        if let Some(lp) = self.shell.launchpad.as_mut() {
            lp.ensure_rendered(
                &mut self.fonts,
                self.shell.raster.as_ref(),
                &self.app_registry,
            );
        }
        profile.step("launchpad");
        if self.shell.has_visible_overlay() {
            self.shell.ensure_overlay_rendered(
                &mut self.fonts,
                &self.app_registry,
                &self.active_layout_name,
            );
        }

        self.auth.ensure_rendered(&mut self.fonts);
        self.ensure_screencast_hud_rendered();
        profile.step("overlay");
        let needs_builtin_ctx = self
            .windows
            .iter()
            .any(|w| w.is_visible() && w.is_builtin() && w.dirty);
        if needs_builtin_ctx {
            let visible_count = self.windows.iter().filter(|w| w.is_visible()).count();
            let ctx = BuiltinContext {
                settings: &self.system_settings,
                first_run: &self.first_run,
                shortcuts_guide: &self.shortcuts_guide,
                settings_context: crate::system_settings::Context {
                    power: self.power.preferences,
                    power_ready: self.power.ready,
                    system: self.system_preferences.clone(),
                    pointer: self.pointer_config.clone(),
                    pointer_managed: self.pointer_managed,
                    keyboard: &self.keyboard_config,
                    active: self.active_layout_index,
                    animations: self.animations.enabled(),
                    dock_zoom: self.shell.dock_zoom_enabled,
                    restore_session: self.restore_session,
                    battery: self.shell.battery,
                    clipboard_history: self.clip_history.enabled,
                    scale: self.scale_factor,
                    xwayland_hidpi: self.xwayland_hidpi,
                    display_name: &self.display_name,
                    monitors: self.display_previews(),
                    virtual_displays: self.virtual_displays.is_some(),
                    modes: &self.display_modes,
                    current: crate::system_settings::Mode {
                        width: self.phys_w,
                        height: self.phys_h,
                        refresh: self.refresh_mhz,
                    },
                    direct: self.backend.is_drm(),
                    wallpaper: self.shell.theme,
                    wallpaper_image: self.shell.wallpaper_image.as_ref(),
                    wallpaper_prefs: self.shell.wallpaper_prefs,
                    wallpaper_preview: self.shell.wallpaper_preview.clone(),
                    dnd: self.shell.dnd_active(),
                    dnd_schedule: self.shell.dnd_schedule,
                    notify_sounds: self.shell.notify_sounds,
                    dnd_urgent: self.shell.dnd_urgent,
                    sounds: self.sound_preferences,
                    audio: self.shell.cc.audio.clone(),
                    wifi: self.shell.cc.wifi.clone(),
                    bluetooth: self.shell.cc.bluetooth.clone(),
                    hot_corners: self.hot_corners.actions,
                    night: self.night.prefs,
                    night_active: self.night.active(),
                    notify_apps: &self.shell.notify_apps,
                    screen_capture_policy: self.screen_capture_policy,
                    screen_capture_cursor: self.screen_capture_cursor,
                    screen_capture_apps: &self.screen_capture_apps,
                    sticky_keys: self.sticky_keys,
                },
                notes_text: &self.notes_buffer,
                rss_mb: self.shell.last_rss_mb,
                window_count: visible_count,
                wayland_socket: &self.wayland_socket_name,
                active_layout: &self.active_layout_name,
                input_shortcut: self.keyboard_config.switch().label(),
                scale_factor: ui_scale(),
                show_about: self.show_about,
            };
            for win in &mut self.windows {
                if win.is_visible() {
                    if win.app_id == "builtin.settings" {
                        if win.dirty {
                            let ticket = std::sync::Arc::new(());
                            let job = crate::system_settings::FrameJob::new(
                                std::sync::Arc::downgrade(&ticket),
                                &self.system_settings,
                                &ctx.settings_context,
                                win,
                            );
                            if self.shell.raster.as_ref().is_some_and(|worker| {
                                worker.submit(crate::raster::Job::Settings(job))
                            }) {
                                win.settings_ticket = Some(ticket);
                                win.dirty = false;
                            }
                        }
                        continue;
                    }
                    let focused = win.activated;
                    win.ensure_rendered(&mut self.fonts, focused, &ctx);
                }
            }
        } else {
            for win in &mut self.windows {
                if win.is_visible() && win.app_id != "builtin.settings" {
                    let focused = win.activated;
                    win.ensure_rendered_opt(&mut self.fonts, focused, None);
                }
            }
        }
        profile.step("windows");
    }

    pub fn render_if_needed(&mut self) {
        // One frame in flight at a time: the next one is rendered when the previous one
        // reached the screen (host frame event / DRM vblank), so a burst of input or commits
        // never blocks the loop while a client frame is waiting. In DRM this holds per head.
        if self.power.blanked && self.backend.is_drm() {
            return;
        }
        let lock = self.lock.active;
        let mut wait_until = None;
        if let crate::backend::Backend::Drm(d) = &mut self.backend {
            if !d.active {
                // Switched to another VT: render again once the session comes back
                return;
            }
            if self.needs_redraw {
                for h in &mut d.heads {
                    h.dirty = true;
                }
            }
            // Under the lock every free head renders at once: none may keep the desktop
            if lock {
                for h in &mut d.heads {
                    h.render_at = None;
                }
            }
            let now = Instant::now();
            let waiting = d.heads.iter().filter(|h| h.dirty && !h.pending);
            if !waiting
                .clone()
                .any(|h| h.render_at.is_none_or(|t| now >= t))
            {
                wait_until = waiting.filter_map(|h| h.render_at).min();
                if wait_until.is_none() {
                    return;
                }
            }
        } else if !self.needs_redraw || self.frame_pending {
            return;
        }
        if let Some(at) = wait_until {
            self.arm_render_deadline(at);
            return;
        }
        self.refresh_output_membership();
        self.needs_redraw = false;
        self.animations.super_held = self.keyboard.modifier_state().logo;
        let t_cpu = Instant::now();
        let shelf_anim = if !self.lock.active {
            self.drop_shelf.advance(t_cpu, self.animations.enabled())
        } else {
            false
        };
        self.shell.release_closed_launchpad();
        self.update_cpu_buffers();
        if self.shell.emoji.incomplete {
            // Emoji are decoded a few per frame: the rest come with the next ones
            self.shell.overlay_dirty = true;
            self.needs_redraw = true;
        }
        // The wallpaper is the lock screen's background too
        self.shell.upload_wallpaper(self.backend.renderer());
        self.shell.upload_dock_icons(self.backend.renderer());
        if !self.lock.active {
            self.shell
                .desktop
                .ensure_layout((self.shell.screen_w, self.shell.screen_h));
            self.shell
                .desktop
                .request_tiles(self.shell.raster.as_ref(), &self.app_registry);
            if self.shell.desktop.upload(self.backend.renderer()) {
                if let Some(worker) = self.shell.raster.as_ref() {
                    worker.submit(crate::raster::Job::Reclaim);
                }
            }
            self.needs_redraw = self
                .animations
                .advance(&self.windows, &self.shell, Instant::now())
                || self.auth.animating()
                || shelf_anim;
            self.finish_mission();
            self.finish_ring();
            self.advance_bounce();
            if self.activation_deferred && !self.animations.scratch_moving() {
                self.refresh_focus();
            }
        }
        if self.lock.splash.active && self.lock.splash.advance(Instant::now()) {
            self.needs_redraw = true;
        }
        let cpu_time = t_cpu.elapsed();
        let t_gpu = Instant::now();

        let presented = if self.backend.is_drm() {
            self.render_drm()
        } else {
            self.render_winit()
        };

        self.sync_window_visibility_states();
        self.shell.reclaim_after_frame();
        // Screen cast: the heads that changed (nested shows one view: any frame counts)
        if presented.is_some() && !self.casts.is_empty() {
            let heads = std::mem::take(&mut self.frame_heads);
            self.cast_after_render(self.backend.is_drm().then_some(&heads[..]));
            self.frame_heads = heads;
        }
        let gpu_time = t_gpu.elapsed();
        self.slow_steps.note(
            cpu_time + gpu_time,
            format_args!(
                "кадр (CPU-буферы {:.1} мс, сцена и GL {:.1} мс)",
                cpu_time.as_secs_f64() * 1e3,
                gpu_time.as_secs_f64() * 1e3
            ),
        );
        // Recent worst cost, decaying: how early the next DRM frame has to start
        self.frame_cost = (cpu_time + gpu_time).max(self.frame_cost.mul_f64(0.95));
        let swap_time = match presented {
            Some(swap) => {
                if self.lock.active && !self.backend.is_drm() {
                    self.lock.protected_frame = true;
                }
                self.mark_frame_in_flight();
                // Clients start their next frame while ours is being presented; in DRM only
                // those of the heads that queued one (each keeps its own rate)
                let heads = std::mem::take(&mut self.frame_heads);
                self.send_frame_callbacks_on(self.backend.is_drm().then_some(&heads[..]));
                self.frame_heads = heads;
                if !self.idle_heads.is_empty() {
                    self.schedule_idle_frame_callbacks(Some(self.idle_heads.clone()));
                }
                Some(swap)
            }
            None => {
                if self.lock.active && !self.lock.display_protected {
                    if let crate::backend::Backend::Drm(d) = &mut self.backend {
                        if let Err(e) = d.clear_all() {
                            tracing::error!("Не удалось скрыть вывод при ошибке блокировки: {e}");
                        }
                    }
                }
                if self.lock.active && self.lock.protected_frame && !self.backend.is_drm() {
                    self.lock_presented();
                }
                if self.lock.active
                    && matches!(&self.backend,crate::backend::Backend::Drm(d) if !d.heads.is_empty()&&d.heads.iter().all(|h|h.protected))
                {
                    self.lock.protected_frame = true;
                    self.lock_presented();
                }
                let heads = (self.backend.is_drm() && !self.idle_heads.is_empty())
                    .then(|| self.idle_heads.clone());
                self.schedule_idle_frame_callbacks(heads);
                None
            }
        };
        if let Some(stats) = self.frame_stats.as_mut() {
            stats.record_animation(self.needs_redraw, cpu_time, gpu_time);
            stats.record(cpu_time, gpu_time, swap_time);
        }
    }

    /// Nested: render into the host window; returns the swap duration if a frame was submitted
    fn render_winit(&mut self) -> Option<Duration> {
        let view = self
            .monitors
            .iter()
            .find(|m| self.preview_monitor.as_ref() == Some(&m.info.name))
            .or_else(|| self.primary_monitor())
            .map(|m| m.info.clone())?;

        let draw_pointer =
            self.larvis_desktop && !self.larvis_manual_input && !self.pointer_locked();
        let scale = self.scale_factor;
        let now = Instant::now();
        let splash_opaque = self.lock.splash.is_opaque(now);
        if !self.power.blanked && !splash_opaque && !self.lock.active {
            let backend = &mut self.backend;
            prepare_glass(
                self.glass.as_mut(),
                || backend.renderer(),
                &view.name,
                view.rect,
                scale,
                &self.shell,
                &self.windows,
                self.rounded_program.as_ref(),
                &self.animations,
                &self.banner,
                &self.audio_hud,
                &self.screencast,
                &self.drop_shelf,
            );
        }
        let crate::backend::Backend::Winit(backend) = &mut self.backend else {
            return None;
        };
        let host = backend.window_size();
        let size = (host.w, host.h);
        let virtual_viewport = self
            .virtual_displays
            .is_some()
            .then(|| crate::monitors::virtual_viewport(view.rect, size));
        let oriented = view.rotation.size((view.mode.width, view.mode.height));
        let output = self
            .monitors
            .iter()
            .find(|m| m.info.name == view.name)
            .map(|m| m.output.clone());
        let mut feedback = None;
        // Smithay's target bind resizes the native window but leaves EGL surfaceless.
        // Keep the handle only until submit (which may recreate the EGLSurface).
        let surface = backend.egl_surface().get_surface_handle();
        let damage = {
            let (renderer, mut framebuffer) = match backend.bind() {
                Ok(b) => b,
                Err(err) => {
                    tracing::warn!("Не удалось привязать буфер вывода: {err:?}");
                    return None;
                }
            };
            let display = renderer.egl_context().display().get_display_handle();
            // SAFETY: the backend/context live on this event-loop thread. bind() has
            // applied native resize, and no swap can replace the surface in this scope.
            let current = unsafe {
                smithay::backend::egl::ffi::egl::MakeCurrent(
                    display.handle,
                    surface,
                    surface,
                    renderer.egl_context().get_context_handle(),
                ) == smithay::backend::egl::ffi::egl::TRUE
            };
            if !current {
                tracing::warn!("Не удалось сделать поверхность вывода EGL текущей");
                return None;
            }
            if !self.swap_interval_disabled {
                self.swap_interval_disabled = unsafe {
                    smithay::backend::egl::ffi::egl::SwapInterval(display.handle, 0)
                        == smithay::backend::egl::ffi::egl::TRUE
                };
            }
            // Texture import/readback can unbind the output between frames. Mesa's
            // BUFFER_AGE_EXT query requires the output to be current, even after bind().
            let mut age = 0;
            if renderer.egl_context().display().supports_damage() {
                unsafe {
                    if smithay::backend::egl::ffi::egl::QuerySurface(
                        display.handle,
                        surface,
                        smithay::backend::egl::ffi::egl::BUFFER_AGE_EXT as i32,
                        &mut age,
                    ) != smithay::backend::egl::ffi::egl::TRUE
                    {
                        age = 0;
                    }
                }
            }
            let pointer = (self.pointer_location.x, self.pointer_location.y);
            let mut drawn = Vec::new();
            let elements = if self.power.blanked || splash_opaque {
                Vec::new()
            } else if self.lock.active {
                self.lock.monitor_elements(
                    renderer,
                    scale,
                    &view,
                    self.shell
                        .wallpaper_texture
                        .as_ref()
                        .map(|t| (t, self.shell.wallpaper_texture_size)),
                )
            } else {
                let head_name = view.name.as_str();
                let screen = (self.shell.screen_w, self.shell.screen_h);
                let mut elements = if view.primary {
                    self.auth.elements(renderer, scale, screen, oriented)
                } else {
                    Vec::new()
                };
                if view.primary {
                    elements.extend(self.banner.elements(
                        renderer,
                        scale,
                        screen,
                        self.glass.as_mut().map(|g| (g, head_name)),
                    ));
                    elements.extend(self.audio_hud.elements(
                        renderer,
                        scale,
                        screen,
                        self.glass.as_mut().map(|g| (g, head_name)),
                    ));
                }
                if draw_pointer {
                    elements.extend(cursor_elements(renderer, &mut self.cursor, pointer, scale));
                }
                elements.extend(crate::screenshot::overlay(
                    renderer,
                    self.screenshot_select.as_ref(),
                    pointer,
                    scale,
                    oriented,
                ));
                elements.extend(crate::screencast::overlay(
                    renderer,
                    &self.screencast,
                    scale,
                    oriented,
                    self.glass.as_mut().map(|g| (g, head_name)),
                ));
                drag_overlay(&mut elements, renderer, &self.shell, pointer, scale);
                elements.extend(build_scene(
                    renderer,
                    &self.shell,
                    &self.windows,
                    scale,
                    pointer,
                    self.rounded_program.as_ref(),
                    &self.animations,
                    view.rect,
                    &mut drawn,
                    &self.drop_shelf,
                    self.glass.as_mut().map(|g| (g, head_name)),
                ));
                elements
            };
            // Nested shows one view at a time
            self.shown_windows = vec![(view.name.clone(), drawn.clone())];
            let mut elements = if self.lock.active {
                output_elements(
                    elements,
                    crate::monitors::Rect {
                        x: 0,
                        y: 0,
                        ..view.rect
                    },
                    scale,
                )
            } else {
                output_elements(elements, view.rect, scale)
            };
            if !self.power.blanked && self.lock.splash.active {
                let mut sp = output_elements(
                    self.lock
                        .splash
                        .elements(renderer, scale, (view.rect.w, view.rect.h), now),
                    crate::monitors::Rect {
                        x: 0,
                        y: 0,
                        ..view.rect
                    },
                    scale,
                );
                sp.extend(elements);
                elements = sp;
            }
            if let Some((viewport, fit_scale)) = virtual_viewport {
                let crop = smithay::utils::Rectangle::new(
                    (viewport.x, viewport.y).into(),
                    (viewport.w, viewport.h).into(),
                );
                elements = elements
                    .into_iter()
                    .filter_map(|element| {
                        let OutputElement::View(element) = element else {
                            return None;
                        };
                        let resized = RescaleRenderElement::from_element(
                            element,
                            (0, 0).into(),
                            fit_scale / scale,
                        );
                        let moved = RelocateRenderElement::from_element(
                            resized,
                            (viewport.x, viewport.y),
                            Relocate::Relative,
                        );
                        CropRenderElement::from_element(moved, 1.0, crop)
                            .map(OutputElement::Virtual)
                    })
                    .collect();
            }
            let clear = if virtual_viewport.is_some()
                || self.power.blanked
                || self.lock.active
                || self.lock.splash.active
            {
                Color32F::new(0.0, 0.0, 0.0, 1.0)
            } else {
                CLEAR_COLOR
            };
            if let Some(path) = self.screenshot_request.take() {
                save_screenshot(renderer, &elements, size, clear, &path);
                // Repaint the window after the screenshot switched EGL draw targets.
                age = 0;
            }
            match self.damage_tracker.render_output(
                renderer,
                &mut framebuffer,
                age.max(0) as usize,
                &elements,
                clear,
            ) {
                Ok(res) => {
                    if res.damage.is_some_and(|d| !d.is_empty()) {
                        feedback = output.as_ref().map(|o| {
                            take_presentation_feedback(o, &self.windows, &drawn, &res.states)
                        });
                    }
                    res.damage.cloned()
                }
                Err(err) => {
                    tracing::warn!("Ошибка рендера: {err:?}");
                    None
                }
            }
        };
        match damage {
            Some(damage) if !damage.is_empty() => {
                let t_swap = Instant::now();
                if let Err(err) = backend.submit(Some(&damage)) {
                    tracing::warn!("Ошибка submit: {err:?}");
                    return None;
                }
                backend.window().request_redraw();
                // The host's vblank is unknown here: the frame counts as shown at submit
                if let Some(mut feedback) = feedback {
                    let refresh = refresh_period(self.refresh_mhz).map_or(
                        smithay::wayland::presentation::Refresh::Unknown,
                        smithay::wayland::presentation::Refresh::fixed,
                    );
                    let now = smithay::utils::Clock::<smithay::utils::Monotonic>::new().now();
                    feedback.presented(now, refresh, 0, smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind::empty());
                }
                Some(t_swap.elapsed())
            }
            _ => None,
        }
    }

    /// Direct DRM: compose (or scan out directly) and queue the frame for the next vblank
    fn render_drm(&mut self) -> Option<Duration> {
        let pointer_locked = self.pointer_locked();
        use smithay::backend::drm::compositor::{FrameFlags, PrimaryPlaneElement};
        let crate::backend::Backend::Drm(d) = &mut self.backend else {
            return None;
        };
        let scale = self.scale_factor;
        let pointer = (self.pointer_location.x, self.pointer_location.y);
        let vrr_policy: u8 = *{
            static POLICY: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
            POLICY.get_or_init(|| match std::env::var("FEATHER_VRR").as_deref() {
                Ok("0" | "off" | "false") => 0,
                Ok("1" | "always" | "true") => 2,
                _ => 1, // auto: enable VRR for fullscreen windows
            })
        };
        let t = Instant::now();
        let mut submitted = false;
        let mut direct_scanouts = 0u32;
        self.shown_windows
            .retain(|(n, _)| d.heads.iter().any(|h| h.name == *n));
        if let Some(g) = self.glass.as_mut() {
            g.retain_heads(|name| d.heads.iter().any(|h| h.name == name));
        }
        self.frame_heads.clear();
        self.idle_heads.clear();
        let start = Instant::now();
        for head in &mut d.heads {
            if head.pending || !head.dirty || head.render_at.is_some_and(|at| start < at) {
                continue;
            }
            head.dirty = false;
            head.render_at = None;
            let Some(m) = self.monitors.iter().find(|m| m.info.name == head.name) else {
                continue;
            };
            let info = &m.info;
            let now = Instant::now();
            let splash_opaque = self.lock.splash.is_opaque(now);
            let fullscreen_on_head = !self.lock.active
                && !self.lock.splash.active
                && !self.shell.has_visible_overlay()
                && !self.drop_shelf.is_visible()
                && self.shell.launchpad.is_none()
                && top_window_on(&self.windows, info.rect)
                    .is_some_and(|w| w.fullscreen && self.animations.window(w).identity());
            let want_vrr = match vrr_policy {
                0 => false,
                2 => !self.lock.active && !self.lock.splash.active,
                _ => fullscreen_on_head,
            };
            head.set_vrr(want_vrr);
            let mut drawn = Vec::new();
            let mut elements = if splash_opaque {
                Vec::new()
            } else if self.lock.active {
                let mut e = cursor_elements(
                    &mut d.renderer,
                    &mut self.cursor,
                    (
                        pointer.0 - info.rect.x as f64,
                        pointer.1 - info.rect.y as f64,
                    ),
                    scale,
                );
                e.extend(
                    self.lock.monitor_elements(
                        &mut d.renderer,
                        scale,
                        info,
                        self.shell
                            .wallpaper_texture
                            .as_ref()
                            .map(|t| (t, self.shell.wallpaper_texture_size)),
                    ),
                );
                output_elements(
                    e,
                    crate::monitors::Rect {
                        x: 0,
                        y: 0,
                        ..info.rect
                    },
                    scale,
                )
            } else {
                let d_renderer = &mut d.renderer;
                prepare_glass(
                    self.glass.as_mut(),
                    || d_renderer,
                    &head.name,
                    info.rect,
                    scale,
                    &self.shell,
                    &self.windows,
                    self.rounded_program.as_ref(),
                    &self.animations,
                    &self.banner,
                    &self.audio_hud,
                    &self.screencast,
                    &self.drop_shelf,
                );
                let head_name = head.name.as_str();
                let screen = (self.shell.screen_w, self.shell.screen_h);
                let oriented = head.rotation.size(head.size);
                let mut e = if pointer_locked {
                    Vec::new()
                } else {
                    cursor_elements(&mut d.renderer, &mut self.cursor, pointer, scale)
                };
                if info.primary {
                    e.extend(self.auth.elements(&mut d.renderer, scale, screen, oriented));
                    e.extend(self.banner.elements(
                        &mut d.renderer,
                        scale,
                        screen,
                        self.glass.as_mut().map(|g| (g, head_name)),
                    ));
                    e.extend(self.audio_hud.elements(
                        &mut d.renderer,
                        scale,
                        screen,
                        self.glass.as_mut().map(|g| (g, head_name)),
                    ));
                    e.extend(crate::screenshot::overlay(
                        &mut d.renderer,
                        self.screenshot_select.as_ref(),
                        pointer,
                        scale,
                        oriented,
                    ));
                    e.extend(crate::screencast::overlay(
                        &mut d.renderer,
                        &self.screencast,
                        scale,
                        oriented,
                        self.glass.as_mut().map(|g| (g, head_name)),
                    ));
                }
                drag_overlay(&mut e, &mut d.renderer, &self.shell, pointer, scale);
                e.extend(build_scene(
                    &mut d.renderer,
                    &self.shell,
                    &self.windows,
                    scale,
                    pointer,
                    self.rounded_program.as_ref(),
                    &self.animations,
                    info.rect,
                    &mut drawn,
                    &self.drop_shelf,
                    self.glass.as_mut().map(|g| (g, head_name)),
                ));
                output_elements(e, info.rect, scale)
            };
            // A head still waiting for its vblank keeps the windows of its last frame
            match self.shown_windows.iter_mut().find(|(n, _)| *n == head.name) {
                Some((_, ids)) => *ids = drawn.clone(),
                None => self.shown_windows.push((head.name.clone(), drawn.clone())),
            }
            if self.lock.splash.active {
                let mut sp = output_elements(
                    self.lock.splash.elements(
                        &mut d.renderer,
                        scale,
                        (info.rect.w, info.rect.h),
                        now,
                    ),
                    crate::monitors::Rect {
                        x: 0,
                        y: 0,
                        ..info.rect
                    },
                    scale,
                );
                sp.extend(elements);
                elements = sp;
            }
            let clear_color = if self.lock.active || self.lock.splash.active {
                Color32F::new(0.0, 0.0, 0.0, 1.0)
            } else {
                CLEAR_COLOR
            };
            let sec_gpu = (head.device != d.device)
                .then(|| {
                    d.extra
                        .iter_mut()
                        .find(|g| g.device == head.device && g.renderer.is_some())
                })
                .flatten();
            let rendered = if let Some(sec) = sec_gpu {
                match crate::drm_backend::render_secondary_head(
                    head,
                    &mut d.renderer,
                    &d.gbm,
                    sec,
                    &elements,
                    clear_color,
                ) {
                    Ok(crate::drm_backend::SecondaryRenderResult::Rendered { states }) => {
                        Some((states, false))
                    }
                    Ok(crate::drm_backend::SecondaryRenderResult::Empty) => {
                        self.idle_heads.push(head.name.clone());
                        None
                    }
                    Err(e) => {
                        tracing::warn!("DRM {} render: {e}", head.name);
                        None
                    }
                }
            } else {
                let mut flags = FrameFlags::empty();
                if head.rotation == crate::monitors::Rotation::Normal {
                    flags = FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY;
                    if head.vrr_enabled {
                        flags |= FrameFlags::SKIP_CURSOR_ONLY_UPDATES;
                    }
                }
                match head
                    .output
                    .render_frame(&mut d.renderer, &elements, clear_color, flags)
                {
                    Ok(r) if !r.is_empty => {
                        if r.needs_sync() {
                            if let PrimaryPlaneElement::Swapchain(e) = &r.primary_element {
                                let _ = e.sync.wait();
                            }
                        }
                        let scanned_out =
                            matches!(r.primary_element, PrimaryPlaneElement::Element(_));
                        Some((r.states, scanned_out))
                    }
                    // Nothing changed here: its clients get their callbacks from the idle timer
                    Ok(_) => {
                        self.idle_heads.push(head.name.clone());
                        None
                    }
                    Err(e) => {
                        tracing::warn!("DRM {} render: {e:?}", head.name);
                        None
                    }
                }
            };
            if let Some((states, scanned_out)) = rendered {
                // Answered with the flip's own timestamp in `on_drm_vblank`
                let feedback =
                    take_presentation_feedback(&m.output, &self.windows, &drawn, &states);
                match head.output.queue_frame(Some(feedback)) {
                    Ok(()) => {
                        head.pending = true;
                        self.frame_heads.push(head.name.clone());
                        head.queued_protected = self.lock.active;
                        submitted = true;
                        if scanned_out {
                            direct_scanouts += 1;
                        }
                    }
                    Err(e) => tracing::warn!("DRM {} queue: {e:?}", head.name),
                }
            }
        }
        // A failed lock frame must never leave the previous desktop on any connector.
        if self.lock.active && d.heads.iter().any(|h| !h.pending && !h.protected) {
            match d.clear_all() {
                Ok(()) => {
                    submitted = false;
                    self.lock.protected_frame = true;
                }
                Err(e) => tracing::error!("Не удалось защитить все дисплеи: {e}"),
            }
        }
        if direct_scanouts > 0 {
            if let Some(stats) = self.frame_stats.as_mut() {
                stats.direct_scanouts += direct_scanouts;
            }
        }
        // A head that is still before its deadline renders when the timer wakes the loop
        let next = d
            .heads
            .iter()
            .filter(|h| h.dirty && !h.pending)
            .filter_map(|h| h.render_at)
            .min();
        if let Some(at) = next {
            self.arm_render_deadline(at);
        }
        submitted.then(|| t.elapsed())
    }

    /// Кадр монитора для демонстрации экрана: сцена во внеэкранную текстуру и асинхронное
    /// чтение в PBO. Под блокировкой — экран блокировки, рабочий стол не попадает в поток.
    pub(crate) fn render_cast_frame(
        &mut self,
        monitor: &str,
        cursor: bool,
        target: &mut Option<(
            smithay::backend::renderer::gles::GlesTexture,
            smithay::backend::renderer::damage::OutputDamageTracker,
            (i32, i32),
        )>,
    ) -> Option<smithay::backend::renderer::gles::GlesMapping> {
        use smithay::backend::{
            allocator::Fourcc,
            renderer::{damage::OutputDamageTracker, Bind, ExportMem, Offscreen},
        };
        let info = self
            .monitors
            .iter()
            .find(|m| m.info.name == monitor)?
            .info
            .clone();
        let scale = self.scale_factor;
        let size = (
            (info.rect.w as f64 * scale).round() as i32,
            (info.rect.h as f64 * scale).round() as i32,
        );
        let pointer = (self.pointer_location.x, self.pointer_location.y);
        let draw_cursor = cursor && !self.pointer_locked();
        let blank = self.power.blanked || self.lock.splash.is_opaque(Instant::now());
        if !blank && !self.lock.active {
            let backend = &mut self.backend;
            prepare_glass(
                self.glass.as_mut(),
                || backend.renderer(),
                &info.name,
                info.rect,
                scale,
                &self.shell,
                &self.windows,
                self.rounded_program.as_ref(),
                &self.animations,
                &self.banner,
                &self.audio_hud,
                &self.screencast,
                &self.drop_shelf,
            );
        }
        let renderer = self.backend.renderer();
        let elements = if blank {
            Vec::new()
        } else if self.lock.active {
            let wallpaper = self
                .shell
                .wallpaper_texture
                .as_ref()
                .map(|t| (t, self.shell.wallpaper_texture_size));
            output_elements(
                self.lock
                    .monitor_elements(renderer, scale, &info, wallpaper),
                crate::monitors::Rect {
                    x: 0,
                    y: 0,
                    ..info.rect
                },
                scale,
            )
        } else {
            let head_name = info.name.as_str();
            let mut e = if draw_cursor {
                cursor_elements(renderer, &mut self.cursor, pointer, scale)
            } else {
                Vec::new()
            };
            if info.primary {
                let screen = (self.shell.screen_w, self.shell.screen_h);
                e.extend(self.auth.elements(
                    renderer,
                    scale,
                    screen,
                    info.rotation.size((info.mode.width, info.mode.height)),
                ));
                e.extend(self.banner.elements(
                    renderer,
                    scale,
                    screen,
                    self.glass.as_mut().map(|g| (g, head_name)),
                ));
                e.extend(self.audio_hud.elements(
                    renderer,
                    scale,
                    screen,
                    self.glass.as_mut().map(|g| (g, head_name)),
                ));
            }
            drag_overlay(&mut e, renderer, &self.shell, pointer, scale);
            e.extend(build_scene(
                renderer,
                &self.shell,
                &self.windows,
                scale,
                pointer,
                self.rounded_program.as_ref(),
                &self.animations,
                info.rect,
                &mut Vec::new(),
                &self.drop_shelf,
                self.glass.as_mut().map(|g| (g, head_name)),
            ));
            output_elements(e, info.rect, scale)
        };
        let fresh = target.as_ref().is_none_or(|(_, _, s)| *s != size);
        if fresh {
            *target = renderer
                .create_buffer(Fourcc::Abgr8888, size.into())
                .ok()
                .map(|t| {
                    (
                        t,
                        OutputDamageTracker::new(size, 1.0, smithay::utils::Transform::Normal),
                        size,
                    )
                });
        }
        let (texture, tracker, _) = target.as_mut()?;
        let mut fb = renderer.bind(texture).ok()?;
        let clear = if blank || self.lock.active {
            Color32F::new(0.0, 0.0, 0.0, 1.0)
        } else {
            CLEAR_COLOR
        };
        let age = if fresh { 0 } else { 1 };
        tracker
            .render_output(renderer, &mut fb, age, &elements, clear)
            .ok()?;
        let rect = smithay::utils::Rectangle::<i32, smithay::utils::Buffer>::from_size(size.into());
        renderer.copy_framebuffer(&fb, rect, Fourcc::Abgr8888).ok()
    }

    fn mark_frame_in_flight(&mut self) {
        self.frame_pending = true;
        self.frame_seq = self.frame_seq.wrapping_add(1);
        if self.backend.is_drm() {
            // DRM always delivers a vblank event for a queued frame
            return;
        }
        let seq = self.frame_seq;
        let _ = self.loop_handle.insert_source(
            Timer::from_duration(HOST_FRAME_TIMEOUT),
            move |_, _, state| {
                if state.frame_pending && state.frame_seq == seq {
                    state.frame_pending = false;
                }
                TimeoutAction::Drop
            },
        );
    }

    /// The host compositor presented our last frame: the next one may be rendered
    pub fn on_host_frame(&mut self) {
        self.lock_presented();
        self.frame_pending = false;
    }

    pub fn send_frame_callbacks(&mut self) {
        self.send_frame_callbacks_on(None);
    }

    /// The vblank to wait for: the loop wakes when the earliest waiting head is due
    fn arm_render_deadline(&mut self, at: Instant) {
        if self.render_deadline_armed.is_some_and(|armed| armed <= at) {
            return;
        }
        self.render_deadline_armed = Some(at);
        let res = self
            .loop_handle
            .insert_source(Timer::from_deadline(at), |_, _, state| {
                // The idle callback after this dispatch renders the due heads
                state.render_deadline_armed = None;
                TimeoutAction::Drop
            });
        if res.is_err() {
            self.render_deadline_armed = None;
        }
    }

    /// Frame callbacks of the windows shown on `heads` (all outputs with None)
    pub fn send_frame_callbacks_on(&mut self, heads: Option<&[String]>) {
        let time = self.start_time.elapsed().as_millis() as u32;
        if self.lock.active {
            for (_, s) in &self.lock.extra_surfaces {
                send_frames_surface_tree(s.wl_surface(), time);
            }
            return;
        }
        if let smithay::input::pointer::CursorImageStatus::Surface(ref s) = self.cursor.status {
            send_frames_surface_tree(s, time);
        }
        for item in &self.shell.layers {
            send_frames_surface_tree(&item.surface, time);
            for (popup, _) in PopupManager::popups_for_surface(&item.surface) {
                send_frames_surface_tree(popup.wl_surface(), time);
            }
        }
        let mut hidden_waiting = false;
        for win in &self.windows {
            if self.window_shown_on(win, heads) {
                send_window_frames(win, time);
            } else if self.window_shown(win) {
                // Shown on another head: its own frame (or idle timer) answers it
            } else if !hidden_waiting {
                hidden_waiting = window_waits_for_frame(win);
            }
        }
        if hidden_waiting {
            self.schedule_hidden_frame_callbacks();
        }
    }

    /// Drawn in the last frame of some output. A window without its first buffer is not
    /// drawn yet, but it must not wait a second for the frame it may need to map.
    pub(crate) fn window_shown(&self, win: &ManagedWindow) -> bool {
        self.window_shown_on(win, None)
    }

    fn window_shown_on(&self, win: &ManagedWindow, heads: Option<&[String]>) -> bool {
        !win.mapped
            || self
                .shown_windows
                .iter()
                .filter(|(name, _)| heads.is_none_or(|h| h.contains(name)))
                .any(|(_, ids)| ids.contains(&win.id))
    }

    /// Minimized, on another desktop or under a fullscreen window: the client gets its frame
    /// callbacks once a second instead of at the refresh rate, so it stops rendering what
    /// nobody sees but never stalls. The timer is armed only while such a callback waits.
    pub(crate) fn schedule_hidden_frame_callbacks(&mut self) {
        if self.hidden_frame_timer_armed {
            return;
        }
        self.hidden_frame_timer_armed = true;
        let res = self.loop_handle.insert_source(
            Timer::from_duration(HIDDEN_FRAME_INTERVAL),
            |_, _, state| {
                state.hidden_frame_timer_armed = false;
                state.send_hidden_frame_callbacks();
                TimeoutAction::Drop
            },
        );
        if res.is_err() {
            self.hidden_frame_timer_armed = false;
            self.send_hidden_frame_callbacks();
        }
    }

    fn send_hidden_frame_callbacks(&mut self) {
        if self.lock.active {
            return;
        }
        let time = self.start_time.elapsed().as_millis() as u32;
        for win in self.windows.iter().filter(|w| !self.window_shown(w)) {
            send_window_frames(win, time);
        }
    }

    /// A frame without damage does not block on vsync. Answering frame callbacks right away
    /// would let a client that commits without changes spin us at 100% CPU, so delay them.
    /// `heads`: only the windows of these DRM heads (their frame was empty); None: all.
    fn schedule_idle_frame_callbacks(&mut self, heads: Option<Vec<String>>) {
        let pending = self.idle_frame_heads.take();
        self.idle_frame_heads = match (self.idle_frame_timer_armed, pending, heads) {
            (false, _, heads) => heads,
            (true, Some(mut armed), Some(more)) => {
                armed.extend(more);
                Some(armed)
            }
            _ => None,
        };
        if self.idle_frame_timer_armed {
            return;
        }
        self.idle_frame_timer_armed = true;
        let res = self.loop_handle.insert_source(
            Timer::from_duration(IDLE_FRAME_INTERVAL),
            |_, _, state| {
                state.idle_frame_timer_armed = false;
                let heads = state.idle_frame_heads.take();
                state.send_frame_callbacks_on(heads.as_deref());
                TimeoutAction::Drop
            },
        );
        if res.is_err() {
            self.idle_frame_timer_armed = false;
            let heads = self.idle_frame_heads.take();
            self.send_frame_callbacks_on(heads.as_deref());
        }
    }

    pub(crate) fn primary_monitor_rect(&self) -> crate::monitors::Rect {
        self.primary_monitor()
            .map(|m| m.info.rect)
            .unwrap_or_else(|| self.monitor_at(0.0, 0.0))
    }

    /// True when the menu bar on the primary monitor is shown in the scene.
    pub(crate) fn topbar_interactive(&self) -> bool {
        if self.shell.topbar_hidden || self.shell.launchpad.is_some() || self.shell.scratch_open {
            return false;
        }
        !top_window_on(&self.windows, self.primary_monitor_rect())
            .is_some_and(|w| w.fullscreen && !w.larvis)
    }

    /// True when the Dock on the primary monitor is part of the scene (`dock_origin()`
    /// handles the auto-hide slide separately).
    pub(crate) fn dock_interactive(&self) -> bool {
        if self.shell.scratch_open {
            return false;
        }
        if self.shell.launchpad.is_some() || self.mission_open() {
            return true;
        }
        !top_window_on(&self.windows, self.primary_monitor_rect()).is_some_and(|w| w.fullscreen)
    }

    /// True when the compositor's own shell UI (modals, menus, top bar, visible Dock) owns the
    /// pointer at `(px, py)` ahead of client windows and their outer resize bands.
    pub(crate) fn shell_takes_pointer(&self, px: f64, py: f64) -> bool {
        if self.mission.is_some()
            || self.auth.is_open()
            || (self.shell.launchpad.is_some()
                && px >= 0.0
                && px < self.shell.screen_w as f64
                && py >= 0.0
                && py < self.shell.screen_h as f64)
            || self.shell.switcher.as_ref().is_some_and(|s| s.visible)
            || self.shell.ring.is_some()
            || self.icon_drag.as_ref().is_some_and(|d| d.active)
            || self.shell.has_open_panel()
            || self.shell.toast_contains(px, py)
            || self
                .drop_shelf
                .contains(px, py, (self.shell.screen_w, self.shell.screen_h))
        {
            return true;
        }
        let primary = self.primary_monitor_rect();
        let over_bar = self.topbar_interactive()
            && px >= primary.x as f64
            && px < (primary.x + primary.w) as f64
            && py >= primary.y as f64
            && py < (primary.y + crate::theme::TOP_BAR_HEIGHT) as f64;
        let over_dock = self.dock_interactive()
            && (self.shell.dock_contains(px, py) || self.shell.dock_target_at(px, py).is_some());
        over_bar || over_dock
    }

    /// Topmost visible surface (popups first) under a logical point
    pub fn surface_under_pointer(
        &self,
        px: f64,
        py: f64,
    ) -> Option<(WlSurface, Point<f64, smithay::utils::Logical>)> {
        if self.mission.is_some() {
            return None;
        }
        if self.lock.active {
            let r = self.monitor_at(px, py);
            return self.lock_focus().and_then(|surface| {
                smithay::desktop::utils::under_from_surface_tree(
                    &surface,
                    (px, py).into(),
                    (r.x, r.y),
                    WindowSurfaceType::ALL,
                )
                .map(|(s, p)| (s, p.to_f64()))
            });
        }
        if (self.shell.launchpad.is_some()
            && px >= 0.0
            && px < self.shell.screen_w as f64
            && py >= 0.0
            && py < self.shell.screen_h as f64)
            || self.shell.switcher.as_ref().is_some_and(|s| s.visible)
            || self.shell.ring.is_some()
            || self.icon_drag.as_ref().is_some_and(|d| d.active)
        {
            // Launchpad covers all windows; while dragging an app nothing below gets the pointer
            return None;
        }
        use smithay::wayland::shell::wlr_layer::Layer;
        if !self.shell.layers.is_empty() {
            let covered =
                top_window_on(&self.windows, self.monitor_at(px, py)).is_some_and(|w| w.fullscreen);
            let front: &[Layer] = if covered {
                &[Layer::Overlay]
            } else {
                &[Layer::Overlay, Layer::Top]
            };
            if let Some(hit) = self.layer_under(front, px, py) {
                return Some(hit);
            }
        }
        if self.shell_takes_pointer(px, py) {
            return None;
        }
        let pos = Point::<f64, smithay::utils::Logical>::from((px, py));
        for win in scene_windows_front_to_back(&self.windows) {
            if !win.is_visible() || self.pip_is_ghosted(win) {
                continue;
            }
            // The backdrop of the Подложка takes the pointer from the desktop below
            if self.shell.scratch_open && win.space != crate::scratch::SCRATCH_SPACE {
                return None;
            }
            let Some(surface) = win.wl_surface() else {
                if win.contains_point(px, py) || win.resize_edges_at(px, py).is_some() {
                    return None;
                }
                continue;
            };
            let origin = win.surface_origin();
            for (popup, popup_offset) in PopupManager::popups_for_surface(surface) {
                let loc = origin + win.geo_loc + popup_offset - popup.geometry().loc;
                if let Some((surf, sub_loc)) = smithay::desktop::utils::under_from_surface_tree(
                    popup.wl_surface(),
                    // Global point: the helper subtracts `loc` itself
                    pos,
                    loc,
                    WindowSurfaceType::ALL,
                ) {
                    return Some((surf, sub_loc.to_f64()));
                }
            }
            // A top window's outer resize band takes precedence over a client
            // underneath it. Otherwise clicking its edge focuses the lower window.
            if win.resize_edges_at(px, py).is_some() {
                return None;
            }
            if win.contains_point(px, py) || win.client_shadow {
                if let Some((surf, sub_loc)) = smithay::desktop::utils::under_from_surface_tree(
                    surface,
                    pos,
                    origin,
                    WindowSurfaceType::ALL,
                ) {
                    return Some((surf, sub_loc.to_f64()));
                }
            }
            if win.contains_point(px, py) {
                return None;
            }
        }
        if self.shell.layers.is_empty() {
            return None;
        }
        self.layer_under(&[Layer::Bottom, Layer::Background], px, py)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::BuiltinWindowKind;

    #[test]
    fn top_window_on_skips_pip_and_proton_auxiliary_helper() {
        let view = crate::monitors::Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        let mut game = ManagedWindow::new_builtin(1, BuiltinWindowKind::AboutFeather, 0, 0);
        game.app_id = "steam_app_default".into();
        game.title = "World of Warcraft".into();
        game.set_fullscreen(true, 1920, 1080);

        let mut helper = ManagedWindow::new_builtin(2, BuiltinWindowKind::AboutFeather, 0, 0);
        helper.app_id = "steam_app_default".into();
        helper.title = "Окно Wayland".into();

        let mut pip = ManagedWindow::new_builtin(3, BuiltinWindowKind::QuickNotes, 1500, 700);
        pip.pip = true;

        let windows = vec![game, helper, pip];
        let top = top_window_on(&windows, view).expect("game window must be found");
        assert_eq!(top.id, 1);
        assert!(top.fullscreen);
    }

    #[test]
    fn opaque_occlusion_culls_maximized_and_tiled_but_preserves_rounded_corners() {
        use smithay::utils::{Logical, Rectangle};
        // 1. Maximized window (no rounded corners) completely occludes an identical maximized window
        let max_opaque = clip_opaque_rounded_corners(
            vec![Rectangle::<i32, Logical>::new(
                (0, 24).into(),
                (1920, 982).into(),
            )],
            0,
            24,
            1920,
            982,
            false,
        );
        let lower_max = Rectangle::<i32, Logical>::new((0, 24).into(), (1920, 982).into());
        assert!(rect_fully_occluded(lower_max, &max_opaque));

        // 2. Two side-by-side tiled halves together occlude a smaller centered window behind them
        let left = clip_opaque_rounded_corners(
            vec![Rectangle::new((0, 24).into(), (960, 982).into())],
            0,
            24,
            960,
            982,
            true,
        );
        let right = clip_opaque_rounded_corners(
            vec![Rectangle::new((960, 24).into(), (960, 982).into())],
            960,
            24,
            960,
            982,
            true,
        );
        let mut combined = left;
        combined.extend(right);
        let inner = Rectangle::new((500, 200).into(), (800, 500).into());
        assert!(rect_fully_occluded(inner, &combined));

        // 3. A floating rounded-corner window must NOT claim to occlude the corners of an identically-sized window
        let rounded_front = clip_opaque_rounded_corners(
            vec![Rectangle::new((200, 150).into(), (800, 600).into())],
            200,
            150,
            800,
            600,
            true,
        );
        let identical_lower = Rectangle::new((200, 150).into(), (800, 600).into());
        assert!(!rect_fully_occluded(identical_lower, &rounded_front));
    }

    #[test]
    fn maximized_opaque_fill_and_viewport_clipping_cull_hidden_csd_windows() {
        use smithay::utils::{Logical, Rectangle};
        let view = crate::monitors::Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        let work = Rectangle::<i32, Logical>::new((56, 24).into(), (1864, 1056).into());

        // 1. Maximized Chrome/Electron with 1px HiDPI rounding gap or tiny corner bevels fills frame
        let slightly_inset = vec![Rectangle::new((56, 24).into(), (1863, 1055).into())];
        let filled = maybe_fill_maximized_opaque(slightly_inset, work, true);
        assert_eq!(filled, vec![work]);

        // 2. Semi-transparent terminal reporting empty opaque region is NEVER promoted to opaque
        assert!(maybe_fill_maximized_opaque(Vec::new(), work, true).is_empty());

        // 3. A window with a >2% transparent header (e.g. 60px glass bar = 5.7%) is NOT promoted
        let glass_header = vec![Rectangle::new((56, 84).into(), (1864, 996).into())];
        let kept = maybe_fill_maximized_opaque(glass_header.clone(), work, true);
        assert_eq!(kept, glass_header);

        // 4. A floating window sticking partially off-screen is still occluded if its visible
        //    on-screen portion is covered by the opaque front window.
        let mut lower = ManagedWindow::new_builtin(10, BuiltinWindowKind::AboutFeather, 1700, 100);
        lower.width = 500;
        lower.height = 400;
        lower.ssd = false;
        lower.client_shadow = true; // no server shadow
        assert!(window_occluded_by(
            &lower,
            crate::animation::Visual::default(),
            view,
            true,
            false,
            &[work],
        ));
    }
}
