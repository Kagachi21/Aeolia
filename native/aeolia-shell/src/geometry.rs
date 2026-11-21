//! DPI/monitor-aware Pill geometry (issue #11).
//!
//! Logical pixels are the source of truth; conversion to physical pixels
//! happens once, at the boundary. The algorithm mirrors the current native
//! (Tauri) `src-tauri/src/geometry.rs` and Electron `src/main/bounds.ts`:
//!   * `islandScale` auto = round(monitorWidthDip / 1920 * 100), clamped 75..=130;
//!   * Pill logical size uses the documented 39 px floor (settings default 36);
//!   * centre / left / right anchor, top gap only for `dynamic`, drag offset,
//!     then a clamp that keeps the whole window on the current monitor;
//!   * logical -> physical rounds each field once at the boundary.
//!
//! This module is pure (no Win32 calls) so every geometry outcome is testable
//! without a window. The shell adapter supplies the real monitor + DPI values.

/// Pill logical width from the current default (`src/main/settings.ts:120`).
pub const PILL_LOGICAL_WIDTH: i64 = 150;
/// Pill effective logical height. Settings default is 36, but the native port
/// floors it at 39 (`src-tauri/src/geometry.rs:89`), matching Electron's
/// frameless-window minimum. This is the "Pill 150x39 logical" target.
pub const PILL_LOGICAL_HEIGHT: i64 = 39;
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
        }
    }
}

impl GeometrySettings {
    /// Apply the same clamping as the current settings migration: margin
    /// 0..=40, scale 75..=130 (unless auto).
    pub fn clamped(mut self) -> Self {
        self.edge_margin = self.edge_margin.clamp(0, 40);
        if let IslandScale::Fixed(pct) = &mut self.scale {
            *pct = (*pct).clamp(SCALE_MIN, SCALE_MAX);
        }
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
    // The 39 px floor is applied to the unscaled height, then scaled once.
    let height = scaled(PILL_LOGICAL_HEIGHT.max(36), scale_pct);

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

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: MonitorRect = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };

    #[test]
    fn default_center_pill_is_150x39_and_top_anchored() {
        let rect = pill_bounds(&GeometrySettings::default(), PRIMARY);
        assert_eq!(rect, LogicalRect { x: 885, y: 4, width: 150, height: 39 });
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
        assert_eq!(rect.height, 51); // round(39 * 1.3)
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
        let rect = LogicalRect { x: 885, y: 4, width: 150, height: 39 };
        assert_eq!(
            logical_to_physical(rect, 1.5),
            PhysicalRect { x: 1328, y: 6, width: 225, height: 59 }
        );
        assert_eq!(logical_to_physical(rect, 1.0), PhysicalRect { x: 885, y: 4, width: 150, height: 39 });
    }

    #[test]
    fn clamp_physical_preserves_signed_monitor_origins() {
        assert_eq!(clamp_physical(10_000, -10, (150, 39), (-1920, 0, 1920, 1080)), (-150, 0));
    }
}
