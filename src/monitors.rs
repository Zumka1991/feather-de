//! A small logical output layout. Coordinates are relative to the primary display;
//! rendering stays per-output (there is no desktop-sized CPU framebuffer).
use crate::system_settings::Mode;
use smithay::{output::Output, reexports::wayland_server::backend::GlobalId, utils::Transform};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    Normal,
    Right,
    Inverted,
    Left,
}

impl Rotation {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Right, Self::Inverted, Self::Left];
    pub const LABELS: [&'static str; 4] = ["0°", "90°", "180°", "270°"];

    pub fn from_degrees(degrees: u64) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.degrees() == degrees)
    }

    pub fn degrees(self) -> u64 {
        match self {
            Self::Normal => 0,
            Self::Right => 90,
            Self::Inverted => 180,
            Self::Left => 270,
        }
    }

    pub fn transform(self) -> Transform {
        match self {
            Self::Normal => Transform::Normal,
            Self::Right => Transform::_90,
            Self::Inverted => Transform::_180,
            Self::Left => Transform::_270,
        }
    }

    pub fn size(self, (w, h): (i32, i32)) -> (i32, i32) {
        match self {
            Self::Normal | Self::Inverted => (w, h),
            Self::Right | Self::Left => (h, w),
        }
    }

    pub fn logical_size(self, mode: Mode, scale: f64) -> (i32, i32) {
        let (w, h) = self.size((mode.width, mode.height));
        let logical = |n| (f64::from(n) / scale).round().max(1.0) as i32;
        (logical(w), logical(h))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preference {
    pub enabled: bool,
    pub rotation: Rotation,
}

impl Default for Preference {
    fn default() -> Self {
        Self {
            enabled: true,
            rotation: Rotation::Normal,
        }
    }
}

pub type Preferences = std::collections::BTreeMap<String, Preference>;

#[derive(Clone, Debug)]
pub struct Connector {
    pub name: String,
    pub mode: Option<Mode>,
    pub physical_mm: (i32, i32),
}

#[derive(Clone, Debug)]
pub struct DisplayPreview {
    pub name: String,
    pub mode: Option<Mode>,
    pub rect: Option<Rect>,
    pub primary: bool,
    pub requested: bool,
    pub rotation: Rotation,
}

pub fn selected_preview<'a>(
    previews: &'a [DisplayPreview],
    selected: Option<&str>,
) -> Option<&'a DisplayPreview> {
    previews
        .iter()
        .find(|p| Some(p.name.as_str()) == selected)
        .or_else(|| previews.iter().find(|p| p.primary))
        .or_else(|| previews.first())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Above, Self::Below];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Слева",
            Self::Right => "Справа",
            Self::Above => "Сверху",
            Self::Below => "Снизу",
        }
    }

    pub fn relative_to(rect: Rect, primary: Rect) -> Option<Self> {
        let rows_overlap = rect.y < primary.y + primary.h && primary.y < rect.y + rect.h;
        let columns_overlap = rect.x < primary.x + primary.w && primary.x < rect.x + rect.w;
        if rows_overlap && rect.x + rect.w <= primary.x {
            Some(Self::Left)
        } else if rows_overlap && rect.x >= primary.x + primary.w {
            Some(Self::Right)
        } else if columns_overlap && rect.y + rect.h <= primary.y {
            Some(Self::Above)
        } else if columns_overlap && rect.y >= primary.y + primary.h {
            Some(Self::Below)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionError {
    Occupied,
    Disconnected,
}

impl PositionError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Occupied => "Это место занято другим дисплеем",
            Self::Disconnected => "Перенос оставит другой дисплей без общего края",
        }
    }
}

fn connected_outputs(rects: &[Rect], root: usize, eligible: impl Fn(usize) -> bool) -> Vec<bool> {
    let mut visited = vec![false; rects.len()];
    let mut pending = vec![root];
    visited[root] = true;
    while let Some(i) = pending.pop() {
        let a = rects[i];
        for (j, seen) in visited.iter_mut().enumerate() {
            if *seen || !eligible(j) {
                continue;
            }
            let b = rects[j];
            let shared_edge = match Side::relative_to(a, b) {
                Some(Side::Left) => a.x + a.w == b.x,
                Some(Side::Right) => b.x + b.w == a.x,
                Some(Side::Above) => a.y + a.h == b.y,
                Some(Side::Below) => b.y + b.h == a.y,
                None => false,
            };
            if shared_edge {
                *seen = true;
                pending.push(j);
            }
        }
    }
    visited
}

fn attach_to_edge(anchor: Rect, rect: Rect, side: Side) -> (i32, i32) {
    // Keep the offset parallel to the edge when possible, with the smaller edge
    // fully touching so the pointer has a usable crossing.
    let shared_w = anchor.w.min(rect.w);
    let shared_h = anchor.h.min(rect.h);
    let x = || {
        rect.x
            .clamp(anchor.x - rect.w + shared_w, anchor.x + anchor.w - shared_w)
    };
    let y = || {
        rect.y
            .clamp(anchor.y - rect.h + shared_h, anchor.y + anchor.h - shared_h)
    };
    match side {
        Side::Left => (anchor.x - rect.w, y()),
        Side::Right => (anchor.x + anchor.w, y()),
        Side::Above => (x(), anchor.y - rect.h),
        Side::Below => (x(), anchor.y + anchor.h),
    }
}

pub fn position_on_side(
    rects: &[Rect],
    selected: usize,
    primary: usize,
    side: Side,
) -> Result<Vec<Rect>, PositionError> {
    let mut target = rects[selected];
    let base = rects[primary];
    (target.x, target.y) = match side {
        Side::Left => (base.x - target.w, base.y),
        Side::Right => (base.x + base.w, base.y),
        Side::Above => (base.x, base.y - target.h),
        Side::Below => (base.x, base.y + base.h),
    };
    if rects
        .iter()
        .enumerate()
        .any(|(i, r)| i != selected && r.intersection(target) > 0)
    {
        return Err(PositionError::Occupied);
    }

    let mut arranged = rects.to_vec();
    arranged[selected] = target;
    let before = connected_outputs(rects, primary, |_| true);
    let mut reachable = connected_outputs(&arranged, primary, |_| true);
    // Reattach any detached group by its nearest free edge. A translation keeps the
    // screens inside that group in the same relative positions.
    while let Some(root) = (0..rects.len()).find(|&i| before[i] && !reachable[i]) {
        let group = connected_outputs(rects, root, |i| before[i] && !reachable[i]);
        let members: Vec<_> = (0..rects.len()).filter(|&i| group[i]).collect();
        let mut best = None;
        for anchor in (0..rects.len()).filter(|&i| reachable[i]) {
            for &member in &members {
                for edge in Side::ALL {
                    let r = arranged[member];
                    let (x, y) = attach_to_edge(arranged[anchor], r, edge);
                    let (dx, dy) = (x - r.x, y - r.y);
                    let distance = dx.abs() + dy.abs();
                    if best.is_some_and(|(cost, _, _)| distance >= cost) {
                        continue;
                    }
                    let overlaps = members.iter().any(|&i| {
                        let r = arranged[i];
                        let moved = Rect {
                            x: r.x + dx,
                            y: r.y + dy,
                            ..r
                        };
                        arranged.iter().enumerate().any(|(j, &other)| {
                            (reachable[j] || !before[j]) && moved.intersection(other) > 0
                        })
                    });
                    if !overlaps {
                        best = Some((distance, dx, dy));
                    }
                }
            }
        }
        let Some((_, dx, dy)) = best else {
            return Err(PositionError::Disconnected);
        };
        for i in members {
            arranged[i].x += dx;
            arranged[i].y += dy;
            reachable[i] = true;
        }
    }
    Ok(arranged)
}

#[derive(Clone, Debug)]
pub enum Change {
    Rotate(String, Rotation),
    SetEnabled(String, bool),
    VirtualHotplug,
}

pub fn can_set_enabled(active: bool, active_count: usize, enabled: bool) -> bool {
    enabled || !active || active_count > 1
}

pub const VIRTUAL_HOTPLUG: &str = "Virtual-3";

fn virtual_connector(name: &str, width: i32, height: i32, refresh: i32) -> Connector {
    Connector {
        name: name.into(),
        mode: Some(Mode {
            width,
            height,
            refresh,
        }),
        physical_mm: (0, 0),
    }
}

pub fn virtual_connectors(width: i32, height: i32, refresh: i32) -> Vec<Connector> {
    vec![
        virtual_connector("Feather-Display-1", width, height, refresh),
        virtual_connector("Virtual-2", 1600, 1000, 60000),
    ]
}

fn enabled_virtual_connectors<'a>(
    connectors: &'a [Connector],
    preferences: &Preferences,
) -> Vec<&'a Connector> {
    let active: Vec<_> = connectors
        .iter()
        .filter(|c| {
            preferences
                .get(&c.name)
                .copied()
                .unwrap_or_default()
                .enabled
        })
        .collect();
    if active.is_empty() {
        connectors.first().into_iter().collect()
    } else {
        active
    }
}

/// Fit an upright virtual desktop into the single host window.
pub fn virtual_viewport(rect: Rect, host: (i32, i32)) -> (Rect, f64) {
    let scale = (f64::from(host.0.max(1)) / f64::from(rect.w))
        .min(f64::from(host.1.max(1)) / f64::from(rect.h));
    let w = (f64::from(rect.w) * scale).round() as i32;
    let h = (f64::from(rect.h) * scale).round() as i32;
    (
        Rect {
            x: (host.0 - w) / 2,
            y: (host.1 - h) / 2,
            w,
            h,
        },
        scale,
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < (self.x + self.w) as f64
            && y < (self.y + self.h) as f64
    }
    pub fn intersection(self, b: Self) -> i64 {
        let w = (self.x + self.w).min(b.x + b.w) - self.x.max(b.x);
        let h = (self.y + self.h).min(b.y + b.h) - self.y.max(b.y);
        w.max(0) as i64 * h.max(0) as i64
    }
    pub fn clamp(self, x: f64, y: f64) -> (f64, f64) {
        (
            x.clamp(self.x as f64, (self.x + self.w - 1) as f64),
            y.clamp(self.y as f64, (self.y + self.h - 1) as f64),
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub rect: Rect,
    pub mode: Mode,
    pub primary: bool,
    pub rotation: Rotation,
}
pub struct Monitor {
    pub info: Info,
    pub output: Output,
    pub global: GlobalId,
}

pub fn project(rects: &[Rect], p: (f64, f64)) -> (f64, f64) {
    if rects.iter().any(|r| r.contains(p.0, p.1)) {
        return p;
    }
    rects
        .iter()
        .map(|r| r.clamp(p.0, p.1))
        .min_by(|a, b| {
            let dist = |q: (f64, f64)| (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2);
            dist(*a).total_cmp(&dist(*b))
        })
        .unwrap_or(p)
}
pub fn owner(rects: &[Rect], window: Rect) -> usize {
    rects
        .iter()
        .enumerate()
        .max_by_key(|(i, r)| (r.intersection(window), std::cmp::Reverse(*i)))
        .map_or(0, |(i, _)| i)
}
pub(crate) fn fit_settings_to_monitor(win: &mut crate::window::ManagedWindow, output: Rect) {
    let area = crate::tiling::work_area(output);
    win.resize_client(
        win.width.min(area.w - 24),
        win.height.min(area.h - win.titlebar_h() - 12),
    );
    win.x = win
        .x
        .clamp(area.x, (area.x + area.w - win.width).max(area.x));
    win.y = win
        .y
        .clamp(area.y, (area.y + area.h - win.total_height()).max(area.y));
}
/// Translate the layout so the primary screen's origin is zero. Returns the translation.
pub fn normalize(infos: &mut [Info]) -> (i32, i32) {
    let p = infos.iter().position(|m| m.primary).unwrap_or(0);
    let Some(m) = infos.get(p) else { return (0, 0) };
    let (dx, dy) = (-m.rect.x, -m.rect.y);
    for (i, m) in infos.iter_mut().enumerate() {
        m.primary = i == p;
        m.rect.x += dx;
        m.rect.y += dy;
    }
    (dx, dy)
}

/// Keep touching outputs reachable when a mode change or rotation moves their shared edge.
fn preserve_adjacent_edges(infos: &mut [Info], old: &[Info], primary: usize) {
    let before: Vec<_> = infos
        .iter()
        .map(|m| old.iter().find(|p| p.name == m.name).map(|p| p.rect))
        .collect();
    if !infos
        .iter()
        .zip(&before)
        .any(|(m, p)| p.is_some_and(|p| (p.w, p.h) != (m.rect.w, m.rect.h)))
    {
        return;
    }
    let mut placed = vec![false; infos.len()];
    let mut queue = vec![primary];
    placed[primary] = true;
    let mut i = 0;
    while let Some(&index) = queue.get(i) {
        i += 1;
        let Some(a) = before[index] else { continue };
        let now = infos[index].rect;
        for (j, m) in infos.iter_mut().enumerate() {
            let Some(b) = before[j].filter(|_| !placed[j]) else {
                continue;
            };
            let r = &mut m.rect;
            let y_overlap = a.y < b.y + b.h && b.y < a.y + a.h;
            let x_overlap = a.x < b.x + b.w && b.x < a.x + a.w;
            if y_overlap && (a.x + a.w == b.x || b.x + b.w == a.x) {
                r.x = if a.x < b.x {
                    now.x + now.w
                } else {
                    now.x - r.w
                };
                r.y = now.y + (b.y - a.y).clamp(1 - r.h, now.h - 1);
            } else if x_overlap && (a.y + a.h == b.y || b.y + b.h == a.y) {
                r.y = if a.y < b.y {
                    now.y + now.h
                } else {
                    now.y - r.h
                };
                r.x = now.x + (b.x - a.x).clamp(1 - r.w, now.w - 1);
            } else {
                continue;
            }
            placed[j] = true;
            queue.push(j);
        }
    }
}

/// Maximum bipartite matching; prefer unused CRTCs before disturbing an active one.
pub fn assign_crtcs(candidates: &[Vec<usize>], count: usize) -> Vec<Option<usize>> {
    fn visit(i: usize, c: &[Vec<usize>], owners: &mut [Option<usize>], seen: &mut [bool]) -> bool {
        for &r in &c[i] {
            if r < owners.len() && !seen[r] && owners[r].is_none() {
                seen[r] = true;
                owners[r] = Some(i);
                return true;
            }
        }
        for &r in &c[i] {
            if r >= owners.len() || seen[r] {
                continue;
            }
            seen[r] = true;
            if owners[r].is_some_and(|other| visit(other, c, owners, seen)) {
                owners[r] = Some(i);
                return true;
            }
        }
        false
    }
    let mut owners = vec![None; count];
    for i in 0..candidates.len() {
        visit(i, candidates, &mut owners, &mut vec![false; count]);
    }
    let mut out = vec![None; candidates.len()];
    for (r, i) in owners.into_iter().enumerate() {
        if let Some(i) = i {
            out[i] = Some(r);
        }
    }
    out
}

impl crate::FeatherCompositor {
    pub fn sync_virtual_displays(&mut self) {
        let Some(connectors) = &self.virtual_displays else {
            return;
        };
        let specs = enabled_virtual_connectors(connectors, &self.output_preferences)
            .into_iter()
            .filter_map(|c| Some((c.name.clone(), c.mode?, c.physical_mm)))
            .collect();
        self.sync_monitors(specs);
    }

    pub fn queue_output_change(&mut self, change: Change) {
        if (self.backend.is_drm() || self.virtual_displays.is_some())
            && self.pending_display.is_none()
            && self.system_settings.queued_mode.is_none()
            && self.output_change.is_none()
        {
            self.output_change = Some(change);
        }
    }

    pub fn flush_output_change(&mut self) {
        let Some(change) = &self.output_change else {
            return;
        };
        let name = match change {
            Change::Rotate(name, _) | Change::SetEnabled(name, _) => name,
            Change::VirtualHotplug => {
                self.output_change = None;
                if let Some(connectors) = &mut self.virtual_displays {
                    if let Some(index) = connectors.iter().position(|c| c.name == VIRTUAL_HOTPLUG) {
                        connectors.remove(index);
                    } else {
                        connectors.push(virtual_connector(VIRTUAL_HOTPLUG, 1024, 768, 60000));
                    }
                    self.sync_virtual_displays();
                }
                return;
            }
        };
        if let crate::backend::Backend::Drm(d) = &self.backend {
            if !d.active
                || d.heads
                    .iter()
                    .any(|head| head.name == *name && head.pending)
            {
                return;
            }
        }
        let Some(change) = self.output_change.take() else {
            return;
        };
        if let Err(message) = self.apply_output_change(change) {
            self.system_settings.error = Some(message);
            self.mark_settings_dirty();
            self.needs_redraw = true;
        }
    }

    fn apply_output_change(&mut self, change: Change) -> Result<(), String> {
        let name = match &change {
            Change::Rotate(name, _) | Change::SetEnabled(name, _) => name,
            Change::VirtualHotplug => return Ok(()),
        };
        if !self.display_previews().iter().any(|p| p.name == *name) {
            return Err("Дисплей больше не подключён".into());
        }
        let active = self.monitors.iter().find(|m| m.info.name == *name);
        let placement = active.map(|m| Placement {
            name: name.clone(),
            x: m.info.rect.x,
            y: m.info.rect.y,
            primary: m.info.primary,
        });
        let mut preference = self
            .output_preferences
            .get(name)
            .copied()
            .unwrap_or_default();
        match change {
            Change::Rotate(_, rotation) => {
                if let crate::backend::Backend::Drm(d) = &mut self.backend {
                    d.rotate_connector(name, rotation);
                }
                preference.rotation = rotation;
            }
            Change::SetEnabled(_, enabled) => {
                if !can_set_enabled(active.is_some(), self.monitors.len(), enabled) {
                    return Err("Последний активный дисплей должен оставаться включённым".into());
                }
                if let crate::backend::Backend::Drm(d) = &mut self.backend {
                    if enabled {
                        d.enable_connector(
                            name,
                            preference.rotation,
                            self.display_preference.as_ref(),
                        )?;
                    } else {
                        d.disable_connector(name)?;
                    }
                }
                if !enabled {
                    if let Some(placement) = placement {
                        self.store_monitor_placement(placement);
                    }
                }
                preference.enabled = enabled;
            }
            Change::VirtualHotplug => return Ok(()),
        }
        self.output_preferences.insert(name.clone(), preference);
        if let crate::backend::Backend::Drm(d) = &mut self.backend {
            d.retire_fallbacks(&self.output_preferences);
            self.frame_pending = d.heads.iter().any(|h| h.pending);
            let specs = d.specs();
            self.sync_monitors(specs);
            self.apply_night_shift();
        } else {
            self.sync_virtual_displays();
        }
        self.save_settings();
        Ok(())
    }

    pub fn oriented_primary_size(&self) -> (i32, i32) {
        self.primary_monitor()
            .map_or((self.phys_w, self.phys_h), |m| {
                m.info
                    .rotation
                    .size((m.info.mode.width, m.info.mode.height))
            })
    }
    pub fn display_previews(&self) -> Vec<DisplayPreview> {
        let preview = |name: &str, mode| {
            let active = self.monitors.iter().find(|m| m.info.name == name);
            let preference = self
                .output_preferences
                .get(name)
                .copied()
                .unwrap_or_default();
            DisplayPreview {
                name: name.into(),
                mode: active.map(|m| m.info.mode).or(mode),
                rect: active.map(|m| m.info.rect),
                primary: active.is_some_and(|m| m.info.primary),
                requested: preference.enabled,
                rotation: active.map_or(preference.rotation, |m| m.info.rotation),
            }
        };
        match &self.backend {
            crate::backend::Backend::Drm(d) => d
                .connectors
                .iter()
                .map(|c| preview(&c.spec.name, c.spec.mode))
                .collect(),
            _ if self.virtual_displays.is_some() => self
                .virtual_displays
                .iter()
                .flatten()
                .map(|c| preview(&c.name, c.mode))
                .collect(),
            _ => self
                .monitors
                .iter()
                .map(|m| preview(&m.info.name, Some(m.info.mode)))
                .collect(),
        }
    }

    pub fn monitor_rects(&self) -> Vec<Rect> {
        self.monitors.iter().map(|m| m.info.rect).collect()
    }
    pub fn monitor_at(&self, x: f64, y: f64) -> Rect {
        self.monitors
            .iter()
            .find(|m| m.info.rect.contains(x, y))
            .or_else(|| self.monitors.iter().find(|m| m.info.primary))
            .map(|m| m.info.rect)
            .unwrap_or(Rect {
                x: 0,
                y: 0,
                w: self.shell.screen_w,
                h: self.shell.screen_h,
            })
    }
    pub fn window_monitor(&self, idx: usize) -> Rect {
        let w = &self.windows[idx];
        let rects = self.monitor_rects();
        rects
            .get(owner(
                &rects,
                Rect {
                    x: w.x,
                    y: w.y,
                    w: w.width,
                    h: w.total_height(),
                },
            ))
            .copied()
            .unwrap_or_else(|| self.monitor_at(0.0, 0.0))
    }
    pub fn primary_monitor(&self) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.info.primary)
    }
    /// Reconcile Wayland globals after a DRM rescan (also used by the nested fixture).
    pub fn sync_monitors(&mut self, specs: Vec<(String, Mode, (i32, i32))>) {
        let old: Vec<Info> = self.monitors.iter().map(|m| m.info.clone()).collect();
        let configurable = self.backend.is_drm() || self.virtual_displays.is_some();
        let mut stale = std::mem::take(&mut self.monitors);
        for (name, mode, mm) in specs.into_iter().take(8) {
            let existing = stale
                .iter()
                .position(|m| m.info.name == name)
                .map(|i| stale.remove(i));
            let mut monitor = if let Some(m) = existing {
                m
            } else {
                let output = Output::new(
                    name.clone(),
                    smithay::output::PhysicalProperties {
                        size: mm.into(),
                        subpixel: smithay::output::Subpixel::Unknown,
                        make: "Feather DE".into(),
                        model: name.clone(),
                    },
                );
                let global = output.create_global::<Self>(&self.display_handle);
                let x = self
                    .monitors
                    .iter()
                    .map(|m| m.info.rect.x + m.info.rect.w)
                    .max()
                    .unwrap_or(0);
                let p = self.monitor_preferences.iter().find(|p| p.name == name);
                Monitor {
                    info: Info {
                        name: name.clone(),
                        rect: Rect {
                            x: p.map_or(x, |p| p.x),
                            y: p.map_or(0, |p| p.y),
                            w: 1,
                            h: 1,
                        },
                        mode,
                        primary: p.is_some_and(|p| p.primary),
                        rotation: Rotation::Normal,
                    },
                    output,
                    global,
                }
            };
            monitor.info.mode = mode;
            if !self.monitor_layout_loaded {
                if let Some(p) = self.monitor_preferences.iter().find(|p| p.name == name) {
                    monitor.info.rect.x = p.x;
                    monitor.info.rect.y = p.y;
                }
            }
            if configurable {
                monitor.info.rotation = self
                    .output_preferences
                    .get(&name)
                    .copied()
                    .unwrap_or_default()
                    .rotation;
            }
            (monitor.info.rect.w, monitor.info.rect.h) =
                monitor.info.rotation.logical_size(mode, self.scale_factor);
            self.monitors.push(monitor);
        }
        for m in stale {
            for w in &self.windows {
                if let Some(s) = w.wl_surface() {
                    use smithay::wayland::compositor::{
                        with_surface_tree_downward, TraversalAction,
                    };
                    with_surface_tree_downward(
                        s,
                        (),
                        |_, _, _| TraversalAction::DoChildren(()),
                        |s, _, _| m.output.leave(s),
                        |_, _, _| true,
                    );
                    for (p, _) in smithay::desktop::PopupManager::popups_for_surface(s) {
                        m.output.leave(p.wl_surface());
                    }
                }
            }
            self.display_handle.disable_global::<Self>(m.global.clone());
            self.display_handle.remove_global::<Self>(m.global);
        }
        let is_present = |name: &str| self.monitors.iter().any(|m| m.info.name == name);
        let primary = if self.monitor_layout_loaded {
            old.iter()
                .find(|m| m.primary && is_present(&m.name))
                .map(|m| &m.name)
        } else {
            self.monitor_preferences
                .iter()
                .find(|p| p.primary && is_present(&p.name))
                .map(|p| &p.name)
        };
        let primary = primary.cloned().or_else(|| {
            self.monitors
                .iter()
                .find(|m| m.info.primary)
                .map(|m| m.info.name.clone())
        });
        for monitor in &mut self.monitors {
            monitor.info.primary = primary.as_ref() == Some(&monitor.info.name);
        }
        let initial = !self.monitor_layout_loaded;
        self.monitor_layout_loaded |= !self.monitors.is_empty();
        if initial || self.monitors.iter().map(|m| &m.info).ne(old.iter()) {
            self.finish_monitor_change(&old);
        } else {
            self.refresh_display_settings();
        }
    }
    pub fn finish_monitor_change(&mut self, old: &[Info]) {
        let mut infos: Vec<Info> = self.monitors.iter().map(|m| m.info.clone()).collect();
        let (dx, dy) = normalize(&mut infos);
        let primary = infos.iter().position(|m| m.primary).unwrap_or(0);
        preserve_adjacent_edges(&mut infos, old, primary);
        let mut placed = Vec::new();
        if let Some(m) = infos.get(primary) {
            placed.push(m.rect);
        }
        for (i, m) in infos.iter_mut().enumerate() {
            if i == primary {
                continue;
            }
            if placed.iter().any(|r| m.rect.intersection(*r) > 0) {
                m.rect.x = placed.iter().map(|r| r.x + r.w).max().unwrap_or(0);
                m.rect.y = 0;
            }
            placed.push(m.rect);
        }
        for (m, info) in self.monitors.iter_mut().zip(infos) {
            m.info = info;
            let mode = smithay::output::Mode {
                size: (m.info.mode.width, m.info.mode.height).into(),
                refresh: m.info.mode.refresh,
            };
            m.output.change_current_state(
                Some(mode),
                Some(m.info.rotation.transform()),
                Some(smithay::output::Scale::Fractional(self.scale_factor)),
                Some((m.info.rect.x, m.info.rect.y).into()),
            );
            m.output.set_preferred(mode);
        }
        if let Some(m) = self.primary_monitor() {
            let (output, r, mode) = (m.output.clone(), m.info.rect, m.info.mode);
            self.output = output;
            self.phys_w = mode.width;
            self.phys_h = mode.height;
            self.refresh_mhz = mode.refresh;
            if self.shell.screen_w != r.w || self.shell.screen_h != r.h {
                self.shell.reallocate_buffers(r.w, r.h);
            }
            self.drop_shelf
                .clamp_to_screen((self.shell.screen_w, self.shell.screen_h));
            self.drop_shelf.mark_dirty();
        }
        self.relayout_pip_windows();
        let rects = self.monitor_rects();
        let old_rects: Vec<_> = old.iter().map(|m| m.rect).collect();
        let primary = self.primary_monitor().map(|m| m.info.rect);
        let fit_settings = self.backend.is_drm()
            || self.virtual_displays.is_some()
            || self.monitors.len() > 1
            || old.len() > 1;
        for win in &mut self.windows {
            let previous = old.get(owner(
                &old_rects,
                Rect {
                    x: win.x,
                    y: win.y,
                    w: win.width,
                    h: win.total_height(),
                },
            ));
            if let Some(before) = previous {
                if let Some(after) = self.monitors.iter().find(|m| m.info.name == before.name) {
                    let (tx, ty) = (
                        after.info.rect.x - before.rect.x,
                        after.info.rect.y - before.rect.y,
                    );
                    win.x += tx;
                    win.y += ty;
                    if let Some((x, y, _, _)) = &mut win.saved_rect {
                        *x += tx;
                        *y += ty;
                    }
                }
            }
            let r = Rect {
                x: win.x,
                y: win.y,
                w: win.width,
                h: win.total_height(),
            };
            if !rects.iter().any(|s| s.intersection(r) > 0) {
                if let Some(primary) = primary {
                    win.x = primary.x + 24;
                    win.y = primary.y + crate::theme::TOP_BAR_HEIGHT + 24;
                }
            }
            if fit_settings
                && win.app_id == "builtin.settings"
                && !win.maximized
                && !win.fullscreen
                && win.tiled.is_none()
                && !win.managed_layout
            {
                let target = if self.virtual_displays.is_some() {
                    primary
                } else {
                    previous
                        .and_then(|m| self.monitors.iter().find(|n| n.info.name == m.name))
                        .map(|m| m.info.rect)
                        .or(primary)
                };
                if let Some(r) = target {
                    fit_settings_to_monitor(win, r);
                }
            }
        }
        let position = (self.pointer_location.x, self.pointer_location.y);
        let (dx, dy) = old
            .iter()
            .find(|m| m.rect.contains(position.0, position.1))
            .and_then(|m| {
                self.monitors
                    .iter()
                    .find(|n| n.info.name == m.name)
                    .map(|n| (n.info.rect.x - m.rect.x, n.info.rect.y - m.rect.y))
            })
            .unwrap_or((dx, dy));
        self.pointer_location.x += f64::from(dx);
        self.pointer_location.y += f64::from(dy);
        let p = project(&rects, (self.pointer_location.x, self.pointer_location.y));
        self.pointer_location = p.into();
        // A topology change invalidates pointer grabs and scene overlays.
        self.cancel_scene_input();
        self.icon_drag = None;
        self.screenshot_select = None;
        self.mission = None;
        self.shell.mission = None;
        self.shell.close_menus();
        self.animations
            .set_enabled(self.animations.enabled(), &self.windows, &self.shell);
        if let (Some(name), crate::backend::Backend::Drm(d)) = (
            self.monitors
                .iter()
                .find(|m| m.info.primary)
                .map(|m| m.info.name.clone()),
            &mut self.backend,
        ) {
            d.sync_primary(&name);
        }
        self.lock
            .extra_surfaces
            .retain(|(n, _)| self.monitors.iter().any(|m| m.info.name == *n));
        self.refit_monitor_windows();
        self.refresh_output_membership();
        self.sync_layers();
        self.scratch_sync();
        self.space_layout_sync();
        self.refresh_display_settings();
        self.lock_resized();
        self.lock.display_protected = false;
        self.lock.protected_frame = false;
        if let crate::backend::Backend::Winit(b) = &self.backend {
            self.damage_tracker = smithay::backend::renderer::damage::OutputDamageTracker::new(
                b.window_size(),
                1.0,
                smithay::utils::Transform::Flipped180,
            );
        }
        self.pointer_focus_dirty = true;
        self.refresh_focus();
        self.needs_redraw = true;
    }

    fn refresh_display_settings(&mut self) {
        self.refresh_display_choices();
        let previews = self.display_previews();
        self.system_settings.reconcile_displays(&previews);
        for w in self
            .windows
            .iter_mut()
            .filter(|w| w.app_id == "builtin.settings")
        {
            w.settings_ticket = None;
            w.dirty = true;
        }
        self.needs_redraw = true;
    }
    pub fn refit_monitor_windows(&mut self) {
        let rects = self.monitor_rects();
        for w in &mut self.windows {
            if let Some((x, y, width, height)) = &mut w.saved_rect {
                if !rects.iter().any(|r| {
                    r.intersection(Rect {
                        x: *x,
                        y: *y,
                        w: *width,
                        h: *height,
                    }) > 0
                }) {
                    *x = 24;
                    *y = crate::theme::TOP_BAR_HEIGHT + 24;
                }
            }
            let Some(r) = rects
                .get(owner(
                    &rects,
                    Rect {
                        x: w.x,
                        y: w.y,
                        w: w.width,
                        h: w.total_height(),
                    },
                ))
                .copied()
            else {
                continue;
            };
            if w.fullscreen {
                w.x = r.x;
                w.y = r.y;
                w.resize_client(r.w, r.h);
            } else if w.maximized {
                w.fit_maximized(r);
            } else if let Some(tile) = w.tiled {
                w.fit_tile_frame(tile.frame(crate::tiling::work_area(r)));
            } else if !w.managed_layout {
                // Keep the titlebar reachable after a smaller mode or a disconnected screen.
                w.x = w.x.clamp(r.x - w.width + 80, r.x + r.w - 80);
                w.y = w.y.clamp(
                    r.y + if r.x == 0 && r.y == 0 {
                        crate::theme::TOP_BAR_HEIGHT
                    } else {
                        0
                    },
                    (r.y + r.h - 40).max(r.y + crate::theme::TOP_BAR_HEIGHT),
                );
            }
        }
    }
    pub fn refresh_output_membership(&self) {
        use smithay::wayland::compositor::{with_surface_tree_downward, TraversalAction};
        for w in &self.windows {
            let r = Rect {
                x: w.x,
                y: w.y,
                w: w.width,
                h: w.total_height(),
            };
            if let Some(s) = w.wl_surface() {
                for m in &self.monitors {
                    let inside = w.is_visible() && m.info.rect.intersection(r) > 0;
                    with_surface_tree_downward(
                        s,
                        (),
                        |_, _, _| TraversalAction::DoChildren(()),
                        |s, _, _| {
                            if inside {
                                m.output.enter(s)
                            } else {
                                m.output.leave(s)
                            }
                        },
                        |_, _, _| true,
                    );
                    for (p, _) in smithay::desktop::PopupManager::popups_for_surface(s) {
                        if inside {
                            m.output.enter(p.wl_surface())
                        } else {
                            m.output.leave(p.wl_surface())
                        }
                    }
                }
            }
        }
    }
    pub fn select_primary_monitor(&mut self, name: &str) {
        if self.pending_display.is_some() || !self.monitors.iter().any(|m| m.info.name == name) {
            return;
        }
        let old: Vec<Info> = self.monitors.iter().map(|m| m.info.clone()).collect();
        for m in &mut self.monitors {
            m.info.primary = m.info.name == name;
        }
        self.finish_monitor_change(&old);
        self.remember_monitor_layout();
    }
    pub fn position_monitor(&mut self, name: &str, side: Side) {
        if self.pending_display.is_some() {
            return;
        }
        let Some(primary) = self.monitors.iter().position(|m| m.info.primary) else {
            return;
        };
        let Some(selected) = self
            .monitors
            .iter()
            .position(|m| m.info.name == name && !m.info.primary)
        else {
            return;
        };
        let rects = self.monitor_rects();
        if Side::relative_to(rects[selected], rects[primary]) == Some(side) {
            return;
        }
        let target = match position_on_side(&rects, selected, primary, side) {
            Ok(target) => target,
            Err(error) => {
                self.system_settings.error = Some(error.message().into());
                return;
            }
        };
        let old: Vec<Info> = self.monitors.iter().map(|m| m.info.clone()).collect();
        for (monitor, rect) in self.monitors.iter_mut().zip(target) {
            monitor.info.rect = rect;
        }
        self.finish_monitor_change(&old);
        self.remember_monitor_layout();
    }
    fn remember_monitor_layout(&mut self) {
        let mut placements = Vec::with_capacity(self.monitors.len());
        for m in &self.monitors {
            let p = Placement {
                name: m.info.name.clone(),
                x: m.info.rect.x,
                y: m.info.rect.y,
                primary: m.info.primary,
            };
            placements.push(p);
        }
        for placement in placements {
            self.store_monitor_placement(placement);
        }
        // A previously unplugged primary must not take the role away on reconnection.
        let primary = self.primary_monitor().map(|m| m.info.name.clone());
        for p in &mut self.monitor_preferences {
            p.primary = Some(&p.name) == primary.as_ref();
        }
        self.monitor_preferences.truncate(16);
        self.save_settings();
    }

    fn store_monitor_placement(&mut self, placement: Placement) {
        if let Some(old) = self
            .monitor_preferences
            .iter_mut()
            .find(|p| p.name == placement.name)
        {
            *old = placement;
        } else {
            self.monitor_preferences.push(placement);
        }
    }
}
fn install_display_checks(
    state: &mut crate::FeatherCompositor,
    mode: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::system_settings::{Action, Page};
    use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
    use std::time::Duration;

    const FIRST: &str = "Feather-Display-1";
    const SECOND: &str = "Virtual-2";
    if state.virtual_displays.is_none() {
        return Err("display settings check requires --windowed --virtual-displays".into());
    }
    fn preview(s: &crate::FeatherCompositor, name: &str) -> DisplayPreview {
        s.display_previews()
            .into_iter()
            .find(|p| p.name == name)
            .expect("connected display")
    }
    fn point(
        s: &crate::FeatherCompositor,
        predicate: impl Fn(&Action) -> bool,
    ) -> Option<(f32, f32)> {
        let w = s.windows.iter().find(|w| w.app_id == "builtin.settings")?;
        s.system_settings.debug_point(
            w.width as f32,
            w.height as f32,
            &s.settings_context(),
            predicate,
        )
    }
    fn click(s: &mut crate::FeatherCompositor, predicate: impl Fn(&Action) -> bool) {
        let win = s
            .windows
            .iter()
            .find(|w| w.app_id == "builtin.settings")
            .unwrap();
        let (w, h) = (win.width as f32, win.height as f32);
        let (left, top) = (f64::from(win.x), f64::from(win.y + win.titlebar_h()));
        for _ in 0..32 {
            let (x, y) = point(s, &predicate).expect("display settings control");
            if (20.0..h - 12.0).contains(&y) {
                let (gx, gy) = (left + f64::from(x), top + f64::from(y));
                assert!(
                    s.primary_monitor().unwrap().info.rect.contains(gx, gy)
                        && s.system_settings
                            .hit(x, y, w, h, &s.settings_context())
                            .as_ref()
                            .is_some_and(&predicate),
                    "display control is clickable on screen after scrolling at {w}×{h}"
                );
                s.debug_pointer_motion(gx, gy);
                if s.shell.toast_contains(gx, gy) {
                    // Dismiss the fixture's welcome toast through the same input path as a user.
                    assert!(s.shell.toasts.iter().all(|toast| toast.id == 0));
                    eprintln!("[feather-display-check] welcome toast covered ({gx}, {gy})");
                    s.debug_pointer_button(0x110, true);
                    s.debug_pointer_button(0x110, false);
                    assert!(!s.shell.toast_contains(gx, gy));
                    continue;
                }
                assert!(
                    !s.dock_interactive()
                        || (!s.shell.dock_contains(gx, gy)
                            && s.shell.dock_target_at(gx, gy).is_none()),
                    "Dock must not own an on-screen Settings control at ({gx}, {gy})"
                );
                s.debug_pointer_button(0x110, true);
                s.debug_pointer_button(0x110, false);
                return;
            }
            let notch = if y < 20.0 { -120.0 } else { 120.0 };
            assert!(
                s.scroll_system_settings(w, h, None, Some(notch)),
                "scroll reached its limit before display control at y={y} became visible in {w}×{h}"
            );
        }
        panic!("display control stayed outside the viewport after scrolling");
    }
    fn select(s: &mut crate::FeatherCompositor, name: &str) {
        click(s, |a| matches!(a, Action::SelectDisplay(n) if n == name));
        assert_eq!(s.system_settings.selected_display.as_deref(), Some(name));
    }
    fn enabled(s: &mut crate::FeatherCompositor, name: &str, value: bool) {
        click(
            s,
            |a| matches!(a, Action::OutputChange(Change::SetEnabled(n, on)) if n == name && *on == value),
        );
    }
    fn toggle_hotplug(s: &mut crate::FeatherCompositor) {
        click(s, |a| {
            matches!(a, Action::OutputChange(Change::VirtualHotplug))
        });
    }

    if matches!(
        mode,
        "displays-arrangement" | "displays-arrangement-restore"
    ) {
        let restore = mode == "displays-arrangement-restore";
        fn side_state(s: &crate::FeatherCompositor, side: Side) -> (bool, bool) {
            let win = s
                .windows
                .iter()
                .find(|w| w.app_id == "builtin.settings")
                .unwrap();
            s.system_settings
                .debug_display_side_state(
                    win.width as f32,
                    win.height as f32,
                    &s.settings_context(),
                    side,
                )
                .expect("side segment for a selected secondary display")
        }
        fn assert_side(s: &crate::FeatherCompositor, name: &str, side: Side) {
            let primary = preview(s, FIRST).rect.unwrap();
            let chosen = preview(s, name).rect.unwrap();
            match side {
                Side::Left => assert_eq!((chosen.x + chosen.w, chosen.y), (primary.x, primary.y)),
                Side::Right => assert_eq!((chosen.x, chosen.y), (primary.x + primary.w, primary.y)),
                Side::Above => assert_eq!((chosen.x, chosen.y + chosen.h), (primary.x, primary.y)),
                Side::Below => assert_eq!((chosen.x, chosen.y), (primary.x, primary.y + primary.h)),
            }
            assert_eq!(side_state(s, side), (true, false));
            let win = s
                .windows
                .iter()
                .find(|w| w.app_id == "builtin.settings")
                .unwrap();
            if s.monitors.len() == 3 {
                for (i, connector) in [FIRST, SECOND, VIRTUAL_HOTPLUG].into_iter().enumerate() {
                    assert_eq!(
                        s.system_settings.debug_display_numbers(
                            win.width as f32,
                            win.height as f32,
                            &s.settings_context(),
                            connector
                        ),
                        [(i + 1, i == 0); 2],
                        "preview and legend identify the same output through moves and reconnects"
                    );
                }
            }
            let primary_tile =
                point(s, |a| matches!(a, Action::SelectDisplay(n) if n == FIRST)).unwrap();
            let chosen_tile =
                point(s, |a| matches!(a, Action::SelectDisplay(n) if n == name)).unwrap();
            assert!(
                match side {
                    Side::Left => chosen_tile.0 < primary_tile.0,
                    Side::Right => chosen_tile.0 > primary_tile.0,
                    Side::Above => chosen_tile.1 < primary_tile.1,
                    Side::Below => chosen_tile.1 > primary_tile.1,
                },
                "preview follows the output rectangle for {side:?}"
            );
        }
        fn move_to(s: &mut crate::FeatherCompositor, name: &str, side: Side) {
            assert_eq!(side_state(s, side), (false, true));
            click(
                s,
                |a| matches!(a, Action::PositionMonitor(n, dir) if n == name && *dir == side),
            );
        }
        fn prepare_capture(
            s: &mut crate::FeatherCompositor,
            file: &str,
        ) -> Option<std::path::PathBuf> {
            let dir = std::env::var_os("FEATHER_DEBUG_MONITOR_DIR")?;
            let win = s
                .windows
                .iter()
                .find(|w| w.app_id == "builtin.settings")
                .unwrap();
            s.scroll_system_settings(win.width as f32, win.height as f32, Some(-4096.0), None);
            Some(std::path::PathBuf::from(dir).join(file))
        }

        let mut step = 0;
        let mut capture = None;
        state.loop_handle.insert_source(
            Timer::from_duration(Duration::from_millis(900)),
            move |_, _, s| {
                if capture.is_some() {
                    let win = s
                        .windows
                        .iter()
                        .find(|w| w.app_id == "builtin.settings")
                        .unwrap();
                    if win.dirty || win.settings_ticket.is_some() {
                        return TimeoutAction::ToDuration(Duration::from_millis(32));
                    }
                    s.screenshot_request = capture.take();
                    s.needs_redraw = true;
                    return TimeoutAction::ToDuration(Duration::from_millis(320));
                }
                match (restore, step) {
                    (_, 0) => s.apply_system_setting(Action::Page(Page::Displays)),
                    (true, 1) => {
                        select(s, SECOND);
                        assert_side(s, SECOND, Side::Above);
                        toggle_hotplug(s);
                    }
                    (true, 2) => {
                        assert_eq!(s.monitors.len(), 3);
                        select(s, SECOND);
                        assert_side(s, SECOND, Side::Above);
                        assert_eq!(side_state(s, Side::Below), (false, false));
                        select(s, VIRTUAL_HOTPLUG);
                        assert_side(s, VIRTUAL_HOTPLUG, Side::Below);
                        eprintln!("[feather-display-arrangement-check] restored: ok");
                        return TimeoutAction::Drop;
                    }
                    (false, 1) => toggle_hotplug(s),
                    (false, 2) => {
                        assert_eq!(s.monitors.len(), 3);
                        select(s, SECOND);
                        assert_side(s, SECOND, Side::Right);
                        let middle = preview(s, SECOND).rect.unwrap();
                        assert_eq!(
                            preview(s, VIRTUAL_HOTPLUG).rect.unwrap().x,
                            middle.x + middle.w
                        );
                        capture = prepare_capture(s, "arrangement-before.png");
                    }
                    (false, 3) => move_to(s, SECOND, Side::Left),
                    (false, 4) => {
                        assert_side(s, SECOND, Side::Left);
                        let base = preview(s, FIRST).rect.unwrap();
                        let third = preview(s, VIRTUAL_HOTPLUG).rect.unwrap();
                        assert_eq!((third.x, third.y), (base.x + base.w, base.y));
                        assert_eq!(side_state(s, Side::Right), (false, false));
                        capture = prepare_capture(s, "arrangement-after.png");
                    }
                    (false, 5) => move_to(s, SECOND, Side::Below),
                    (false, 6) => {
                        assert_side(s, SECOND, Side::Below);
                        select(s, VIRTUAL_HOTPLUG);
                        move_to(s, VIRTUAL_HOTPLUG, Side::Above);
                    }
                    (false, 7) => {
                        assert_side(s, VIRTUAL_HOTPLUG, Side::Above);
                        select(s, SECOND);
                        assert_eq!(side_state(s, Side::Above), (false, false));
                        move_to(s, SECOND, Side::Right);
                    }
                    (false, 8) => {
                        assert_side(s, SECOND, Side::Right);
                        select(s, VIRTUAL_HOTPLUG);
                        move_to(s, VIRTUAL_HOTPLUG, Side::Below);
                    }
                    (false, 9) => {
                        assert_side(s, VIRTUAL_HOTPLUG, Side::Below);
                        select(s, SECOND);
                        assert_eq!(side_state(s, Side::Below), (false, false));
                        move_to(s, SECOND, Side::Above);
                    }
                    (false, 10) => {
                        assert_side(s, SECOND, Side::Above);
                        capture = prepare_capture(s, "arrangement-final.png");
                    }
                    (false, 11) => {
                        eprintln!("[feather-display-arrangement-check] complete: ok");
                        return TimeoutAction::Drop;
                    }
                    _ => unreachable!(),
                }
                step += 1;
                TimeoutAction::ToDuration(Duration::from_millis(320))
            },
        )?;
        return Ok(());
    }

    let restore = mode == "displays-restore";
    let mut step = 0;
    state.loop_handle.insert_source(Timer::from_duration(Duration::from_millis(900)), move |_, _, s| {
        if restore {
            let first = preview(s, FIRST);
            assert!(first.requested && first.primary);
            let second = preview(s, SECOND);
            assert!(!second.requested && second.rect.is_none());
            assert_eq!(second.rotation, Rotation::Left);
            eprintln!("[feather-display-check] restored: ok");
            return TimeoutAction::Drop;
        }
        match step {
            0 => {
                s.apply_system_setting(Action::Page(Page::Desktop));
                let win = s.windows.iter().find(|w| w.app_id == "builtin.settings").unwrap();
                let (w, h) = (win.width as f32, win.height as f32);
                assert!(s.scroll_system_settings(w, h, None, Some(12.0)));
                assert_eq!(s.system_settings.scroll, 36.0, "other pages keep the old wheel step");
                s.apply_system_setting(Action::Page(Page::Displays));
                assert!(s.scroll_system_settings(w, h, Some(10.0), Some(120.0)));
                assert_eq!(s.system_settings.scroll, 30.0, "continuous input takes precedence");
            }
            1 => select(s, SECOND),
            2..=5 => {
                let i = step - 2;
                let expected = [Rotation::Normal, Rotation::Right, Rotation::Inverted, Rotation::Left];
                assert_eq!(preview(s, SECOND).rotation, expected[i]);
                let rotation = expected[(i + 1) % expected.len()];
                click(s, |a| matches!(a, Action::OutputChange(Change::Rotate(n, r)) if n == SECOND && *r == rotation));
            }
            6 => {
                assert_eq!(preview(s, SECOND).rotation, Rotation::Normal);
                enabled(s, SECOND, false);
            }
            7 => {
                assert!(preview(s, SECOND).rect.is_none());
                assert_eq!(s.monitors.len(), 1);
                assert_eq!(s.system_settings.selected_display.as_deref(), Some(SECOND));
                click(s, |a| matches!(a, Action::OutputChange(Change::Rotate(n, Rotation::Left)) if n == SECOND));
            }
            8 => enabled(s, SECOND, true),
            9 => {
                let second = preview(s, SECOND);
                assert_eq!(second.rotation, Rotation::Left);
                let rect = second.rect.unwrap();
                assert!(rect.h > rect.w);
                assert_eq!(s.monitors.iter().find(|m| m.info.name == SECOND).unwrap().output.current_transform(), Transform::_270);
                toggle_hotplug(s);
            }
            10 => {
                assert_eq!(s.monitors.len(), 3);
                enabled(s, SECOND, false);
            }
            11 => {
                select(s, FIRST);
                enabled(s, FIRST, false);
            }
            12 => {
                assert_eq!(s.primary_monitor().unwrap().info.name, VIRTUAL_HOTPLUG);
                select(s, VIRTUAL_HOTPLUG);
                assert!(point(s, |a| matches!(a, Action::OutputChange(Change::SetEnabled(_, false)))).is_none());
                toggle_hotplug(s);
            }
            13 => {
                assert!(s.system_settings.selected_display.is_none());
                let first = preview(s, FIRST);
                assert!(first.rect.is_some() && !first.requested);
                enabled(s, FIRST, true);
            }
            14 => toggle_hotplug(s),
            15 => {
                assert_eq!(s.monitors.len(), 2);
                assert!(preview(s, FIRST).requested);
                toggle_hotplug(s);
            }
            16 => {
                assert_eq!(s.monitors.len(), 1);
                assert!(preview(s, FIRST).primary);
                assert!(!preview(s, SECOND).requested);
                click(s, |a| matches!(a, Action::OutputChange(Change::Rotate(n, Rotation::Right)) if n == FIRST));
            }
            17 => {
                let info = &s.primary_monitor().unwrap().info;
                let (w, h) = Rotation::Right.logical_size(info.mode, s.scale_factor);
                assert_eq!(info.rotation, Rotation::Right);
                assert_eq!((info.rect.w, info.rect.h), (w, h));
                assert_eq!((s.shell.screen_w, s.shell.screen_h), (w, h));
                let trash = crate::shell::DockTarget::Trash;
                let (x, y, size) = s.shell.dock_slot_global(trash).expect("Dock item on a portrait output");
                let (x, y) = (f64::from(x + size / 2.0), f64::from(y + size / 2.0));
                assert!(info.rect.contains(x, y));
                assert_eq!(s.shell.dock_target_at(x, y).map(|(target, _)| target), Some(trash));
                if let Some(dir) = std::env::var_os("FEATHER_DEBUG_MONITOR_DIR") {
                    s.screenshot_request = Some(std::path::PathBuf::from(dir).join("portrait.png"));
                    s.needs_redraw = true;
                }
            }
            18 => {
                click(s, |a| matches!(a, Action::OutputChange(Change::Rotate(n, Rotation::Normal)) if n == FIRST));
            }
            19 => {
                assert_eq!(preview(s, FIRST).rotation, Rotation::Normal);
                eprintln!("[feather-display-check] complete: ok");
                return TimeoutAction::Drop;
            }
            _ => unreachable!(),
        }
        step += 1;
        TimeoutAction::ToDuration(Duration::from_millis(230))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_output_reconnects_the_group_without_moving_primary() {
        let primary = Rect {
            x: 120,
            y: 80,
            w: 800,
            h: 600,
        };
        let secondary = Rect {
            x: 920,
            y: 80,
            w: 500,
            h: 400,
        };
        let third = Rect {
            x: 1420,
            y: 80,
            w: 350,
            h: 300,
        };
        let fourth = Rect {
            x: 1770,
            y: 80,
            ..third
        };
        let old = [primary, secondary, third, fourth];
        let arranged = position_on_side(&old, 1, 0, Side::Left).unwrap();
        assert_eq!(
            arranged,
            [
                primary,
                Rect {
                    x: -380,
                    ..secondary
                },
                Rect { x: 920, ..third },
                Rect { x: 1270, ..fourth },
            ]
        );
        assert_eq!(
            position_on_side(&arranged, 1, 0, Side::Right),
            Err(PositionError::Occupied)
        );
        let above = position_on_side(&arranged, 1, 0, Side::Above).unwrap();
        assert_eq!(
            above[1],
            Rect {
                x: 120,
                y: -320,
                ..secondary
            }
        );
        assert_eq!(above[2..], arranged[2..]);
    }

    #[test]
    fn crtcs_are_unique_and_flexible_connectors_do_not_starve_restricted_ones() {
        assert_eq!(
            assign_crtcs(&[vec![0, 1], vec![0]], 2),
            vec![Some(1), Some(0)]
        );
        assert_eq!(
            assign_crtcs(&[vec![1, 0], vec![0]], 2),
            vec![Some(1), Some(0)]
        );
        assert_eq!(
            assign_crtcs(&[vec![0], vec![0], vec![]], 1),
            vec![Some(0), None, None]
        );
    }
    #[test]
    fn pointer_projects_to_real_outputs_instead_of_desktop_gaps() {
        let rs = [
            Rect {
                x: -1280,
                y: 200,
                w: 1280,
                h: 720,
            },
            Rect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
        ];
        assert_eq!(project(&rs, (-20.0, 100.0)), (0.0, 100.0));
        assert_eq!(project(&rs, (-900.0, 400.0)), (-900.0, 400.0));
        assert_eq!(project(&rs, (-2000.0, 1000.0)), (-1280.0, 919.0));
        assert_eq!(
            owner(
                &rs,
                Rect {
                    x: -100,
                    y: 300,
                    w: 600,
                    h: 500
                }
            ),
            1
        );
        assert_eq!(
            owner(
                &rs,
                Rect {
                    x: -600,
                    y: 300,
                    w: 700,
                    h: 500
                }
            ),
            0
        );
    }
    #[test]
    fn primary_change_preserves_relative_positions_and_negative_coordinates() {
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh: 60000,
        };
        let mut ms = vec![
            Info {
                name: "A".into(),
                rect: Rect {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                mode,
                primary: false,
                rotation: Rotation::Normal,
            },
            Info {
                name: "B".into(),
                rect: Rect {
                    x: 1920,
                    y: -200,
                    w: 1280,
                    h: 720,
                },
                mode,
                primary: true,
                rotation: Rotation::Normal,
            },
        ];
        assert_eq!(normalize(&mut ms), (-1920, 200));
        assert_eq!(ms[1].rect.x, 0);
        assert_eq!(ms[0].rect.x, -1920);
        assert_eq!(ms[0].rect.y, 200);
        assert_eq!(normalize(&mut ms), (0, 0));
    }

    #[test]
    fn rotations_use_native_modes_with_oriented_logical_geometry() {
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh: 60000,
        };
        for (rotation, (degrees, expected, transform)) in Rotation::ALL.into_iter().zip([
            (0, (1280, 720), Transform::Normal),
            (90, (720, 1280), Transform::_90),
            (180, (1280, 720), Transform::_180),
            (270, (720, 1280), Transform::_270),
        ]) {
            assert_eq!(Rotation::from_degrees(degrees), Some(rotation));
            assert_eq!(rotation.logical_size(mode, 1.5), expected);
            assert_eq!(rotation.transform(), transform);
        }
        assert_eq!(Rotation::from_degrees(360), None);
    }

    #[test]
    fn rotating_the_primary_keeps_neighboring_outputs_reachable() {
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh: 60000,
        };
        let old: Vec<_> = (0..3)
            .map(|i| Info {
                name: format!("DP-{i}"),
                rect: Rect {
                    x: 1920 * i,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                mode,
                primary: i == 0,
                rotation: Rotation::Normal,
            })
            .collect();
        let mut rotated = old.clone();
        (rotated[0].rect.w, rotated[0].rect.h) = Rotation::Right.logical_size(mode, 1.0);
        preserve_adjacent_edges(&mut rotated, &old, 0);
        assert_eq!(rotated[1].rect.x, 1080);
        assert_eq!(rotated[2].rect.x, 3000);
    }

    #[test]
    fn virtual_hotplug_keeps_user_preferences_and_protects_the_last_active_output() {
        let mut connectors = virtual_connectors(1440, 900, 60000);
        let mut prefs = Preferences::new();
        let first = &connectors[0].name;
        prefs.insert(
            first.clone(),
            Preference {
                enabled: false,
                rotation: Rotation::Right,
            },
        );
        prefs.insert(
            connectors[1].name.clone(),
            Preference {
                enabled: false,
                ..Default::default()
            },
        );
        assert_eq!(
            enabled_virtual_connectors(&connectors, &prefs)[0].name,
            *first
        );
        assert!(!can_set_enabled(true, 1, false));
        assert!(can_set_enabled(true, 1, true));

        let first = first.clone();
        connectors.push(virtual_connector(VIRTUAL_HOTPLUG, 1024, 768, 60000));
        assert_eq!(
            enabled_virtual_connectors(&connectors, &prefs)[0].name,
            VIRTUAL_HOTPLUG
        );
        let third = connectors.pop().unwrap();
        prefs.get_mut(&first).unwrap().enabled = true;
        connectors.push(third);
        let active = enabled_virtual_connectors(&connectors, &prefs);
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].name, first);
        assert_eq!(prefs[&first].rotation, Rotation::Right);
        assert!(can_set_enabled(true, active.len(), false));
    }

    #[test]
    fn portrait_virtual_output_fits_host_window_without_stretching() {
        let rect = Rect {
            x: 0,
            y: 0,
            w: 900,
            h: 1440,
        };
        let (viewport, scale) = virtual_viewport(rect, (1440, 900));
        assert_eq!(
            viewport,
            Rect {
                x: 438,
                y: 0,
                w: 563,
                h: 900
            }
        );
        assert_eq!(scale, 0.625);
    }
}

/// End-to-end scenarios operate only inside the owned nested compositor.
pub fn install_checks(
    state: &mut crate::FeatherCompositor,
) -> Result<(), Box<dyn std::error::Error>> {
    let Ok(mode) = std::env::var("FEATHER_DEBUG_MONITORS") else {
        return Ok(());
    };
    if state.backend.is_drm() || !state.debug_input_only {
        return Err("monitor check requires isolated nested input".into());
    }
    fn at(
        s: &crate::FeatherCompositor,
        ms: u64,
        mut f: impl FnMut(&mut crate::FeatherCompositor) + 'static,
    ) -> Result<(), Box<dyn std::error::Error>> {
        s.loop_handle.insert_source(
            smithay::reexports::calloop::timer::Timer::from_duration(
                std::time::Duration::from_millis(ms),
            ),
            move |_, _, s| {
                f(s);
                smithay::reexports::calloop::timer::TimeoutAction::Drop
            },
        )?;
        Ok(())
    }
    if matches!(
        mode.as_str(),
        "displays" | "displays-restore" | "displays-arrangement" | "displays-arrangement-restore"
    ) {
        return install_display_checks(state, &mode);
    }
    fn add(s: &mut crate::FeatherCompositor) {
        let mode = s.monitors.first().unwrap().info.mode;
        s.sync_monitors(vec![
            ("Feather-Display-1".into(), mode, (600, 340)),
            ("Virtual-2".into(), mode, (520, 290)),
        ]);
    }
    fn preview(s: &mut crate::FeatherCompositor, name: Option<&str>, file: &str) {
        s.preview_monitor = name.map(str::to_owned);
        if let crate::backend::Backend::Winit(b) = &s.backend {
            s.damage_tracker = smithay::backend::renderer::damage::OutputDamageTracker::new(
                b.window_size(),
                1.0,
                smithay::utils::Transform::Flipped180,
            );
        }
        if let Some(dir) = std::env::var_os("FEATHER_DEBUG_MONITOR_DIR") {
            s.screenshot_request = Some(std::path::PathBuf::from(dir).join(file));
        }
        s.needs_redraw = true;
    }
    fn terminal(s: &crate::FeatherCompositor) -> usize {
        s.windows
            .iter()
            .position(|w| w.app_id == "feather-terminal" && w.mapped)
            .expect("owned terminal mapped")
    }
    fn maximize(s: &mut crate::FeatherCompositor, on: bool) {
        use smithay::wayland::shell::xdg::XdgShellHandler;
        let t = s.windows[terminal(s)].toplevel().unwrap().clone();
        if on {
            s.maximize_request(t)
        } else {
            s.unmaximize_request(t)
        }
    }
    fn fullscreen(s: &mut crate::FeatherCompositor, on: bool) {
        use smithay::wayland::shell::xdg::XdgShellHandler;
        let t = s.windows[terminal(s)].toplevel().unwrap().clone();
        if on {
            s.fullscreen_request(t, None)
        } else {
            s.unfullscreen_request(t)
        }
    }
    at(state, 400, add)?;
    if mode == "restore" {
        at(state, 1200, |s| {
            assert_eq!(s.primary_monitor().unwrap().info.name, "Virtual-2");
            assert!(s
                .monitors
                .iter()
                .any(|m| !m.info.primary && m.info.rect.x > 0));
            eprintln!("[feather-monitor-check] restored: ok");
        })?;
        return Ok(());
    }
    if mode == "external" {
        at(state, 1800, |s| {
            let r = s
                .monitors
                .iter()
                .find(|m| m.info.name == "Virtual-2")
                .unwrap()
                .info
                .rect;
            s.debug_pointer_motion((r.x + 100) as f64, (r.y + 100) as f64);
        })?;
        at(state, 2100, |s| {
            s.debug_pointer_button(0x110, true);
            s.debug_pointer_button(0x110, false);
        })?;
        at(state, 2600, |s| {
            assert!(s.lock.active);
            assert_eq!(s.lock.extra_surfaces.len(), 2);
            preview(s, Some("Virtual-2"), "external-secondary.png");
            eprintln!("[feather-monitor-check] external surfaces: ok");
        })?;
        at(state, 4800, |s| {
            assert!(
                s.lock.active && !s.lock.external(),
                "owner death stays locked"
            );
            preview(s, Some("Virtual-2"), "external-fallback.png");
            eprintln!("[feather-monitor-check] complete: ok");
        })?;
        return Ok(());
    }
    at(state, 1200, |s| {
        let i = terminal(s);
        let (x, y) = (s.windows[i].x + 120, s.windows[i].y + 80);
        let r = s
            .monitors
            .iter()
            .find(|m| m.info.name == "Virtual-2")
            .unwrap()
            .info
            .rect;
        s.debug_pointer_motion(x as f64, y as f64);
        // Feather Terminal requests CSD: move through the compositor's Super+drag,
        // rather than assuming it has a server-side titlebar.
        s.debug_keyboard_key(125, true);
        s.debug_pointer_button(0x110, true);
        assert!(
            s.active_drag.is_some(),
            "Super+drag starts on the owned client"
        );
        s.debug_pointer_motion((r.x + 180) as f64, (r.y + 100) as f64);
        s.debug_pointer_button(0x110, false);
        s.debug_keyboard_key(125, false);
        assert_eq!(s.window_monitor(terminal(s)), r);
        maximize(s, true);
    })?;
    at(state, 2400, |s| {
        let i = terminal(s);
        let r = s.window_monitor(i);
        let w = &s.windows[i];
        assert!(w.maximized);
        assert_eq!((w.x, w.y, w.width, w.total_height()), (r.x, r.y, r.w, r.h));
        // A Dock change leaves a window maximized on another monitor where it is
        s.refit_maximized_windows();
        let w = &s.windows[i];
        assert_eq!((w.x, w.y), (r.x, r.y));
        fullscreen(s, true);
        eprintln!("[feather-monitor-check] drag and maximize: ok");
    })?;
    at(state, 3200, |s| {
        let i = terminal(s);
        let r = s.window_monitor(i);
        let w = &s.windows[i];
        assert!(w.fullscreen);
        assert_eq!((w.x, w.y, w.width, w.height), (r.x, r.y, r.w, r.h));
        preview(s, Some("Virtual-2"), "secondary.png");
    })?;
    at(state, 3800, |s| {
        fullscreen(s, false);
        maximize(s, false);
    })?;
    at(state, 4300, |s| {
        s.apply_system_setting(crate::system_settings::Action::PositionMonitor(
            "Virtual-2".into(),
            Side::Left,
        ));
    })?;
    at(state, 4800, |s| {
        let i = terminal(s);
        let w = &s.windows[i];
        assert!(w.x < 0, "window follows monitor moved left");
        assert!(
            s.surface_under_pointer((w.x + 100) as f64, (w.y + w.titlebar_h() + 50) as f64)
                .is_some(),
            "negative global pointer reaches client"
        );
        s.apply_system_setting(crate::system_settings::Action::PrimaryMonitor(
            "Virtual-2".into(),
        ));
        eprintln!("[feather-monitor-check] negative coordinates and primary: ok");
    })?;
    at(state, 5600, |s| {
        assert_eq!(s.primary_monitor().unwrap().info.name, "Virtual-2");
        s.apply_system_setting(crate::system_settings::Action::Page(
            crate::system_settings::Page::Displays,
        ));
        let i = s
            .windows
            .iter()
            .position(|w| w.app_id == "builtin.settings")
            .unwrap();
        let rect = s.window_monitor(i);
        let name = s
            .monitors
            .iter()
            .find(|m| m.info.rect == rect)
            .unwrap()
            .info
            .name
            .clone();
        preview(s, Some(&name), "settings.png");
    })?;
    at(state, 6800, |s| {
        maximize(s, true);
        let m = s
            .monitors
            .iter()
            .find(|m| m.info.name != "Virtual-2")
            .unwrap()
            .info
            .clone();
        // Also exercise a surviving output narrower than the old 640-point shell
        // minimum at scale 2, regardless of how the host sized the nested window.
        let mode = Mode {
            width: m.mode.width.min(1192),
            ..m.mode
        };
        s.sync_monitors(vec![(m.name, mode, (600, 340))]);
        let i = terminal(s);
        let w = &s.windows[i];
        assert_eq!(s.monitors.len(), 1);
        assert!(
            s.window_monitor(i).intersection(Rect {
                x: w.x,
                y: w.y,
                w: w.width,
                h: w.total_height()
            }) > 0
        );
        eprintln!("[feather-monitor-check] disconnect recovers window: ok");
    })?;
    at(state, 7300, |s| {
        let i = terminal(s);
        assert!(s.windows[i].maximized);
        assert_eq!(s.windows[i].x, 0);
        assert_eq!(s.windows[i].width, s.shell.screen_w);
        let actual = s.window_monitor(i);
        assert_eq!((s.shell.screen_w, s.shell.screen_h), (actual.w, actual.h));
        maximize(s, false);
    })?;
    at(state, 7400, add)?;
    at(state, 8000, |s| {
        assert_eq!(s.monitors.len(), 2);
        s.lock_session();
    })?;
    at(state, 8700, |s| {
        preview(s, Some("Virtual-2"), "locked-secondary.png");
    })?;
    at(state, 9400, |s| {
        assert!(s.lock.active);
        assert!(s.surface_under_pointer(100.0, 100.0).is_none());
        let m = s
            .monitors
            .iter()
            .find(|m| !m.info.primary)
            .unwrap()
            .info
            .clone();
        s.sync_monitors(vec![(m.name, m.mode, (600, 340))]);
        assert!(s.lock.active);
    })?;
    at(state, 10000, add)?;
    at(state, 10800, |s| {
        assert!(s.lock.active);
        assert_eq!(s.monitors.len(), 2);
        let name = s
            .monitors
            .iter()
            .find(|m| !m.info.primary)
            .unwrap()
            .info
            .name
            .clone();
        preview(s, Some(&name), "locked-reconnected.png");
        eprintln!("[feather-monitor-check] complete: ok");
    })?;
    Ok(())
}
