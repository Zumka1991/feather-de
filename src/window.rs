use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{memory::MemoryRenderBuffer, memory::MemoryRenderBufferRenderElement, Kind},
            utils::with_renderer_surface_state,
            ImportMem, Renderer,
        },
    },
    desktop::utils::bbox_from_surface_tree,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Transform},
    wayland::{
        compositor::with_states,
        shell::xdg::{SurfaceCachedState, ToplevelSurface, XdgToplevelSurfaceData},
    },
};
use tiny_skia::PixmapMut;

use crate::apps::BuiltinWindowKind;
use crate::text::FontSystem;
use crate::theme::{
    appearance, draw_feather_logo, fill_circle, fill_rounded_rect, fill_squircle_gradient, palette,
    render_shadow_tile, rgba, stroke_circle, stroke_line, stroke_rounded_rect, to_phys, ui_scale,
    Appearance, SHADOW_PAD, TITLEBAR_HEIGHT, TOP_BAR_HEIGHT, TRAFFIC_CENTERS, TRAFFIC_RADIUS,
    WINDOW_CORNER_RADIUS,
};

/// Width of the invisible grab band outside a window used for edge resizing
pub const RESIZE_BAND: i32 = 10;
/// How far the grab band reaches inside the window frame
pub const RESIZE_BAND_INNER: i32 = 5;
/// Length of a corner grab along each edge: near a corner the edge resizes diagonally
pub const RESIZE_CORNER: i32 = 24;
/// Extra diagonal reach right inside rounded window corners (`WINDOW_CORNER_RADIUS = 12`)
pub const RESIZE_CORNER_INNER: i32 = 7;
pub const MIN_WINDOW_W: i32 = 280;
pub const MIN_WINDOW_H: i32 = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrafficButton {
    Close,
    Minimize,
    Maximize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Edges {
    pub const ALL: Edges = Edges {
        left: true,
        right: true,
        top: true,
        bottom: true,
    };

    pub const BOTTOM_RIGHT: Edges = Edges {
        left: false,
        right: true,
        top: false,
        bottom: true,
    };

    pub fn from_xdg(edge: xdg_toplevel::ResizeEdge) -> Self {
        use xdg_toplevel::ResizeEdge as E;
        Self {
            left: matches!(edge, E::Left | E::TopLeft | E::BottomLeft),
            right: matches!(edge, E::Right | E::TopRight | E::BottomRight),
            top: matches!(edge, E::Top | E::TopLeft | E::TopRight),
            bottom: matches!(edge, E::Bottom | E::BottomLeft | E::BottomRight),
        }
    }

    pub fn any(&self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}

/// Edges grabbed at a point of the band around the frame `(x0, y0, x1, y1)`
pub fn resize_edges_in_band(px: f64, py: f64, frame: (f64, f64, f64, f64)) -> Option<Edges> {
    resize_edges_in_band_masked(px, py, frame, Edges::ALL)
}

/// Same as [`resize_edges_in_band`], restricted to `allowed` sides (used for inner tile splits).
pub fn resize_edges_in_band_masked(
    px: f64,
    py: f64,
    (x0, y0, x1, y1): (f64, f64, f64, f64),
    allowed: Edges,
) -> Option<Edges> {
    let (b, inner, corner, c_in) = (
        RESIZE_BAND as f64,
        RESIZE_BAND_INNER as f64,
        RESIZE_CORNER as f64,
        RESIZE_CORNER_INNER as f64,
    );
    if px < x0 - b || px >= x1 + b || py < y0 - b || py >= y1 + b {
        return None;
    }
    let in_left_corner =
        px < x0 + c_in && (allowed.top && py < y0 + c_in || allowed.bottom && py >= y1 - c_in);
    let in_right_corner =
        px >= x1 - c_in && (allowed.top && py < y0 + c_in || allowed.bottom && py >= y1 - c_in);
    let in_top_corner =
        py < y0 + c_in && (allowed.left && px < x0 + c_in || allowed.right && px >= x1 - c_in);
    let in_bottom_corner =
        py >= y1 - c_in && (allowed.left && px < x0 + c_in || allowed.right && px >= x1 - c_in);
    let mut edges = Edges {
        left: allowed.left && (px < x0 + inner || in_left_corner),
        right: allowed.right && (px >= x1 - inner || in_right_corner),
        top: allowed.top && (py < y0 + inner || in_top_corner),
        bottom: allowed.bottom && (py >= y1 - inner || in_bottom_corner),
    };
    if !edges.any() {
        return None;
    }
    // A narrow window: the nearer side wins
    if edges.left && edges.right {
        edges.right = px - x0 > x1 - px;
        edges.left = !edges.right;
    }
    if edges.top && edges.bottom {
        edges.bottom = py - y0 > y1 - py;
        edges.top = !edges.bottom;
    }
    // Corners reach along the edges: aiming at the rounded corner itself is not needed
    if edges.left || edges.right {
        edges.top |= allowed.top && py < y0 + corner;
        edges.bottom |= allowed.bottom && py >= y1 - corner && !edges.top;
    }
    if edges.top || edges.bottom {
        edges.left |= allowed.left && px < x0 + corner;
        edges.right |= allowed.right && px >= x1 - corner && !edges.left;
    }
    Some(edges)
}

/// Keeps the opposite edge of a window in place while it is resized from the left/top
#[derive(Debug, Clone, Copy)]
pub struct ResizeAnchor {
    pub edges: Edges,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone)]
pub enum WindowBackend {
    Wayland(ToplevelSurface),
    Builtin(BuiltinWindowKind),
}

/// 9-slice drop shadow: the shadow image is rasterized once per focus state / scale
/// and then stretched on the GPU, so resizing a window never re-rasterizes it on the CPU.
pub struct ShadowSet {
    sets: [Vec<MemoryRenderBuffer>; 2],
    focused: bool,
    built_for: Option<(u32, bool)>,
    corner_phys: i32,
}

impl ShadowSet {
    fn new() -> Self {
        Self {
            sets: [Vec::new(), Vec::new()],
            focused: false,
            built_for: None,
            corner_phys: 0,
        }
    }

    fn has_state(&self, focused: bool) -> bool {
        let key = (ui_scale().to_bits(), appearance() == Appearance::Dark);
        self.built_for == Some(key) && self.sets[usize::from(focused)].len() == 8
    }

    fn ensure(&mut self, focused: bool) {
        let s = ui_scale();
        let key = (s.to_bits(), appearance() == Appearance::Dark);
        if self.built_for != Some(key) {
            self.sets = [Vec::new(), Vec::new()];
            self.built_for = Some(key);
        }
        self.focused = focused;
        let slot = usize::from(focused);
        if self.sets[slot].len() == 8 {
            return;
        }

        let corner_logical = SHADOW_PAD as f32 + WINDOW_CORNER_RADIUS + 6.0;
        let kp = (corner_logical * s).ceil() as i32;
        let np = (2 * kp + 1) as u32;
        let Some(pixmap) = render_shadow_tile(np, focused) else {
            return;
        };
        let data = pixmap.data();
        let stride = np as usize * 4;
        let crop = |x: i32, y: i32, w: i32, h: i32| -> MemoryRenderBuffer {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for row in y..y + h {
                let start = row as usize * stride + x as usize * 4;
                out.extend_from_slice(&data[start..start + w as usize * 4]);
            }
            MemoryRenderBuffer::from_slice(
                &out,
                Fourcc::Abgr8888,
                (w, h),
                1,
                Transform::Normal,
                None,
            )
        };
        // Order: TL, TR, BL, BR, Top, Bottom, Left, Right
        self.sets[slot] = vec![
            crop(0, 0, kp, kp),
            crop(kp + 1, 0, kp, kp),
            crop(0, kp + 1, kp, kp),
            crop(kp + 1, kp + 1, kp, kp),
            crop(kp, 0, 1, kp),
            crop(kp, kp + 1, 1, kp),
            crop(0, kp, kp, 1),
            crop(kp + 1, kp, kp, 1),
        ];
        self.corner_phys = kp;
    }

    /// Builds shadow elements around a frame given in logical coordinates.
    pub fn elements<R>(
        &self,
        renderer: &mut R,
        frame: Rectangle<i32, Logical>,
        scale: f64,
        alpha: f32,
    ) -> Vec<MemoryRenderBufferRenderElement<R>>
    where
        R: Renderer + ImportMem,
        R::TextureId: Send + Clone + 'static,
    {
        let pieces = &self.sets[usize::from(self.focused)];
        if pieces.len() != 8 {
            return Vec::new();
        }
        let pad = SHADOW_PAD as f64 * scale;
        let rx = (frame.loc.x as f64 * scale - pad).round() as i32;
        let ry = (frame.loc.y as f64 * scale - pad).round() as i32;
        let rw = (frame.size.w as f64 * scale + pad * 2.0).round() as i32;
        let rh = (frame.size.h as f64 * scale + pad * 2.0).round() as i32;
        let k = self.corner_phys;
        if rw <= 2 * k || rh <= 2 * k {
            return Vec::new();
        }
        let mid_w = rw - 2 * k;
        let mid_h = rh - 2 * k;
        let placements = [
            (rx, ry, k, k),
            (rx + rw - k, ry, k, k),
            (rx, ry + rh - k, k, k),
            (rx + rw - k, ry + rh - k, k, k),
            (rx + k, ry, mid_w, k),
            (rx + k, ry + rh - k, mid_w, k),
            (rx, ry + k, k, mid_h),
            (rx + rw - k, ry + k, k, mid_h),
        ];
        let mut out = Vec::with_capacity(8);
        for (index, (buf, (x, y, w, h))) in pieces.iter().zip(placements).enumerate() {
            if let Ok(elem) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (x as f64, y as f64),
                buf,
                Some(alpha),
                Some(Rectangle::from_size(match index {
                    0..=3 => (k as f64, k as f64).into(),
                    4..=5 => (1.0, k as f64).into(),
                    _ => (k as f64, 1.0).into(),
                })),
                Some((w, h).into()),
                Kind::Unspecified,
            ) {
                out.push(elem);
            }
        }
        out
    }
}

pub struct ManagedWindow {
    pub settings_ticket: Option<std::sync::Arc<()>>,
    pub id: u64,
    /// Desktop (Space) the window lives on
    pub space: u32,
    /// On another desktop than the current one: hidden, no input, no focus
    pub off_space: bool,
    /// Larvis's nested desktop: its own desktop, not a task (`larvis.rs`)
    pub larvis: bool,
    pub title: String,
    pub app_id: String,
    /// Logical top-left of the visible frame (titlebar top for SSD, content top for CSD)
    pub x: i32,
    pub y: i32,
    /// Logical content size (xdg window geometry for Wayland clients)
    pub width: i32,
    pub height: i32,
    /// Offset of the xdg window geometry inside the client's surface (CSD shadows etc.)
    pub geo_loc: Point<i32, Logical>,
    /// Server-side decorations: we draw the titlebar with traffic lights
    pub ssd: bool,
    /// Client has attached a buffer; unmapped windows are invisible and never take input
    pub mapped: bool,
    /// When this window last transitioned to mapped (used to guard against focus-stealing races)
    pub mapped_at: Option<std::time::Instant>,
    /// Marked modal by the client via `xdg_wm_dialog_v1`
    pub modal: bool,
    /// Client draws its own shadow outside of its window geometry
    pub client_shadow: bool,
    pub activated: bool,
    /// `xdg_toplevel::State::Suspended` sent while minimized, off-space, occluded, or locked/blanked
    pub suspended: bool,
    pub minimized: bool,
    /// Minimized automatically when focus left a fullscreen window on the same display;
    /// keeps its recent slot in `Alt+Tab` so a single `Alt+Tab` returns straight to the game.
    pub auto_minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub saved_rect: Option<(i32, i32, i32, i32)>,
    /// Tiled to a part of the screen, and the place to come back to
    pub tiled: Option<crate::tiling::Tile>,
    /// Managed by a `Tile` or `Tape` desktop (`src/space_layout.rs`)
    pub managed_layout: bool,
    pub tile_free: Option<(i32, i32, i32, i32)>,
    /// Picture-in-Picture: sticky across desktops, above normal windows, excluded from tiling
    pub pip: bool,
    /// Click-through translucent Ghost PiP unless `Super` is held
    pub pip_ghost: bool,
    pub pip_corner: crate::pip::PipCorner,
    pub pip_saved: Option<crate::pip::PipSaved>,
    /// From the window memory, used when the window first shows
    pub remembered_place: Option<(i32, i32)>,
    pub remembered_space: Option<u32>,
    /// Goes to the Подложка when it first shows; true: without opening it
    pub remembered_scratch: Option<bool>,
    /// Inner tile dividers on the Подложка that can be dragged to resize splits
    pub scratch_resize_edges: Edges,
    pub resize_anchor: Option<ResizeAnchor>,
    pub hovered_traffic: Option<TrafficButton>,
    pub traffic_group_hovered: bool,
    pub backend: WindowBackend,
    pub decoration_buffer: MemoryRenderBuffer,
    pub deco_gen: u64,
    pub phys_buf_w: i32,
    pub phys_buf_h: i32,
    pub shadow: ShadowSet,
    pub dirty: bool,
    pub painted_focused: Option<bool>,
}

pub struct BuiltinContext<'a> {
    pub settings: &'a crate::system_settings::Panel,
    pub first_run: &'a crate::first_run::Wizard,
    pub shortcuts_guide: &'a crate::shortcuts_guide::ShortcutsGuide,
    pub settings_context: crate::system_settings::Context<'a>,
    pub notes_text: &'a str,
    pub rss_mb: f32,
    pub window_count: usize,
    pub wayland_socket: &'a str,
    pub active_layout: &'a str,
    pub input_shortcut: &'static str,
    pub scale_factor: f32,
    pub show_about: bool,
}

/// What changed in a Wayland window after a client commit
#[derive(Default)]
pub struct CommitChanges {
    pub newly_mapped: bool,
    pub unmapped: bool,
    pub title_changed: bool,
}

fn empty_buffer() -> MemoryRenderBuffer {
    MemoryRenderBuffer::new(Fourcc::Abgr8888, (1, 1), 1, Transform::Normal, None)
}

impl ManagedWindow {
    pub fn settings_needs_shadow(&self) -> bool {
        !self.shadow.has_state(self.activated)
    }
    pub fn decoration_size(&self) -> (i32, i32) {
        (self.phys_buf_w, self.phys_buf_h)
    }
    /// Called on the raster worker's own built-in window. The returned buffers
    /// have never been imported by a renderer; no EGL objects leave the event loop.
    pub fn raster_settings(
        &mut self,
        fonts: &mut FontSystem,
        job: &crate::system_settings::FrameJob,
    ) -> SettingsFrame {
        self.width = job.width;
        self.height = job.height;
        self.activated = job.focused;
        self.traffic_group_hovered = job.group_hovered;
        self.hovered_traffic = job.traffic;
        self.dirty = true;
        self.shadow = ShadowSet::new();
        self.maximized = !job.shadow;
        let context = job.context();
        let first_run = crate::first_run::Wizard::default();
        let shortcuts_guide = crate::shortcuts_guide::ShortcutsGuide::default();
        let ctx = BuiltinContext {
            settings: &job.panel,
            first_run: &first_run,
            shortcuts_guide: &shortcuts_guide,
            settings_context: context,
            notes_text: "",
            rss_mb: 0.0,
            window_count: 0,
            wayland_socket: "",
            active_layout: "",
            input_shortcut: "",
            scale_factor: job.scale as f32,
            show_about: false,
        };
        self.ensure_rendered(fonts, job.focused, &ctx);
        self.maximized = false;
        let buffer = std::mem::replace(&mut self.decoration_buffer, empty_buffer());
        let size = (self.phys_buf_w, self.phys_buf_h);
        self.phys_buf_w = 0;
        self.phys_buf_h = 0;
        let shadow = job
            .shadow
            .then(|| std::mem::replace(&mut self.shadow, ShadowSet::new()));
        SettingsFrame {
            buffer,
            shadow,
            size,
        }
    }
    pub fn install_settings_frame(
        &mut self,
        ticket: &std::sync::Weak<()>,
        frame: SettingsFrame,
    ) -> bool {
        if self.dirty
            || !self.settings_ticket.as_ref().is_some_and(|current| {
                std::sync::Weak::ptr_eq(ticket, &std::sync::Arc::downgrade(current))
            })
        {
            return false;
        }
        let SettingsFrame {
            buffer,
            shadow,
            size,
        } = frame;
        if (self.phys_buf_w, self.phys_buf_h) != size {
            // A size change needs a new texture anyway. Transfer the worker's
            // pixels directly instead of allocating a third full-size CPU frame.
            self.decoration_buffer = buffer;
        } else {
            let mut source = buffer;
            let mut target = self.decoration_buffer.render();
            let _ = target.draw(|dest| {
                let mut src = source.render();
                let _ = src.draw(|data| {
                    dest.copy_from_slice(data);
                    Ok::<_, ()>(Vec::new())
                });
                Ok::<_, ()>(vec![Rectangle::from_size(size.into())])
            });
            drop(target);
            drop(source);
        }
        if let Some(shadow) = shadow {
            self.shadow = shadow;
        }
        self.deco_gen = self.deco_gen.wrapping_add(1);
        self.phys_buf_w = size.0;
        self.phys_buf_h = size.1;
        self.painted_focused = Some(self.activated);
        self.settings_ticket = None;
        #[cfg(target_env = "gnu")]
        unsafe {
            libc::malloc_trim(0);
        }
        true
    }
    pub fn new_wayland(id: u64, surface: ToplevelSurface) -> Self {
        Self {
            settings_ticket: None,
            id,
            title: "Окно Wayland".to_string(),
            app_id: String::new(),
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            geo_loc: (0, 0).into(),
            // Clients that never bind xdg-decoration draw their own frame (GTK, etc.)
            ssd: false,
            mapped: false,
            mapped_at: None,
            modal: false,
            client_shadow: false,
            activated: false,
            suspended: false,
            minimized: false,
            auto_minimized: false,
            space: 0,
            off_space: false,
            larvis: false,
            maximized: false,
            fullscreen: false,
            saved_rect: None,
            resize_anchor: None,
            tiled: None,
            managed_layout: false,
            tile_free: None,
            pip: false,
            pip_ghost: false,
            pip_corner: crate::pip::PipCorner::default(),
            pip_saved: None,
            remembered_place: None,
            remembered_space: None,
            remembered_scratch: None,
            scratch_resize_edges: Edges::default(),
            hovered_traffic: None,
            traffic_group_hovered: false,
            backend: WindowBackend::Wayland(surface),
            decoration_buffer: empty_buffer(),
            deco_gen: 0,
            phys_buf_w: 1,
            phys_buf_h: 1,
            shadow: ShadowSet::new(),
            dirty: true,
            painted_focused: None,
        }
    }

    pub fn new_builtin(id: u64, kind: BuiltinWindowKind, x: i32, y: i32) -> Self {
        let (title, app_id, width, height) = match kind {
            BuiltinWindowKind::AboutFeather => {
                ("О системе Пёрышко (Feather DE)", "builtin.about", 560, 430)
            }
            BuiltinWindowKind::ActivityMonitor => {
                ("Монитор системы — Пёрышко", "builtin.monitor", 620, 380)
            }
            BuiltinWindowKind::QuickNotes => {
                ("Заметки (Alt+Shift: RU/EN)", "builtin.notes", 540, 360)
            }
            BuiltinWindowKind::SystemSettings => {
                ("Системные настройки", "builtin.settings", 800, 540)
            }
            BuiltinWindowKind::FirstRun => {
                ("Добро пожаловать в Пёрышко", "builtin.welcome", 640, 496)
            }
            BuiltinWindowKind::ShortcutsGuide => {
                ("Горячие клавиши Пёрышка", "builtin.shortcuts", 820, 560)
            }
        };

        Self {
            settings_ticket: None,
            id,
            title: title.to_string(),
            app_id: app_id.to_string(),
            x,
            y,
            width,
            height,
            geo_loc: (0, 0).into(),
            ssd: true,
            mapped: true,
            mapped_at: Some(std::time::Instant::now()),
            modal: false,
            client_shadow: false,
            activated: false,
            suspended: false,
            minimized: false,
            auto_minimized: false,
            space: 0,
            off_space: false,
            larvis: false,
            maximized: false,
            fullscreen: false,
            saved_rect: None,
            resize_anchor: None,
            tiled: None,
            managed_layout: false,
            tile_free: None,
            pip: false,
            pip_ghost: false,
            pip_corner: crate::pip::PipCorner::default(),
            pip_saved: None,
            remembered_place: None,
            remembered_space: None,
            remembered_scratch: None,
            scratch_resize_edges: Edges::default(),
            hovered_traffic: None,
            traffic_group_hovered: false,
            backend: WindowBackend::Builtin(kind),
            decoration_buffer: empty_buffer(),
            deco_gen: 0,
            phys_buf_w: 1,
            phys_buf_h: 1,
            shadow: ShadowSet::new(),
            dirty: true,
            painted_focused: None,
        }
    }

    pub fn toplevel(&self) -> Option<&ToplevelSurface> {
        match self.backend {
            WindowBackend::Wayland(ref t) => Some(t),
            WindowBackend::Builtin(_) => None,
        }
    }

    pub fn wl_surface(&self) -> Option<&WlSurface> {
        self.toplevel().map(|t| t.wl_surface())
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self.backend, WindowBackend::Builtin(_))
    }

    pub fn has_parent(&self) -> bool {
        self.toplevel().is_some_and(|t| t.parent().is_some())
    }

    /// Transient child (`xdg_toplevel.set_parent` / `xdg_foreign`) or modal dialog (`xdg_wm_dialog_v1`)
    pub fn is_dialog(&self) -> bool {
        self.has_parent() || self.modal
    }

    /// Visible and able to receive input
    pub fn is_visible(&self) -> bool {
        self.mapped && !self.minimized && !self.off_space
    }

    pub fn has_titlebar(&self) -> bool {
        // On the Подложка windows go bare; a built-in window's bar is part of its own picture
        self.is_builtin()
            || (self.ssd && !self.fullscreen && self.space != crate::scratch::SCRATCH_SPACE)
    }

    pub fn titlebar_h(&self) -> i32 {
        if self.has_titlebar() {
            TITLEBAR_HEIGHT
        } else {
            0
        }
    }

    pub fn draws_shadow(&self) -> bool {
        !self.fullscreen && !self.maximized && (self.has_titlebar() || !self.client_shadow)
    }

    pub fn total_height(&self) -> i32 {
        self.titlebar_h() + self.height
    }

    pub fn frame_rect(&self) -> Rectangle<i32, Logical> {
        Rectangle::new(
            (self.x, self.y).into(),
            (self.width, self.total_height()).into(),
        )
    }

    /// Global logical position of the client's window-geometry origin
    pub fn client_origin(&self) -> (i32, i32) {
        (self.x, self.y + self.titlebar_h())
    }

    /// Global logical position of the client's root wl_surface
    pub fn surface_origin(&self) -> Point<i32, Logical> {
        let (cx, cy) = self.client_origin();
        Point::from((cx, cy)) - self.geo_loc
    }

    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        if !self.is_visible() {
            return false;
        }
        px >= self.x as f64
            && px < (self.x + self.width) as f64
            && py >= self.y as f64
            && py < (self.y + self.total_height()) as f64
    }

    /// Resize edges under the pointer in the grab band around a window. Every window gets
    /// the same band, whoever draws its decorations, so all of them resize alike: client
    /// decorations (GTK, Chromium) would otherwise use their own, differently sized borders.
    pub fn resize_edges_at(&self, px: f64, py: f64) -> Option<Edges> {
        if !self.is_visible() || self.fullscreen || self.maximized {
            return None;
        }
        let (x0, y0) = (self.x as f64, self.y as f64);
        let (x1, y1) = (x0 + self.width as f64, y0 + self.total_height() as f64);
        if self.space == crate::scratch::SCRATCH_SPACE || self.managed_layout {
            if !self.scratch_resize_edges.any() {
                return None;
            }
            resize_edges_in_band_masked(px, py, (x0, y0, x1, y1), self.scratch_resize_edges)
        } else {
            resize_edges_in_band(px, py, (x0, y0, x1, y1))
        }
    }

    /// System Settings draws a unified toolbar: its traffic lights sit inside the inset sidebar.
    pub fn traffic_shift(&self) -> (f32, f32) {
        match self.backend {
            WindowBackend::Builtin(BuiltinWindowKind::SystemSettings) => (6.0, 6.0),
            _ => (0.0, 0.0),
        }
    }

    pub fn in_titlebar(&self, px: f64, py: f64) -> bool {
        self.has_titlebar()
            && px >= self.x as f64
            && px < (self.x + self.width) as f64
            && py >= self.y as f64
            && py < (self.y + TITLEBAR_HEIGHT) as f64
    }

    pub fn hit_test_traffic(&self, px: f64, py: f64) -> Option<TrafficButton> {
        if !self.has_titlebar() {
            return None;
        }
        let (dx, dy) = self.traffic_shift();
        let lx = (px as f32) - (self.x as f32) - dx;
        let ly = (py as f32) - (self.y as f32) - dy;
        if !(-dy..=TITLEBAR_HEIGHT as f32).contains(&ly) {
            return None;
        }
        let cy = TITLEBAR_HEIGHT as f32 * 0.5;
        let centers = [
            (TRAFFIC_CENTERS[0], TrafficButton::Close),
            (TRAFFIC_CENTERS[1], TrafficButton::Minimize),
            (TRAFFIC_CENTERS[2], TrafficButton::Maximize),
        ];
        centers
            .into_iter()
            .find(|(cx, _)| (lx - cx).powi(2) + (ly - cy).powi(2) <= 8.0 * 8.0)
            .map(|(_, btn)| btn)
    }

    pub fn update_hover(&mut self, px: f64, py: f64) {
        if !self.has_titlebar() {
            return;
        }
        let (dx, dy) = self.traffic_shift();
        let lx = (px as f32) - (self.x as f32) - dx;
        let ly = (py as f32) - (self.y as f32) - dy;
        let group_hovered = (TRAFFIC_CENTERS[0] - 10.0..=TRAFFIC_CENTERS[2] + 10.0).contains(&lx)
            && (2.0..=(TITLEBAR_HEIGHT as f32 - 2.0)).contains(&ly);
        let btn = self.hit_test_traffic(px, py);
        if group_hovered != self.traffic_group_hovered || btn != self.hovered_traffic {
            self.traffic_group_hovered = group_hovered;
            self.hovered_traffic = btn;
            self.dirty = true;
        }
    }

    fn translate_monitor(&mut self, dx: i32, dy: i32) {
        self.x += dx;
        self.y += dy;
        if let Some((x, y, _, _)) = &mut self.saved_rect {
            *x += dx;
            *y += dy;
        }
    }
    /// The id a client has set so far: known before its first commit is processed
    pub fn sync_app_id(&mut self) {
        let Some(surface) = self.wl_surface().cloned() else {
            return;
        };
        let id = with_states(&surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().unwrap().app_id.clone())
        });
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            self.app_id = id;
        }
    }

    /// Takes a part of the screen. The first tile remembers the free size and place.
    pub fn tile_to(&mut self, tile: crate::tiling::Tile, frame: crate::monitors::Rect) {
        if self.tiled.is_none() {
            self.tile_free = if self.maximized {
                self.saved_rect
            } else {
                (self.width > 0 && self.height > 0).then_some((
                    self.x,
                    self.y,
                    self.width,
                    self.height,
                ))
            };
        }
        if self.maximized {
            self.maximized = false;
            self.saved_rect = None;
            self.set_xdg_state(xdg_toplevel::State::Maximized, false);
        }
        self.tiled = Some(tile);
        self.set_tile_states(Some(tile));
        self.fit_tile_frame(frame);
    }

    /// Joins the Подложка: remembers the free size and place, and tells the client it is tiled
    pub fn enter_scratch(&mut self) {
        if self.tiled.is_none() && !self.managed_layout {
            self.tile_free = if self.maximized {
                self.saved_rect
            } else {
                (self.width > 0 && self.height > 0).then_some((
                    self.x,
                    self.y,
                    self.width,
                    self.height,
                ))
            };
        }
        if self.maximized {
            self.maximized = false;
            self.saved_rect = None;
            self.set_xdg_state(xdg_toplevel::State::Maximized, false);
        }
        self.tiled = None;
        self.managed_layout = false;
        self.set_xdg_state(xdg_toplevel::State::TiledLeft, true);
        self.set_xdg_state(xdg_toplevel::State::TiledRight, true);
        self.set_xdg_state(xdg_toplevel::State::TiledTop, true);
        self.set_xdg_state(xdg_toplevel::State::TiledBottom, true);
    }

    /// Leaves the Подложка: its own size and place again
    pub fn leave_scratch(&mut self, r: crate::monitors::Rect) {
        self.managed_layout = false;
        self.scratch_resize_edges = Edges::default();
        self.set_tile_states(None);
        let (x, y, w, h) = self.tile_free.take().unwrap_or_else(|| {
            let (w, h) = Self::fallback_size(r.w, r.h);
            (r.x + (r.w - w) / 2, r.y + TOP_BAR_HEIGHT + 40, w, h)
        });
        self.x = x;
        self.y = y;
        self.resize_client(w, h);
        self.dirty = true;
    }

    /// Joins a managed desktop (`Tile` or `Tape`): remembers the free size and place,
    /// clears snap/maximize state, and tells the client its edges are tiled.
    pub fn enter_managed_layout(&mut self) {
        if self.tiled.is_none() && !self.managed_layout {
            self.tile_free = if self.maximized {
                self.saved_rect
            } else {
                (self.width > 0 && self.height > 0).then_some((
                    self.x,
                    self.y,
                    self.width,
                    self.height,
                ))
            };
        }
        if self.maximized {
            self.maximized = false;
            self.saved_rect = None;
            self.set_xdg_state(xdg_toplevel::State::Maximized, false);
        }
        self.tiled = None;
        self.managed_layout = true;
        self.set_xdg_state(xdg_toplevel::State::TiledLeft, true);
        self.set_xdg_state(xdg_toplevel::State::TiledRight, true);
        self.set_xdg_state(xdg_toplevel::State::TiledTop, true);
        self.set_xdg_state(xdg_toplevel::State::TiledBottom, true);
    }

    /// Leaves a managed desktop back to `Free`: restores the remembered free size and place.
    pub fn leave_managed_layout(&mut self, r: crate::monitors::Rect) {
        self.managed_layout = false;
        self.scratch_resize_edges = Edges::default();
        self.set_tile_states(None);
        let (x, y, w, h) = self.tile_free.take().unwrap_or_else(|| {
            let (w, h) = Self::fallback_size(r.w, r.h);
            (r.x + (r.w - w) / 2, r.y + TOP_BAR_HEIGHT + 40, w, h)
        });
        self.x = x;
        self.y = y;
        self.resize_client(w, h);
        self.dirty = true;
    }

    /// Follows a new work area (Dock size, screen mode)
    pub fn fit_tile_frame(&mut self, frame: crate::monitors::Rect) {
        self.x = frame.x;
        self.y = frame.y;
        self.resize_client(frame.w, frame.h - self.titlebar_h());
        self.dirty = true;
    }

    /// A maximized window over the monitor's work area, in step with its titlebar and the Dock
    pub fn fit_maximized(&mut self, r: crate::monitors::Rect) {
        self.fit_tile_frame(crate::tiling::work_area(r));
    }

    fn set_tile_states(&self, tile: Option<crate::tiling::Tile>) {
        let (l, r, t, b) = tile.map_or((false, false, false, false), |t| t.edges());
        self.set_xdg_state(xdg_toplevel::State::TiledLeft, l);
        self.set_xdg_state(xdg_toplevel::State::TiledRight, r);
        self.set_xdg_state(xdg_toplevel::State::TiledTop, t);
        self.set_xdg_state(xdg_toplevel::State::TiledBottom, b);
    }

    pub(crate) fn clear_xdg_maximized_and_tiled(&self) {
        self.set_xdg_state(xdg_toplevel::State::Maximized, false);
        self.set_tile_states(None);
    }

    /// No longer tiled, staying where it is: its edges were dragged by hand
    pub fn forget_tile(&mut self) {
        if self.tiled.take().is_some() {
            self.tile_free = None;
            self.set_tile_states(None);
        }
    }

    /// Back to the free size and place
    pub fn untile_on(&mut self, r: crate::monitors::Rect) {
        if self.tiled.take().is_none() {
            return;
        }
        self.set_tile_states(None);
        let (x, y, w, h) = self.tile_free.take().unwrap_or_else(|| {
            let (w, h) = Self::fallback_size(r.w, r.h);
            (r.x + (r.w - w) / 2, r.y + TOP_BAR_HEIGHT + 40, w, h)
        });
        self.x = x;
        self.y = y;
        self.resize_client(w, h);
        self.dirty = true;
    }

    /// Dragged off its tile: the free size comes back under the pointer, keeping the grab at
    /// the same relative spot of the titlebar, like a maximized window
    pub fn untile_under(&mut self, pointer: (f64, f64), r: crate::monitors::Rect) {
        let rel = if self.width > 0 {
            ((pointer.0 - self.x as f64) / self.width as f64).clamp(0.0, 1.0)
        } else {
            0.5
        };
        self.untile_on(r);
        let width = self.tile_width_after_untile(r);
        self.x = (pointer.0 - rel * width as f64) as i32;
        self.y = (pointer.1 as i32 - 10).max(
            r.y + if r.x == 0 && r.y == 0 {
                TOP_BAR_HEIGHT
            } else {
                0
            },
        );
    }

    /// The size just requested from `untile_on`: a client applies it only on its next commit
    fn tile_width_after_untile(&self, r: crate::monitors::Rect) -> i32 {
        match self.toplevel() {
            Some(t) => t
                .with_pending_state(|s| s.size.map(|size| size.w))
                .unwrap_or_else(|| Self::fallback_size(r.w, r.h).0),
            None => self.width,
        }
    }

    pub fn toggle_maximize_on(&mut self, r: crate::monitors::Rect) {
        self.maximize_on(!self.maximized, r);
    }
    pub fn maximize_on(&mut self, on: bool, r: crate::monitors::Rect) {
        self.translate_monitor(-r.x, -r.y);
        self.set_maximized(on, r.w, r.h);
        self.translate_monitor(r.x, r.y);
        if on && (r.x != 0 || r.y != 0) {
            self.x = r.x;
            self.y = r.y;
            self.resize_client(r.w, r.h - self.titlebar_h());
        }
    }
    pub fn fullscreen_on(&mut self, on: bool, r: crate::monitors::Rect) {
        self.translate_monitor(-r.x, -r.y);
        self.set_fullscreen(on, r.w, r.h);
        self.translate_monitor(r.x, r.y);
        if !on && self.maximized && (r.x != 0 || r.y != 0) {
            self.x = r.x;
            self.y = r.y;
            self.resize_client(r.w, r.h - self.titlebar_h());
        }
    }
    pub fn unmaximize_on(&mut self, p: (f64, f64), r: crate::monitors::Rect) {
        self.translate_monitor(-r.x, -r.y);
        self.unmaximize_under((p.0 - r.x as f64, p.1 - r.y as f64), r.w, r.h);
        self.translate_monitor(r.x, r.y);
    }

    pub fn set_maximized(&mut self, maximize: bool, screen_w: i32, screen_h: i32) {
        if maximize == self.maximized {
            return;
        }
        if maximize {
            if !self.fullscreen {
                self.remember_rect();
            }
            let (ax, ay, aw, ah) = crate::theme::maximized_area(screen_w, screen_h);
            self.x = ax;
            self.y = ay;
            self.maximized = true;
            let max_w = aw.max(MIN_WINDOW_W);
            let max_h = (ah - self.titlebar_h()).max(MIN_WINDOW_H);
            self.set_xdg_state(xdg_toplevel::State::Maximized, true);
            self.resize_client(max_w, max_h);
        } else {
            self.maximized = false;
            self.set_xdg_state(xdg_toplevel::State::Maximized, false);
            self.restore_saved_rect((screen_w, screen_h));
        }
        self.dirty = true;
    }

    /// Size and place to come back to. A window maximized before its first frame (Electron
    /// and Chromium restore their maximized state that way) has no size yet: remembering
    /// 0×0 shrank it to the minimum on the first drag, and the app then kept that size.
    fn remember_rect(&mut self) {
        self.saved_rect = (self.mapped && self.width > 0 && self.height > 0).then_some((
            self.x,
            self.y,
            self.width,
            self.height,
        ));
    }

    /// Restored size when nothing was remembered: a comfortable part of the screen
    pub fn fallback_size(screen_w: i32, screen_h: i32) -> (i32, i32) {
        let usable = screen_h - TOP_BAR_HEIGHT - crate::theme::dock_reserved();
        (
            ((screen_w as f32 * 0.6) as i32).max(MIN_WINDOW_W),
            ((usable as f32 * 0.75) as i32).max(MIN_WINDOW_H),
        )
    }

    /// Width the window will have once un-maximized
    pub fn restored_width(&self, screen_w: i32, screen_h: i32) -> i32 {
        self.saved_rect
            .map_or_else(|| Self::fallback_size(screen_w, screen_h).0, |r| r.2)
    }

    /// Dragging a maximized window: restore it under the pointer, like macOS, keeping the
    /// grab at the same relative spot of the titlebar
    pub fn unmaximize_under(&mut self, pointer: (f64, f64), screen_w: i32, screen_h: i32) {
        if !self.maximized {
            return;
        }
        let rel = if self.width > 0 {
            ((pointer.0 - self.x as f64) / self.width as f64).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let width = self.restored_width(screen_w, screen_h);
        self.set_maximized(false, screen_w, screen_h);
        self.x = ((pointer.0 - rel * width as f64) as i32).clamp(0, (screen_w - 40).max(0));
        self.y = (pointer.1 as i32 - 10).max(TOP_BAR_HEIGHT);
    }

    pub fn toggle_maximize(&mut self, screen_w: i32, screen_h: i32) {
        let target = !self.maximized;
        self.set_maximized(target, screen_w, screen_h);
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool, screen_w: i32, screen_h: i32) {
        if fullscreen == self.fullscreen {
            return;
        }
        if fullscreen {
            if !self.maximized {
                self.remember_rect();
            }
            self.fullscreen = true;
            self.x = 0;
            self.y = 0;
            self.set_xdg_state(xdg_toplevel::State::Fullscreen, true);
            self.resize_client(screen_w, (screen_h - self.titlebar_h()).max(MIN_WINDOW_H));
        } else {
            self.fullscreen = false;
            self.set_xdg_state(xdg_toplevel::State::Fullscreen, false);
            if self.maximized {
                self.maximized = false;
                self.set_maximized(true, screen_w, screen_h);
            } else {
                self.restore_saved_rect((screen_w, screen_h));
            }
        }
        self.dirty = true;
    }

    fn restore_saved_rect(&mut self, (screen_w, screen_h): (i32, i32)) {
        if let Some((sx, sy, sw, sh)) = self.saved_rect.take() {
            self.x = sx;
            self.y = sy;
            self.resize_client(sw, sh);
        } else if self.mapped {
            // Shown already but never had a size of its own: a sane one, centred. The
            // client's own idea may be a tiny size it saved earlier.
            let (w, h) = Self::fallback_size(screen_w, screen_h);
            self.x = (screen_w - w) / 2;
            self.y = TOP_BAR_HEIGHT
                + ((screen_h - TOP_BAR_HEIGHT - crate::theme::dock_reserved() - h) / 2).max(0);
            self.resize_client(w, h);
        } else if let Some(t) = self.toplevel() {
            // Let the client pick its preferred size again
            t.with_pending_state(|s| s.size = None);
            if t.is_initial_configure_sent() {
                t.send_pending_configure();
            }
        }
    }

    fn set_xdg_state(&self, st: xdg_toplevel::State, on: bool) {
        if let Some(t) = self.toplevel() {
            t.with_pending_state(|s| {
                if on {
                    s.states.set(st);
                } else {
                    s.states.unset(st);
                }
            });
        }
    }

    /// Requests a new content size. Builtin windows resize immediately, Wayland clients
    /// get a configure and the real size is picked up on their next commit.
    pub fn resize_client(&mut self, new_w: i32, new_h: i32) {
        let w = new_w.max(MIN_WINDOW_W);
        let h = new_h.max(MIN_WINDOW_H);
        match self.backend {
            WindowBackend::Builtin(_) => {
                if self.width != w || self.height != h {
                    self.width = w;
                    self.height = h;
                    self.dirty = true;
                }
            }
            WindowBackend::Wayland(ref toplevel) => {
                toplevel.with_pending_state(|state| {
                    state.size = Some((w, h).into());
                });
                // Before the initial commit the size simply rides along with the first configure
                if toplevel.is_initial_configure_sent() {
                    toplevel.send_pending_configure();
                }
            }
        }
    }

    /// The client's own size limits (xdg_toplevel min/max size), combined with ours
    pub fn size_limits(&self) -> ((i32, i32), (i32, i32)) {
        let (mut min, mut max) = ((MIN_WINDOW_W, MIN_WINDOW_H), (i32::MAX, i32::MAX));
        if let Some(surface) = self.wl_surface() {
            let (cmin, cmax) = with_states(surface, |states| {
                let mut cached = states.cached_state.get::<SurfaceCachedState>();
                let c = cached.current();
                (c.min_size, c.max_size)
            });
            min = (min.0.max(cmin.w), min.1.max(cmin.h));
            if cmax.w > 0 {
                max.0 = cmax.w.max(min.0);
            }
            if cmax.h > 0 {
                max.1 = cmax.h.max(min.1);
            }
        }
        (min, max)
    }

    pub fn set_resizing(&self, resizing: bool) {
        if let Some(t) = self.toplevel() {
            t.with_pending_state(|state| {
                if resizing {
                    state.states.set(xdg_toplevel::State::Resizing);
                } else {
                    state.states.unset(xdg_toplevel::State::Resizing);
                }
            });
            if t.is_initial_configure_sent() {
                t.send_pending_configure();
            }
        }
    }

    pub fn set_activated(&mut self, active: bool) {
        let unsuspended = active && self.suspended;
        if unsuspended {
            self.suspended = false;
        }
        if self.activated == active && !unsuspended {
            return;
        }
        self.activated = active;
        if (self.app_id == "builtin.settings" || self.painted_focused.is_none())
            && self.painted_focused != Some(active)
        {
            self.dirty = true;
        }
        if let Some(t) = self.toplevel() {
            t.with_pending_state(|state| {
                if active {
                    state.states.set(xdg_toplevel::State::Activated);
                    state.states.unset(xdg_toplevel::State::Suspended);
                } else {
                    state.states.unset(xdg_toplevel::State::Activated);
                }
            });
            if t.is_initial_configure_sent() {
                t.send_pending_configure();
            }
        }
    }

    /// Tells the client via `xdg_toplevel::State::Suspended` (xdg-shell v6) whether its window is
    /// currently hidden (minimized, on another workspace, completely occluded, or under lock/blank),
    /// allowing Chromium/Electron/Firefox/Qt6/GTK4 to pause frame production and trim GPU caches.
    pub fn set_suspended(&mut self, suspended: bool) {
        if self.suspended == suspended {
            return;
        }
        self.suspended = suspended;
        if let Some(t) = self.toplevel() {
            t.with_pending_state(|state| {
                if suspended {
                    state.states.set(xdg_toplevel::State::Suspended);
                } else {
                    state.states.unset(xdg_toplevel::State::Suspended);
                }
            });
            if t.is_initial_configure_sent() {
                t.send_pending_configure();
            }
        }
    }

    /// xdg title/app_id requests take effect immediately, without a buffer commit.
    pub fn sync_app_metadata(&mut self) -> bool {
        let Some(surface) = self.wl_surface() else {
            return false;
        };
        let (title, app_id) = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .map(|d| {
                    let role = d.lock().unwrap();
                    (role.title.clone(), role.app_id.clone())
                })
                .unwrap_or_default()
        });
        let mut changed = false;
        if let Some(title) = title.filter(|s| !s.is_empty() && *s != self.title) {
            self.title = title;
            self.dirty = true;
            changed = true;
        }
        if let Some(app_id) = app_id.filter(|s| !s.is_empty() && *s != self.app_id) {
            self.app_id = app_id;
            changed = true;
        }
        changed
    }

    /// Pulls title, app_id, window geometry and mapped state from the client after a commit
    pub fn sync_wayland_metadata(&mut self) -> CommitChanges {
        let mut changes = CommitChanges::default();
        let Some(toplevel) = self.toplevel().cloned() else {
            return changes;
        };
        let wl_surface = toplevel.wl_surface();

        let (new_title, new_app_id, geometry) = with_states(wl_surface, |states| {
            let (t, a) = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .map(|data| {
                    let role = data.lock().unwrap();
                    (role.title.clone(), role.app_id.clone())
                })
                .unwrap_or((None, None));
            let geo = states
                .cached_state
                .get::<SurfaceCachedState>()
                .current()
                .geometry;
            (t, a, geo)
        });

        if let Some(t) = new_title {
            if !t.is_empty() && t != self.title {
                self.title = t;
                self.dirty = true;
                changes.title_changed = true;
            }
        }
        if let Some(a) = new_app_id {
            if !a.is_empty() && a != self.app_id {
                self.app_id = a;
                changes.title_changed = true;
            }
        }

        let has_buffer =
            with_renderer_surface_state(wl_surface, |s| s.buffer().is_some()).unwrap_or(false);
        if has_buffer && !self.mapped {
            self.mapped = true;
            changes.newly_mapped = true;
        } else if !has_buffer && self.mapped {
            self.mapped = false;
            changes.unmapped = true;
        }
        if !self.mapped {
            return changes;
        }

        let bbox = bbox_from_surface_tree(wl_surface, (0, 0));
        let geo = geometry.and_then(|g| g.intersection(bbox)).unwrap_or(bbox);
        self.client_shadow =
            geometry.is_some() && (bbox.size.w > geo.size.w + 2 || bbox.size.h > geo.size.h + 2);
        self.geo_loc = geo.loc;

        if geo.size.w > 0
            && geo.size.h > 0
            && (geo.size.w != self.width || geo.size.h != self.height)
        {
            self.width = geo.size.w;
            self.height = geo.size.h;
            self.dirty = true;
            tracing::debug!(
                id = self.id,
                w = self.width,
                h = self.height,
                fullscreen = self.fullscreen,
                "client size"
            );
            if let Some(anchor) = self.resize_anchor {
                if anchor.edges.left {
                    self.x = anchor.right - self.width;
                }
                if anchor.edges.top {
                    self.y = anchor.bottom - self.total_height();
                }
            }
        }
        changes
    }

    pub fn ensure_shadow(&mut self) {
        if self.draws_shadow() {
            let focused = self.activated;
            self.shadow.ensure(focused);
        }
    }

    pub fn ensure_rendered(
        &mut self,
        fonts: &mut FontSystem,
        focused: bool,
        ctx: &BuiltinContext<'_>,
    ) {
        self.ensure_rendered_opt(fonts, focused, Some(ctx));
    }

    pub fn ensure_rendered_opt(
        &mut self,
        fonts: &mut FontSystem,
        focused: bool,
        ctx: Option<&BuiltinContext<'_>>,
    ) {
        self.ensure_shadow();

        // Builtin windows own their whole frame; Wayland SSD windows only need a titlebar strip
        let (lw, lh) = match self.backend {
            WindowBackend::Builtin(_) => (self.width, TITLEBAR_HEIGHT + self.height),
            WindowBackend::Wayland(_) if self.has_titlebar() => (self.width, TITLEBAR_HEIGHT),
            WindowBackend::Wayland(_) => return,
        };
        let target_phys_w = to_phys(lw);
        let target_phys_h = to_phys(lh);
        if self.phys_buf_w != target_phys_w || self.phys_buf_h != target_phys_h {
            self.decoration_buffer = MemoryRenderBuffer::new(
                Fourcc::Abgr8888,
                (target_phys_w, target_phys_h),
                1,
                Transform::Normal,
                None,
            );
            self.phys_buf_w = target_phys_w;
            self.phys_buf_h = target_phys_h;
            self.dirty = true;
            self.painted_focused = None;
        }

        if !self.dirty && self.painted_focused == Some(focused) {
            return;
        }
        let builtin_kind = match self.backend {
            WindowBackend::Wayland(_) => None,
            WindowBackend::Builtin(k) => Some(k),
        };
        let unified = builtin_kind == Some(BuiltinWindowKind::SystemSettings);
        let titlebar_only =
            !self.dirty && self.painted_focused.is_some() && builtin_kind.is_some() && !unified;
        if !titlebar_only && builtin_kind.is_some() && ctx.is_none() {
            return;
        }
        self.dirty = false;
        self.painted_focused = Some(focused);

        let bw = self.phys_buf_w;
        let bh = self.phys_buf_h;
        let win_w = lw as f32;
        let win_h = lh as f32;
        let title = self.title.clone();
        let group_hovered = self.traffic_group_hovered;
        let r = WINDOW_CORNER_RADIUS;
        let tb = TITLEBAR_HEIGHT as f32;
        let p = palette();
        let (tdx, tdy) = self.traffic_shift();
        let draw_h = if titlebar_only {
            to_phys(TITLEBAR_HEIGHT).min(bh)
        } else {
            bh
        };

        self.deco_gen = self.deco_gen.wrapping_add(1);
        let mut render_ctx = self.decoration_buffer.render();
        let _ = render_ctx.draw(|buf| {
            let cr = ((r * ui_scale()).ceil() as usize + 2).min(bh as usize / 2);
            let row_bytes = bw as usize * 4;
            if titlebar_only {
                buf[..draw_h as usize * row_bytes].fill(0);
            } else if builtin_kind.is_some() && bh as usize > cr * 2 {
                buf[..cr * row_bytes].fill(0);
                buf[(bh as usize - cr) * row_bytes..].fill(0);
            } else {
                buf.fill(0);
            }
            if let Some(mut pm) = PixmapMut::from_bytes(
                &mut buf[..draw_h as usize * row_bytes],
                bw as u32,
                draw_h as u32,
            ) {
                // A Wayland titlebar is just the top of a rounded rect: extend it past the strip
                let body_h = if builtin_kind.is_some() && !titlebar_only {
                    win_h
                } else {
                    tb + r * 2.0
                };
                if !titlebar_only {
                    fill_rounded_rect(&mut pm, 0.0, 0.0, win_w, body_h, r, p.window_bg);
                }
                if unified {
                    if let Some(ctx) = ctx {
                        ctx.settings.paint(
                            &mut pm,
                            fonts,
                            (0.0, tb),
                            (win_w, win_h - tb),
                            tb,
                            &ctx.settings_context,
                        );
                    }
                } else {
                    let tb_col = if focused {
                        p.titlebar_active
                    } else {
                        p.titlebar_inactive
                    };
                    fill_rounded_rect(&mut pm, 0.0, 0.0, win_w, tb + r * 2.0, r, tb_col);
                    if builtin_kind.is_some() && !titlebar_only {
                        fill_rounded_rect(&mut pm, 0.0, tb, win_w, r * 2.0, 0.0, p.window_bg);
                    }
                    stroke_line(&mut pm, 0.0, tb - 0.5, win_w, tb - 0.5, 1.0, p.separator);
                }

                // Traffic lights (12 pt), coloured when focused or hovered
                let cy = tb * 0.5 + tdy;
                let colors = [
                    (rgba(255, 95, 87, 255), rgba(224, 68, 62, 255)),
                    (rgba(254, 188, 46, 255), rgba(222, 161, 35, 255)),
                    (rgba(40, 200, 64, 255), rgba(26, 171, 41, 255)),
                ];
                let centers = TRAFFIC_CENTERS.map(|x| x + tdx);
                for (i, cx) in centers.iter().enumerate() {
                    let (fill, edge) = if focused || group_hovered {
                        colors[i]
                    } else {
                        (p.traffic_inactive, p.traffic_inactive_edge)
                    };
                    fill_circle(&mut pm, *cx, cy, TRAFFIC_RADIUS, fill);
                    stroke_circle(&mut pm, *cx, cy, TRAFFIC_RADIUS - 0.25, 0.5, edge);
                }
                if group_hovered {
                    let ink = rgba(0, 0, 0, 150);
                    let [c0, c1, c2] = centers;
                    stroke_line(&mut pm, c0 - 2.4, cy - 2.4, c0 + 2.4, cy + 2.4, 1.2, ink);
                    stroke_line(&mut pm, c0 + 2.4, cy - 2.4, c0 - 2.4, cy + 2.4, 1.2, ink);
                    stroke_line(&mut pm, c1 - 3.0, cy, c1 + 3.0, cy, 1.3, ink);
                    // Green: two diagonal arrowheads (zoom), drawn as small triangles
                    fill_rounded_rect(&mut pm, c2 - 3.0, cy - 3.0, 3.6, 3.6, 0.6, ink);
                    fill_rounded_rect(&mut pm, c2 - 0.6, cy - 0.6, 3.6, 3.6, 0.6, ink);
                    fill_circle(&mut pm, c2, cy, 1.0, colors[2].0);
                }

                let title_col = if focused {
                    p.title_active
                } else {
                    p.title_inactive
                };
                if !unified {
                    fonts.draw_text_clipped_centered(
                        &mut pm,
                        &title,
                        win_w * 0.5,
                        (tb - 13.0) * 0.5 - 1.5,
                        (win_w - 2.0 * (TRAFFIC_CENTERS[2] + 24.0)).max(40.0),
                        13.0,
                        title_col,
                        true,
                    );
                }
                if !titlebar_only {
                    if let (Some(kind), Some(ctx)) = (builtin_kind.filter(|_| !unified), ctx) {
                        Self::draw_builtin_content(
                            &mut pm,
                            fonts,
                            kind,
                            0.0,
                            tb,
                            win_w,
                            win_h - tb,
                            focused,
                            ctx,
                        );
                    }
                }

                stroke_rounded_rect(
                    &mut pm,
                    0.25,
                    0.25,
                    win_w - 0.5,
                    body_h - 0.5,
                    r,
                    0.5,
                    p.window_outline,
                );
            }
            Result::<_, ()>::Ok(vec![Rectangle::from_size((bw, draw_h).into())])
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_builtin_content(
        pm: &mut PixmapMut,
        fonts: &mut FontSystem,
        kind: BuiltinWindowKind,
        cx: f32,
        cy: f32,
        cw: f32,
        ch: f32,
        focused: bool,
        ctx: &BuiltinContext<'_>,
    ) {
        let p = palette();
        let row = |pm: &mut PixmapMut, fonts: &mut FontSystem, y: f32, k: &str, v: &str| {
            fonts.draw_text_right(pm, k, cx + 162.0, y, 13.0, p.text_secondary, false);
            fonts.draw_text_clipped(
                pm,
                v,
                cx + 176.0,
                y,
                (cw - 198.0).max(80.0),
                13.0,
                p.text,
                false,
            );
        };
        match kind {
            BuiltinWindowKind::AboutFeather => {
                let size = 82.0;
                fill_squircle_gradient(
                    pm,
                    cx + cw * 0.5 - size * 0.5,
                    cy + 14.0,
                    size,
                    rgba(120, 205, 255, 255),
                    rgba(20, 105, 235, 255),
                );
                draw_feather_logo(
                    pm,
                    cx + cw * 0.5,
                    cy + 14.0 + size * 0.5,
                    3.25,
                    rgba(255, 255, 255, 255),
                );
                fonts.draw_text_centered(
                    pm,
                    "Пёрышко",
                    cx + cw * 0.5,
                    cy + 106.0,
                    24.0,
                    p.text,
                    true,
                );
                fonts.draw_text_centered(
                    pm,
                    "Версия 0.2 • Tahoe",
                    cx + cw * 0.5,
                    cy + 136.0,
                    12.0,
                    p.text_secondary,
                    false,
                );
                let hw = &ctx.settings_context.system.hardware;
                let scale = format!(
                    "{}% ({})",
                    (ctx.scale_factor * 100.0).round() as i32,
                    ctx.wayland_socket
                );
                let mem = format!("{:.1} МБ", ctx.rss_mb);
                let lines = [
                    ("Процессор", hw.cpu.as_str()),
                    ("Память", hw.memory.as_str()),
                    ("Видеокарта", hw.gpu.as_str()),
                    ("Диски", hw.disks.as_str()),
                    ("Память оболочки", mem.as_str()),
                    ("Оформление", appearance().name()),
                    ("Масштаб", scale.as_str()),
                    (
                        "Раскладка",
                        &format!("{} ({})", ctx.active_layout, ctx.input_shortcut),
                    ),
                ];
                let card_y = cy + 162.0;
                let card_h = lines.len() as f32 * 21.0 + 16.0;
                fill_rounded_rect(pm, cx + 20.0, card_y, cw - 40.0, card_h, 12.0, p.card);
                for (i, (k, v)) in lines.iter().enumerate() {
                    row(pm, fonts, card_y + 10.0 + i as f32 * 21.0, k, v);
                }
                let (bw, bh) = (150.0, 26.0);
                let bx = cx + cw - bw - 20.0;
                let by = cy + ch - 42.0;
                // «Показывать при входе» checkbox, macOS style
                let (kx, ky) = (cx + 20.0, by + 5.0);
                if ctx.show_about {
                    fill_rounded_rect(pm, kx, ky, 16.0, 16.0, 4.0, p.accent);
                    stroke_line(
                        pm,
                        kx + 4.0,
                        ky + 8.5,
                        kx + 7.0,
                        ky + 11.5,
                        1.8,
                        p.on_accent,
                    );
                    stroke_line(
                        pm,
                        kx + 7.0,
                        ky + 11.5,
                        kx + 12.5,
                        ky + 4.5,
                        1.8,
                        p.on_accent,
                    );
                } else {
                    fill_rounded_rect(pm, kx, ky, 16.0, 16.0, 4.0, p.window_bg);
                    stroke_rounded_rect(pm, kx, ky, 16.0, 16.0, 4.0, 1.0, p.glass_outline);
                }
                fonts.draw_text(
                    pm,
                    "Показывать при входе",
                    kx + 24.0,
                    ky + 1.0,
                    13.0,
                    p.text,
                    false,
                );
                fill_rounded_rect(pm, bx, by, bw, bh, bh * 0.5, p.control_fill);
                stroke_rounded_rect(pm, bx, by, bw, bh, bh * 0.5, 0.5, p.glass_outline);
                fonts.draw_text_centered(
                    pm,
                    "Сменить обои…",
                    bx + bw * 0.5,
                    by + 5.5,
                    13.0,
                    p.text,
                    false,
                );
            }
            BuiltinWindowKind::ActivityMonitor => {
                let card_w = (cw - 56.0) / 3.0;
                let metrics = [
                    ("Память оболочки", format!("{:.1} МБ", ctx.rss_mb)),
                    ("Окон", ctx.window_count.to_string()),
                    (
                        "Масштаб",
                        format!("{}%", (ctx.scale_factor * 100.0).round() as i32),
                    ),
                ];
                for (i, (label, val)) in metrics.iter().enumerate() {
                    let mx = cx + 20.0 + i as f32 * (card_w + 8.0);
                    fill_rounded_rect(pm, mx, cy + 16.0, card_w, 66.0, 12.0, p.card);
                    fonts.draw_text(
                        pm,
                        label,
                        mx + 14.0,
                        cy + 26.0,
                        12.0,
                        p.text_secondary,
                        false,
                    );
                    fonts.draw_text(pm, val, mx + 14.0, cy + 46.0, 20.0, p.text, true);
                }
                let ty = cy + 98.0;
                fill_rounded_rect(pm, cx + 20.0, ty, cw - 40.0, ch - 116.0, 12.0, p.card);
                let rows = [
                    ("Композитор", "Smithay • calloop", "событийный цикл"),
                    ("Рендер", "OpenGL ES", "damage tracking"),
                    ("Темп кадров", "по vblank хоста", "неблокирующий swap"),
                    ("Дробный масштаб", "wp_fractional_scale_v1", "HiDPI"),
                    ("Раскладка", ctx.active_layout, ctx.input_shortcut),
                ];
                for (i, (a, b, c)) in rows.iter().enumerate() {
                    let ry = ty + 12.0 + i as f32 * 28.0;
                    if i > 0 {
                        stroke_line(
                            pm,
                            cx + 34.0,
                            ry - 6.0,
                            cx + cw - 34.0,
                            ry - 6.0,
                            1.0,
                            p.separator,
                        );
                    }
                    fonts.draw_text(pm, a, cx + 34.0, ry, 13.0, p.text, false);
                    fonts.draw_text(pm, b, cx + 200.0, ry, 13.0, p.text_secondary, false);
                    fonts.draw_text_right(pm, c, cx + cw - 34.0, ry, 12.0, p.text_tertiary, false);
                }
            }
            BuiltinWindowKind::QuickNotes => {
                let max_lines = (((ch - 36.0) / 22.0).floor() as usize).max(1);
                let all_lines: Vec<&str> = ctx.notes_text.split('\n').collect();
                let skip = all_lines.len().saturating_sub(max_lines);
                let visible = &all_lines[skip..];
                for (i, line) in visible.iter().enumerate() {
                    let ly = cy + 18.0 + i as f32 * 22.0;
                    let bold = i == 0 && skip == 0;
                    fonts.draw_text_clipped(
                        pm,
                        line,
                        cx + 24.0,
                        ly,
                        cw - 48.0,
                        if bold { 17.0 } else { 14.0 },
                        p.text,
                        bold,
                    );
                }
                let last_line = visible.last().copied().unwrap_or("");
                let last_bold = visible.len() == 1 && skip == 0;
                let size = if last_bold { 17.0 } else { 14.0 };
                let cursor_x = cx
                    + 24.0
                    + fonts
                        .measure_text(last_line, size, last_bold)
                        .min(cw - 48.0);
                let cursor_y = cy + 18.0 + (visible.len().saturating_sub(1) as f32) * 22.0;
                fill_rounded_rect(
                    pm,
                    cursor_x + 1.5,
                    cursor_y,
                    2.0,
                    18.0,
                    1.0,
                    rgba(255, 179, 0, 255),
                );
            }
            BuiltinWindowKind::SystemSettings => {
                ctx.settings
                    .paint(pm, fonts, (cx, cy), (cw, ch), cy, &ctx.settings_context);
            }
            BuiltinWindowKind::FirstRun => {
                ctx.first_run
                    .paint(pm, fonts, (cx, cy, cw, ch), &ctx.settings_context);
            }
            BuiltinWindowKind::ShortcutsGuide => {
                ctx.shortcuts_guide.paint(
                    pm,
                    fonts,
                    (cx, cy, cw, ch),
                    focused,
                    &ctx.settings.keybindings,
                    ctx.input_shortcut,
                );
            }
        }
    }
}

pub struct SettingsFrame {
    buffer: MemoryRenderBuffer,
    shadow: Option<ShadowSet>,
    size: (i32, i32),
}

#[cfg(test)]
mod maximize_tests {
    use super::*;
    use crate::apps::BuiltinWindowKind;

    #[test]
    fn maximize_on_negative_monitor_preserves_global_restore_rectangle() {
        let r = crate::monitors::Rect {
            x: -1280,
            y: -100,
            w: 1280,
            h: 720,
        };
        let mut w = ManagedWindow::new_builtin(1, BuiltinWindowKind::SystemSettings, -1100, 40);
        w.resize_client(700, 440);
        let before = (w.x, w.y, w.width, w.height);
        w.maximize_on(true, r);
        assert_eq!(
            (w.x, w.y, w.width, w.total_height()),
            (-1280, -100, 1280, 720)
        );
        w.maximize_on(false, r);
        assert_eq!((w.x, w.y, w.width, w.height), before);
    }
    #[test]
    fn unmaximize_restores_the_real_size_or_a_sane_one_never_the_minimum() {
        let (sw, sh) = (1440, 900);
        let mut w = ManagedWindow::new_builtin(1, BuiltinWindowKind::SystemSettings, 100, 120);
        w.resize_client(800, 500);
        w.set_maximized(true, sw, sh);
        w.set_maximized(false, sw, sh);
        assert_eq!((w.x, w.y, w.width, w.height), (100, 120, 800, 500));
        // Maximized before it ever had a size (Electron restoring its state)
        let mut early = ManagedWindow::new_builtin(2, BuiltinWindowKind::SystemSettings, 0, 0);
        early.width = 0;
        early.height = 0;
        early.set_maximized(true, sw, sh);
        assert!(early.saved_rect.is_none(), "0×0 is not remembered");
        early.set_maximized(false, sw, sh);
        let (fw, fh) = ManagedWindow::fallback_size(sw, sh);
        assert_eq!((early.width, early.height), (fw, fh));
        assert!(
            fw > MIN_WINDOW_W * 2 && fh > MIN_WINDOW_H,
            "a usable window, not the minimum"
        );
        // Dragging a maximized window keeps the grab at the same relative spot
        let mut drag = ManagedWindow::new_builtin(3, BuiltinWindowKind::SystemSettings, 0, 0);
        drag.resize_client(600, 400);
        drag.set_maximized(true, sw, sh);
        drag.unmaximize_under((sw as f64 * 0.75, 40.0), sw, sh);
        assert!(!drag.maximized && drag.width == 600);
        assert_eq!(drag.x, (sw as f64 * 0.75 - 0.75 * 600.0) as i32);
    }
    #[test]
    fn a_maximized_window_keeps_filling_the_area_when_its_titlebar_comes_or_goes() {
        let r = crate::monitors::Rect {
            x: 0,
            y: 0,
            w: 1440,
            h: 900,
        };
        let area = crate::tiling::work_area(r);
        let mut w = ManagedWindow::new_builtin(1, BuiltinWindowKind::SystemSettings, 100, 120);
        w.maximize_on(true, r);
        assert_eq!(w.total_height(), area.h);
        // The program says it draws its own frame only after asking to be maximized (Chromium)
        w.ssd = false;
        w.fit_maximized(r);
        assert_eq!(
            (w.x, w.y, w.width, w.total_height()),
            (area.x, area.y, area.w, area.h)
        );
        w.ssd = true;
        w.fit_maximized(r);
        assert_eq!(
            (w.x, w.y, w.width, w.total_height()),
            (area.x, area.y, area.w, area.h)
        );
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;
    fn bytes(buffer: &mut MemoryRenderBuffer) -> Vec<u8> {
        let mut out = Vec::new();
        let mut context = buffer.render();
        let _ = context.draw(|pixels| {
            out.extend_from_slice(pixels);
            Ok::<_, ()>(Vec::new())
        });
        out
    }
    #[test]
    fn worker_settings_frame_matches_direct_paint_and_rejects_late_or_superseded_frames() {
        fn send<T: Send>() {}
        send::<SettingsFrame>();
        send::<crate::system_settings::FrameJob>();
        let mut fonts = FontSystem::new();
        let mut worker_fonts = fonts.for_worker();
        let panel = crate::system_settings::Panel::default();
        let keyboard = crate::settings::Keyboard::default();
        let mode = crate::system_settings::Mode {
            width: 1920,
            height: 1080,
            refresh: 60000,
        };
        crate::theme::with_render_settings(1.25, Appearance::Light, || {
            let context = crate::system_settings::Context {
                system: Default::default(),
                pointer: Default::default(),
                power: Default::default(),
                power_ready: false,
                pointer_managed: true,
                keyboard: &keyboard,
                active: 0,
                animations: true,
                dock_zoom: true,
                restore_session: true,
                battery: None,
                clipboard_history: true,
                scale: 1.25,
                xwayland_hidpi: true,
                display_name: "Window",
                monitors: Vec::new(),
                virtual_displays: false,
                modes: &[mode],
                current: mode,
                direct: false,
                wallpaper: crate::theme::WallpaperTheme::for_appearance(Appearance::Light),
                wallpaper_image: None,
                wallpaper_prefs: Default::default(),
                wallpaper_preview: Default::default(),
                dnd: false,
                dnd_schedule: None,
                notify_sounds: true,
                dnd_urgent: true,
                sounds: Default::default(),
                audio: Default::default(),
                wifi: Default::default(),
                bluetooth: Default::default(),
                hot_corners: Default::default(),
                night: Default::default(),
                night_active: false,
                notify_apps: &[],
                screen_capture_policy: crate::file_portal::ScreenCapturePolicy::Ask,
                screen_capture_cursor: true,
                screen_capture_apps: &[],
                sticky_keys: false,
            };
            let first_run = crate::first_run::Wizard::default();
            let shortcuts_guide = crate::shortcuts_guide::ShortcutsGuide::default();
            let mut direct = ManagedWindow::new_builtin(1, BuiltinWindowKind::SystemSettings, 0, 0);
            direct.activated = true;
            let ctx = BuiltinContext {
                settings: &panel,
                first_run: &first_run,
                shortcuts_guide: &shortcuts_guide,
                settings_context: context,
                notes_text: "",
                rss_mb: 0.0,
                window_count: 0,
                wayland_socket: "",
                active_layout: "",
                input_shortcut: "",
                scale_factor: 1.25,
                show_about: false,
            };
            direct.ensure_rendered(&mut fonts, true, &ctx);
            let expected = bytes(&mut direct.decoration_buffer);
            let mut target = ManagedWindow::new_builtin(2, BuiltinWindowKind::SystemSettings, 0, 0);
            target.activated = true;
            let ticket = std::sync::Arc::new(());
            target.settings_ticket = Some(ticket.clone());
            target.dirty = false;
            let job = crate::system_settings::FrameJob::new(
                std::sync::Arc::downgrade(&ticket),
                &panel,
                &ctx.settings_context,
                &target,
            );
            let mut worker = ManagedWindow::new_builtin(0, BuiltinWindowKind::SystemSettings, 0, 0);
            let wrong = std::sync::Arc::new(());
            assert!(!target.install_settings_frame(
                &std::sync::Arc::downgrade(&wrong),
                worker.raster_settings(&mut worker_fonts, &job)
            ));
            assert!(target.install_settings_frame(
                &job.ticket,
                worker.raster_settings(&mut worker_fonts, &job)
            ));
            assert_eq!(bytes(&mut target.decoration_buffer), expected);
            target.settings_ticket = Some(ticket);
            target.dirty = true;
            assert!(
                !target.install_settings_frame(
                    &job.ticket,
                    worker.raster_settings(&mut worker_fonts, &job)
                ),
                "late frame painted over a newer edit"
            );

            for (dark, suffix) in [(false, "light"), (true, "dark")] {
                crate::theme::with_render_settings(
                    2.0,
                    if dark {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    },
                    || {
                        let mut system = crate::system_preferences::State::default();
                        system.hardware =
                            std::sync::Arc::new(crate::system_preferences::HardwareInfo {
                                cpu: "Intel Core i5-8600K · 3,60 ГГц (6 ядер)".into(),
                                memory: "15,5 ГБ (доступно 4,5 ГБ)".into(),
                                gpu: "AMD Radeon RX 570 Pulse · 8 ГБ".into(),
                                disks:
                                    "228 ГБ (свободно 4,7 ГБ) · Samsung SSD 970 EVO 250GB (+ ещё 3)"
                                        .into(),
                            });
                        let context = crate::system_settings::Context {
                            system,
                            pointer: Default::default(),
                            power: Default::default(),
                            power_ready: false,
                            pointer_managed: false,
                            keyboard: &keyboard,
                            active: 0,
                            animations: true,
                            dock_zoom: true,
                            restore_session: true,
                            battery: None,
                            clipboard_history: true,
                            scale: 2.0,
                            xwayland_hidpi: true,
                            display_name: "DP-1",
                            monitors: Vec::new(),
                            virtual_displays: false,
                            modes: &[mode],
                            current: mode,
                            direct: false,
                            wallpaper: crate::theme::WallpaperTheme::for_appearance(if dark {
                                Appearance::Dark
                            } else {
                                Appearance::Light
                            }),
                            wallpaper_image: None,
                            wallpaper_prefs: Default::default(),
                            wallpaper_preview: Default::default(),
                            dnd: false,
                            dnd_schedule: None,
                            notify_sounds: true,
                            dnd_urgent: true,
                            sounds: Default::default(),
                            audio: Default::default(),
                            wifi: Default::default(),
                            bluetooth: Default::default(),
                            hot_corners: Default::default(),
                            night: Default::default(),
                            night_active: false,
                            notify_apps: &[],
                            screen_capture_policy: crate::file_portal::ScreenCapturePolicy::Ask,
                            screen_capture_cursor: true,
                            screen_capture_apps: &[],
                            sticky_keys: false,
                        };
                        let ctx = BuiltinContext {
                            settings: &panel,
                            first_run: &first_run,
                            shortcuts_guide: &shortcuts_guide,
                            settings_context: context,
                            notes_text: "",
                            rss_mb: 24.6,
                            window_count: 1,
                            wayland_socket: "wayland-1",
                            active_layout: "EN",
                            input_shortcut: "Alt+Shift",
                            scale_factor: 2.0,
                            show_about: true,
                        };
                        let mut about =
                            ManagedWindow::new_builtin(3, BuiltinWindowKind::AboutFeather, 0, 0);
                        about.activated = true;
                        about.ensure_rendered(&mut fonts, true, &ctx);
                        let data = bytes(&mut about.decoration_buffer);
                        assert!(data.iter().any(|&b| b != 0));
                        if let Some(dir) = std::env::var_os("FEATHER_ABOUT_FIXTURES") {
                            let dir = std::path::PathBuf::from(dir);
                            std::fs::create_dir_all(&dir).unwrap();
                            let (w, h) = (about.phys_buf_w as u32, about.phys_buf_h as u32);
                            let pm = tiny_skia::PixmapRef::from_bytes(&data, w, h).unwrap();
                            pm.to_owned()
                                .save_png(dir.join(format!("about-{suffix}.png")))
                                .unwrap();
                        }
                    },
                );
            }
        });
    }
}

#[cfg(test)]
mod resize_band_tests {
    use super::*;

    const FRAME: (f64, f64, f64, f64) = (100.0, 100.0, 500.0, 400.0);
    fn at(x: f64, y: f64) -> Option<(bool, bool, bool, bool)> {
        resize_edges_in_band(x, y, FRAME).map(|e| (e.left, e.right, e.top, e.bottom))
    }

    #[test]
    fn edges_reach_outside_and_a_little_inside() {
        assert_eq!(at(91.0, 250.0), Some((true, false, false, false)));
        assert_eq!(at(104.0, 250.0), Some((true, false, false, false)));
        assert_eq!(at(110.0, 250.0), None);
        assert_eq!(at(89.0, 250.0), None);
        assert_eq!(at(509.0, 250.0), Some((false, true, false, false)));
        assert_eq!(at(496.0, 250.0), Some((false, true, false, false)));
        assert_eq!(at(300.0, 408.0), Some((false, false, false, true)));
        assert_eq!(at(300.0, 92.0), Some((false, false, true, false)));
    }

    #[test]
    fn corners_are_easy_to_hit() {
        // Along the edges and right inside the rounded corner, without touching traffic lights
        assert_eq!(at(95.0, 112.0), Some((true, false, true, false)));
        assert_eq!(at(115.0, 96.0), Some((true, false, true, false)));
        assert_eq!(at(106.0, 106.0), Some((true, false, true, false)));
        assert_eq!(
            at(116.0, 114.0),
            None,
            "close button stays clear of the corner grab"
        );
        assert_eq!(at(480.0, 405.0), Some((false, true, false, true)));
        assert_eq!(at(503.0, 380.0), Some((false, true, false, true)));
        assert_eq!(at(494.0, 394.0), Some((false, true, false, true)));
        assert_eq!(at(95.0, 385.0), Some((true, false, false, true)));
    }

    #[test]
    fn masked_edges_ignore_outer_sides() {
        let right_only = Edges {
            left: false,
            right: true,
            top: false,
            bottom: false,
        };
        assert_eq!(
            resize_edges_in_band_masked(95.0, 250.0, FRAME, right_only),
            None
        );
        assert_eq!(
            resize_edges_in_band_masked(490.0, 102.0, FRAME, right_only),
            None
        );
        assert_eq!(
            resize_edges_in_band_masked(498.0, 110.0, FRAME, right_only),
            Some(right_only)
        );
    }

    #[test]
    fn narrow_frames_pick_the_nearer_side() {
        let e = resize_edges_in_band(104.0, 250.0, (100.0, 100.0, 105.0, 400.0)).unwrap();
        assert!(e.right && !e.left);
    }
}
