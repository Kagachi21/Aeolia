//! DPI/monitor-aware Pill geometry (issue #11).
//!
//! Logical pixels are the source of truth; conversion to physical pixels
//! happens once, at the boundary. The algorithm mirrors the current native
//! (Tauri) `src-tauri/src/geometry.rs` and Electron `src/main/bounds.ts`:
//!   * `islandScale` auto = round(monitorWidthDip / 1920 * 100), clamped 75..=130;
//!   * working-tree Pill 150x36 with no universal height floor
//!     (WS_THICKFRAME is dropped, so the Windows 39 px clamp does not apply);
//!   * centre / left / right anchor, top gap only for `dynamic`, drag offset,
//!     then a clamp that keeps the whole window on the current monitor;
//!   * logical -> physical rounds each field once at the boundary.
//!
//! This module is pure (no Win32 calls) so every geometry outcome is testable
//! without a window. The shell adapter supplies the real monitor + DPI values.

/// Working-tree default (`src/main/settings.ts:119-121`): Pill width 150 px.
pub const PILL_LOGICAL_WIDTH: i64 = 150;
/// Working-tree Pill height: 36 px. Electron drops WS_THICKFRAME
/// (`src/main/main.ts:107-109`, `thinFrame.ts:26-31`) so the Windows 39 px
/// SM_CYMINTRACK clamp does not apply; there is no universal 39 px floor.
pub const PILL_LOGICAL_HEIGHT: i64 = 36;
/// Working-tree `cardWidth` default (`src/main/settings.ts:126`).
pub const CARD_LOGICAL_WIDTH: i64 = 360;
/// Working-tree `animationMs` default (`src/main/settings.ts:116`).
pub const DEFAULT_ANIMATION_MS: i64 = 250;
/// Working-tree `cardWidth` clamp (`src/main/settings.ts:252`): 320..=520.
pub const CARD_WIDTH_MIN: i64 = 320;
pub const CARD_WIDTH_MAX: i64 = 520;
/// `measureCard()` adds the tab strip, measured content and 10 px padding
/// (`src/renderer/renderer.ts:1007`).
pub const TAB_STRIP_LOGICAL_HEIGHT: i64 = 28;
pub const CARD_PADDING: i64 = 10;
/// Extra pill width reserved while a notice/meeting banner overlays it
/// (`src/main/bounds.ts:35`, `src/main/island.ts:129-152`). The banner is a
/// content concern; this geometry input is the only place it changes bounds.
pub const BANNER_EXTRA: i64 = 250;
/// `setOpenHeight()` clamp (`src/main/island.ts:103-109`).
pub const CARD_MIN_HEIGHT: i64 = 72;
pub const CARD_MAX_HEIGHT: i64 = 420;
const AUTO_BASELINE_PX: i64 = 1920;
const SCALE_MIN: i64 = 75;
const SCALE_MAX: i64 = 130;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandPosition {
    Left,
    LeftSide,
    Center,
    Right,
    RightSide,
}

impl IslandPosition {
    pub fn parse(value: &str) -> Self {
        match value {
            "left" => Self::Left,
            "left-side" => Self::LeftSide,
            "right" => Self::Right,
            "right-side" => Self::RightSide,
            _ => Self::Center,
        }
    }
    fn is_left(self) -> bool {
        matches!(self, Self::Left | Self::LeftSide)
    }
    fn is_right(self) -> bool {
        matches!(self, Self::Right | Self::RightSide)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandStyle {
    Dynamic,
    Notched,
}

impl IslandStyle {
    pub fn parse(value: &str) -> Self {
        if value == "notched" {
            Self::Notched
        } else {
            Self::Dynamic
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandScale {
    Auto,
    Fixed(i64),
}

impl IslandScale {
    pub fn parse(value: &str) -> Self {
        if value == "auto" {
            Self::Auto
        } else {
            Self::Fixed(value.parse::<i64>().unwrap_or(100))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeometrySettings {
    pub position: IslandPosition,
    pub style: IslandStyle,
    pub scale: IslandScale,
    pub edge_margin: i64,
    pub offset_x: i64,
    pub offset_y: i64,
    /// `cardWidth` from Appearance (`src/settings/settings.ts:795-801`); the
    /// Expanded card width comes from this value, not a hardcoded constant.
    pub card_width: i64,
    /// `animationMs` from Island (`src/settings/settings.ts:920-922`); kept in
    /// the persisted core settings even though geometry is applied instantly.
    pub animation_ms: i64,
}

impl Default for GeometrySettings {
    fn default() -> Self {
        Self {
            position: IslandPosition::Center,
            style: IslandStyle::Dynamic,
            scale: IslandScale::Auto,
            edge_margin: 4,
            offset_x: 0,
            offset_y: 0,
            card_width: CARD_LOGICAL_WIDTH,
            animation_ms: DEFAULT_ANIMATION_MS,
        }
    }
}

impl GeometrySettings {
    /// Apply the same clamping as the current settings migration: margin
    /// 0..=40, scale 75..=130 (unless auto), cardWidth 320..=520 and an
    /// animation duration from the offered Relaxed/Normal/Quick steps.
    pub fn clamped(mut self) -> Self {
        self.edge_margin = self.edge_margin.clamp(0, 40);
        if let IslandScale::Fixed(pct) = &mut self.scale {
            *pct = (*pct).clamp(SCALE_MIN, SCALE_MAX);
        }
        self.card_width = self.card_width.clamp(CARD_WIDTH_MIN, CARD_WIDTH_MAX);
        // The UI only offers 400/250/120; clamp to that range so an invalid
        // persisted value falls back honestly instead of driving animation.
        self.animation_ms = self.animation_ms.clamp(120, 400);
        self
    }
}

/// Monitor rectangle in logical/DIP pixels. Signed origin is intentional:
/// secondary monitors can sit left of or above the primary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// `islandScale` as a percentage, resolving `auto` against the monitor width.
pub fn effective_scale_pct(settings: &GeometrySettings, monitor_width_dip: i32) -> i64 {
    match settings.scale {
        IslandScale::Auto => {
            let pct = ((monitor_width_dip.max(1) as f64 / AUTO_BASELINE_PX as f64) * 100.0).round()
                as i64;
            pct.clamp(SCALE_MIN, SCALE_MAX)
        }
        IslandScale::Fixed(pct) => pct.clamp(SCALE_MIN, SCALE_MAX),
    }
}

fn scaled(value: i64, scale_pct: i64) -> u32 {
    ((value as f64 * scale_pct as f64 / 100.0).round() as i64).max(1) as u32
}

/// Compute the Pill logical rectangle on the given monitor.
pub fn pill_bounds(settings: &GeometrySettings, monitor: MonitorRect) -> LogicalRect {
    let settings = settings.clamped();
    let scale_pct = effective_scale_pct(&settings, monitor.width);
    let width = scaled(PILL_LOGICAL_WIDTH, scale_pct);
    let height = scaled(PILL_LOGICAL_HEIGHT, scale_pct);
    anchor_bounds(&settings, monitor, width, height)
}

/// Pill bounds while a banner is active: the working tree widens the pill by
/// `BANNER_EXTRA` for the whole banner duration (`main.ts:69-72,601-604`,
/// `island.ts:139-150`). Pure geometry only; no OS state is read. ADR-0007
/// (150x36, non-click-through, egui skipped) is unchanged when no banner is up.
pub fn pill_bounds_with_banner(
    settings: &GeometrySettings,
    monitor: MonitorRect,
    banner_active: bool,
) -> LogicalRect {
    let base = pill_bounds(settings, monitor);
    if !banner_active {
        return base;
    }
    let settings = settings.clamped();
    let scale_pct = effective_scale_pct(&settings, monitor.width);
    let extra = scaled(BANNER_EXTRA, scale_pct) as i32;
    let width = base.width as i32 + extra;
    anchor_bounds(&settings, monitor, width as u32, base.height)
}

/// Expanded Mode rectangle. The height is measured from the active panel's
/// content, plus the tab strip and padding, then clamped to 72..=420 exactly
/// like `setOpenHeight()` (`src/main/island.ts:103-109`). Width comes from
/// `cardWidth`. Anchoring, scale, drag offset and the monitor clamp are the
/// same pure rules as the Pill (ADR-0007), so no giant hardcoded window is
/// possible.
pub fn expanded_bounds(
    settings: &GeometrySettings,
    monitor: MonitorRect,
    measured_content_height: i64,
) -> LogicalRect {
    let settings = settings.clamped();
    let scale_pct = effective_scale_pct(&settings, monitor.width);
    let logical_height = (TAB_STRIP_LOGICAL_HEIGHT + measured_content_height + CARD_PADDING)
        .clamp(CARD_MIN_HEIGHT, CARD_MAX_HEIGHT);
    let width = scaled(settings.card_width, scale_pct);
    let height = scaled(logical_height, scale_pct);
    anchor_bounds(&settings, monitor, width, height)
}

/// Shared anchor + drag + monitor clamp for already-scaled sizes. Both Pill
/// and Expanded use it so their placement rules cannot drift apart.
fn anchor_bounds(settings: &GeometrySettings, monitor: MonitorRect, width: u32, height: u32) -> LogicalRect {
    let margin = settings.edge_margin.max(0) as i32;
    // Tauri geometry.rs uses integer division for the centre anchor.
    let mut x = monitor.x + (monitor.width - width as i32) / 2;
    if settings.position.is_left() {
        x = monitor.x + margin;
    } else if settings.position.is_right() {
        x = monitor.x + monitor.width - width as i32 - margin;
    }

    let top_gap = if settings.style == IslandStyle::Dynamic {
        margin
    } else {
        0
    };
    let mut y = monitor.y + top_gap;

    x = x.saturating_add(settings.offset_x as i32);
    y = y.saturating_add(settings.offset_y as i32);

    // Clamp so the whole window stays on the monitor (signed origins allowed).
    let max_x = monitor.x + monitor.width - width as i32;
    let max_y = monitor.y + monitor.height - height as i32;
    x = x.clamp(monitor.x, max_x.max(monitor.x));
    y = y.clamp(monitor.y, max_y.max(monitor.y));

    LogicalRect { x, y, width, height }
}

/// Logical -> physical conversion. Rounding happens once, at the boundary.
pub fn logical_to_physical(rect: LogicalRect, dpi_scale: f64) -> PhysicalRect {
    let scale = if dpi_scale.is_finite() && dpi_scale > 0.0 {
        dpi_scale
    } else {
        1.0
    };
    PhysicalRect {
        x: (rect.x as f64 * scale).round() as i32,
        y: (rect.y as f64 * scale).round() as i32,
        width: (rect.width as f64 * scale).round().max(1.0) as u32,
        height: (rect.height as f64 * scale).round().max(1.0) as u32,
    }
}

/// Clamp a physical top-left so the whole window stays on its monitor.
#[allow(dead_code)]
pub fn clamp_physical(x: i32, y: i32, size: (u32, u32), monitor: (i32, i32, i32, i32)) -> (i32, i32) {
    let (mx, my, mw, mh) = monitor;
    let max_x = mx + mw - size.0 as i32;
    let max_y = my + mh - size.1 as i32;
    (x.clamp(mx, max_x.max(mx)), y.clamp(my, max_y.max(my)))
}

/// Deterministic geometry proof for a rotated monitor (issue #27).
///
/// This is PURE arithmetic. It never queries Windows for DPI or display
/// rotation. At 90/270 degrees the physical extents of both the monitor and
/// the island swap while signed origins are preserved; the result is then
/// clamped to the rotated physical monitor. A Golden Matrix row or self-test
/// step using this function proves the arithmetic only — it is NOT live
/// Windows DPI/rotation verification.
pub fn rotated_physical_rect(
    rect: LogicalRect,
    monitor: MonitorRect,
    dpi_scale: f64,
    rotation_deg: i32,
) -> PhysicalRect {
    let mut out = logical_to_physical(rect, dpi_scale);
    let scale = if dpi_scale.is_finite() && dpi_scale > 0.0 {
        dpi_scale
    } else {
        1.0
    };
    let mut monitor_w = (monitor.width.max(0) as f64 * scale).round().max(1.0) as u32;
    let mut monitor_h = (monitor.height.max(0) as f64 * scale).round().max(1.0) as u32;
    if rotation_deg.rem_euclid(180) == 90 {
        std::mem::swap(&mut out.width, &mut out.height);
        std::mem::swap(&mut monitor_w, &mut monitor_h);
    }
    let monitor_x = (monitor.x as f64 * scale).round() as i32;
    let monitor_y = (monitor.y as f64 * scale).round() as i32;
    let (x, y) = clamp_physical(
        out.x,
        out.y,
        (out.width, out.height),
        (monitor_x, monitor_y, monitor_w as i32, monitor_h as i32),
    );
    out.x = x;
    out.y = y;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: MonitorRect = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };

    #[test]
    fn default_center_pill_is_150x36_and_top_anchored() {
        let rect = pill_bounds(&GeometrySettings::default(), PRIMARY);
        assert_eq!(rect, LogicalRect { x: 885, y: 4, width: 150, height: 36 });
    }

    #[test]
    fn left_and_right_anchors_respect_edge_margin() {
        let base = GeometrySettings::default();
        let left = pill_bounds(&GeometrySettings { position: IslandPosition::Left, ..base }, PRIMARY);
        assert_eq!((left.x, left.y), (4, 4));
        let right = pill_bounds(&GeometrySettings { position: IslandPosition::Right, ..base }, PRIMARY);
        assert_eq!(right.x, 1920 - 150 - 4);
    }

    #[test]
    fn notched_style_removes_the_top_gap() {
        let notched = pill_bounds(
            &GeometrySettings { style: IslandStyle::Notched, ..GeometrySettings::default() },
            PRIMARY,
        );
        assert_eq!(notched.y, 0);
    }

    #[test]
    fn scale_130_scales_all_dimensions() {
        let rect = pill_bounds(
            &GeometrySettings { scale: IslandScale::Fixed(130), ..GeometrySettings::default() },
            PRIMARY,
        );
        assert_eq!(rect.width, 195); // round(150 * 1.3)
        assert_eq!(rect.height, 47); // round(36 * 1.3), no 39 px floor
        assert_eq!(rect.x, (1920 - 195) / 2); // Tauri integer division: 862
    }

    #[test]
    fn auto_scale_resolves_against_monitor_width_and_clamps() {
        let wide = MonitorRect { width: 2560, ..PRIMARY };
        assert_eq!(effective_scale_pct(&GeometrySettings::default(), wide.width), 130);
        let narrow = MonitorRect { width: 1280, ..PRIMARY };
        assert_eq!(effective_scale_pct(&GeometrySettings::default(), narrow.width), 75);
        let wide_rect = pill_bounds(&GeometrySettings::default(), wide);
        assert_eq!(wide_rect.width, 195);
    }

    #[test]
    fn drag_offset_is_clamped_to_the_current_monitor() {
        let monitor = MonitorRect { x: -1920, y: 0, width: 1920, height: 1080 };
        let rect = pill_bounds(
            &GeometrySettings { offset_x: 10_000, offset_y: -10_000, ..GeometrySettings::default() },
            monitor,
        );
        assert_eq!(rect.x, monitor.x + monitor.width - rect.width as i32);
        assert_eq!(rect.y, monitor.y);
    }

    #[test]
    fn logical_to_physical_rounds_once_at_the_boundary() {
        let rect = LogicalRect { x: 885, y: 4, width: 150, height: 36 };
        assert_eq!(
            logical_to_physical(rect, 1.5),
            PhysicalRect { x: 1328, y: 6, width: 225, height: 54 }
        );
        assert_eq!(logical_to_physical(rect, 1.0), PhysicalRect { x: 885, y: 4, width: 150, height: 36 });
    }

    #[test]
    fn clamp_physical_preserves_signed_monitor_origins() {
        assert_eq!(clamp_physical(10_000, -10, (150, 36), (-1920, 0, 1920, 1080)), (-150, 0));
    }

    #[test]
    fn banner_widens_the_pill_by_banner_extra_and_restores_it() {
        let base = pill_bounds(&GeometrySettings::default(), PRIMARY);
        assert_eq!((base.width, base.height), (150, 36));
        let wide = pill_bounds_with_banner(&GeometrySettings::default(), PRIMARY, true);
        assert_eq!((wide.width, wide.height), (400, 36)); // 150 + BANNER_EXTRA 250
        assert_eq!(wide.x, (1920 - 400) / 2); // re-anchored, not pushed off screen
        assert_eq!(wide.y, base.y);
        assert_eq!(pill_bounds_with_banner(&GeometrySettings::default(), PRIMARY, false), base);
    }

    #[test]
    fn expanded_card_is_measured_clamped_and_anchored_like_the_pill() {
        let rect = expanded_bounds(&GeometrySettings::default(), PRIMARY, 204);
        assert_eq!(rect, LogicalRect { x: 780, y: 4, width: 360, height: 242 });
        let stub = expanded_bounds(&GeometrySettings::default(), PRIMARY, 54);
        assert_eq!(stub.height, 92);
    }

    #[test]
    fn expanded_height_is_clamped_to_working_tree_limits() {
        let tiny = expanded_bounds(&GeometrySettings::default(), PRIMARY, -500);
        assert_eq!(tiny.height, 72);
        let huge = expanded_bounds(&GeometrySettings::default(), PRIMARY, 5000);
        assert_eq!(huge.height, 420);
    }

    #[test]
    fn card_width_change_reapplies_expanded_bounds_immediately() {
        let base = GeometrySettings::default();
        let before = expanded_bounds(&base, PRIMARY, 54);
        assert_eq!(before.width, 360);
        assert_eq!(before.x, 780);
        let wider = expanded_bounds(&GeometrySettings { card_width: 520, ..base }, PRIMARY, 54);
        assert_eq!(wider.width, 520);
        assert_eq!(wider.x, (1920 - 520) / 2); // 700, re-anchored
        // Pill geometry is unaffected by cardWidth and keeps the 36 px height.
        let pill = pill_bounds(&GeometrySettings { card_width: 520, ..GeometrySettings::default() }, PRIMARY);
        assert_eq!((pill.width, pill.height), (150, 36));
    }

    #[test]
    fn expanded_respects_scale_and_monitor_clamp() {
        let scaled_rect = expanded_bounds(
            &GeometrySettings { scale: IslandScale::Fixed(130), ..GeometrySettings::default() },
            PRIMARY,
            204,
        );
        assert_eq!(scaled_rect.width, 468);
        assert_eq!(scaled_rect.height, 315);
        assert_eq!(scaled_rect.x, (1920 - 468) / 2);

        let monitor = MonitorRect { x: -1920, y: 0, width: 1920, height: 1080 };
        let clamped = expanded_bounds(
            &GeometrySettings { offset_x: 10_000, offset_y: -10_000, ..GeometrySettings::default() },
            monitor,
            204,
        );
        assert_eq!(clamped.x, monitor.x + monitor.width - clamped.width as i32);
        assert_eq!(clamped.y, monitor.y);
    }

    // Issue #27: deterministic DPI/rotation proofs. These assert pure
    // arithmetic against exact logical/physical rectangles. They do NOT
    // claim that Windows reported these DPI or rotation values.

    #[test]
    fn dpi_125_and_150_convert_the_pill_exactly() {
        let rect = LogicalRect { x: 885, y: 4, width: 150, height: 36 };
        assert_eq!(
            logical_to_physical(rect, 1.25),
            PhysicalRect { x: 1106, y: 5, width: 188, height: 45 }
        );
        assert_eq!(
            logical_to_physical(rect, 1.5),
            PhysicalRect { x: 1328, y: 6, width: 225, height: 54 }
        );
    }

    #[test]
    fn rotated_geometry_swaps_extents_only_at_90_and_270() {
        let rect = LogicalRect { x: 885, y: 4, width: 150, height: 36 };
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        assert_eq!(
            rotated_physical_rect(rect, monitor, 1.0, 0),
            PhysicalRect { x: 885, y: 4, width: 150, height: 36 }
        );
        assert_eq!(
            rotated_physical_rect(rect, monitor, 1.0, 90),
            PhysicalRect { x: 885, y: 4, width: 36, height: 150 }
        );
        assert_eq!(
            rotated_physical_rect(rect, monitor, 1.0, 180),
            PhysicalRect { x: 885, y: 4, width: 150, height: 36 }
        );
        assert_eq!(
            rotated_physical_rect(rect, monitor, 1.0, 270),
            PhysicalRect { x: 885, y: 4, width: 36, height: 150 }
        );
    }

    #[test]
    fn rotated_geometry_clamps_to_the_rotated_physical_monitor() {
        // A 1920x1080 DIP monitor at 125% rotated 90 degrees has physical
        // extents 1350x2400. Force the pill past the right edge to prove the
        // clamp uses the swapped extent, not the unrotated width.
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        let rect = LogicalRect { x: 1500, y: 4, width: 150, height: 36 };
        let got = rotated_physical_rect(rect, monitor, 1.25, 90);
        assert_eq!((got.width, got.height), (45, 188));
        assert_eq!(got.x, 1350 - 45); // 1305, not 2400 - 45
        assert_eq!(got.y, 5);
    }
}
