//! Golden Matrix fixture parsing and exact-string / geometry assertions (issue #11).
//!
//! The fixture is machine-readable JSON. `evaluate_all` recomputes each row's
//! clock/date strings and geometry from its fixture inputs using the same pure
//! modules the runtime uses, then compares against the recorded expectations.
//! The probe is deliberately capable of failing on a wrong string, a wrong
//! geometry outcome, or a wrong state outcome (unit tests prove all three).

use crate::app_state::IslandMode;
use crate::clock::{self, ClockSnapshot};
use crate::geometry::{
    logical_to_physical, IslandPosition, IslandScale, IslandStyle, LogicalRect, MonitorRect,
    PhysicalRect,
};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub struct GoldenMatrix {
    #[allow(dead_code)]
    pub schema: String,
    #[allow(dead_code)]
    pub description: String,
    #[allow(dead_code)]
    pub source_of_truth: SourceOfTruth,
    pub rows: Vec<GoldenRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SourceOfTruth {
    #[allow(dead_code)]
    pub clock_and_date: String,
    #[allow(dead_code)]
    pub geometry: String,
    #[allow(dead_code)]
    pub locale_gap: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GoldenRow {
    pub id: String,
    #[allow(dead_code)]
    pub panel: String,
    #[allow(dead_code)]
    pub source_pointer: String,
    #[allow(dead_code)]
    pub trigger: String,
    pub fixture: RowFixture,
    pub expected: RowExpected,
    #[allow(dead_code)]
    pub probe: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RowFixture {
    pub clock: ClockFixture,
    pub settings: SettingsFixture,
    pub monitor: MonitorFixture,
    pub dpi_scale: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct ClockFixture {
    pub year: u16,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl From<ClockFixture> for ClockSnapshot {
    fn from(c: ClockFixture) -> Self {
        Self {
            year: c.year,
            month: c.month,
            day: c.day,
            hour: c.hour,
            minute: c.minute,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SettingsFixture {
    pub position: String,
    pub style: String,
    pub scale: String,
    pub edge_margin: i64,
    pub offset_x: i64,
    pub offset_y: i64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct MonitorFixture {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl From<MonitorFixture> for MonitorRect {
    fn from(m: MonitorFixture) -> Self {
        Self { x: m.x, y: m.y, width: m.width, height: m.height }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct RowExpected {
    pub clock_text: String,
    pub date_text: String,
    pub mode: String,
    pub click_through: bool,
    pub egui: String,
    pub logical_rect: RectFixture,
    pub physical_rect: RectFixture,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct RectFixture {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<LogicalRect> for RectFixture {
    fn from(r: LogicalRect) -> Self {
        Self { x: r.x, y: r.y, width: r.width, height: r.height }
    }
}

impl From<PhysicalRect> for RectFixture {
    fn from(r: PhysicalRect) -> Self {
        Self { x: r.x, y: r.y, width: r.width, height: r.height }
    }
}

#[derive(Clone, Debug)]
pub struct RowResult {
    pub id: String,
    pub failures: Vec<String>,
}

impl RowResult {
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Parse the committed fixture.
pub fn load() -> GoldenMatrix {
    serde_json::from_str(include_str!("../fixtures/golden_matrix_pill.json"))
        .expect("golden matrix fixture must parse")
}

/// Recompute and assert one row.
pub fn evaluate_row(row: &GoldenRow) -> RowResult {
    let mut failures = Vec::new();
    let settings = crate::geometry::GeometrySettings {
        position: IslandPosition::parse(&row.fixture.settings.position),
        style: IslandStyle::parse(&row.fixture.settings.style),
        scale: IslandScale::parse(&row.fixture.settings.scale),
        edge_margin: row.fixture.settings.edge_margin,
        offset_x: row.fixture.settings.offset_x,
        offset_y: row.fixture.settings.offset_y,
    }
    .clamped();
    let monitor: MonitorRect = row.fixture.monitor.into();
    let snap: ClockSnapshot = row.fixture.clock.into();

    let clock_text = clock::format_clock(&snap);
    let date_text = clock::format_date(&snap);
    let logical = RectFixture::from(crate::geometry::pill_bounds(&settings, monitor));
    let physical = RectFixture::from(logical_to_physical(
        crate::geometry::pill_bounds(&settings, monitor),
        row.fixture.dpi_scale,
    ));

    // This ticket's runtime only produces Pill frames.
    let mode = IslandMode::Pill;
    let egui = if mode.egui_input() { "MOUNTED" } else { "SKIPPED" };

    if clock_text != row.expected.clock_text {
        failures.push(format!(
            "clock_text: expected '{}', got '{}'",
            row.expected.clock_text, clock_text
        ));
    }
    if date_text != row.expected.date_text {
        failures.push(format!(
            "date_text: expected '{}', got '{}'",
            row.expected.date_text, date_text
        ));
    }
    if mode.label() != row.expected.mode {
        failures.push(format!("mode: expected '{}', got '{}'", row.expected.mode, mode.label()));
    }
    if mode.click_through() != row.expected.click_through {
        failures.push(format!(
            "click_through: expected {}, got {}",
            row.expected.click_through,
            mode.click_through()
        ));
    }
    if egui != row.expected.egui {
        failures.push(format!("egui: expected '{}', got '{}'", row.expected.egui, egui));
    }
    if logical != row.expected.logical_rect {
        failures.push(format!(
            "logical_rect: expected {:?}, got {:?}",
            row.expected.logical_rect, logical
        ));
    }
    if physical != row.expected.physical_rect {
        failures.push(format!(
            "physical_rect: expected {:?}, got {:?}",
            row.expected.physical_rect, physical
        ));
    }

    RowResult { id: row.id.clone(), failures }
}

pub fn evaluate_all(matrix: &GoldenMatrix) -> Vec<RowResult> {
    matrix.rows.iter().map(evaluate_row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_fixture_parses_with_expected_schema_and_rows() {
        let matrix = load();
        assert_eq!(matrix.schema, "aeolia.golden-matrix.pill.v1");
        assert!(matrix.rows.len() >= 4);
    }

    #[test]
    fn golden_matrix_rows_pass() {
        let matrix = load();
        let results = evaluate_all(&matrix);
        for result in &results {
            assert!(
                result.passed(),
                "row {} failed: {:#?}",
                result.id,
                result.failures
            );
        }
    }

    #[test]
    fn golden_probe_detects_a_wrong_string() {
        let mut matrix = load();
        matrix.rows[0].expected.clock_text = "99:99".to_string();
        let results = evaluate_all(&matrix);
        assert!(!results[0].passed());
        assert!(results[0].failures.iter().any(|f| f.contains("clock_text")));
    }

    #[test]
    fn golden_probe_detects_a_wrong_geometry_outcome() {
        let mut matrix = load();
        matrix.rows[0].expected.logical_rect.x += 1;
        let results = evaluate_all(&matrix);
        assert!(!results[0].passed());
        assert!(results[0].failures.iter().any(|f| f.contains("logical_rect")));
    }

    #[test]
    fn golden_probe_detects_a_wrong_state_outcome() {
        let mut matrix = load();
        matrix.rows[0].expected.click_through = true; // Pill must be non-click-through
        let results = evaluate_all(&matrix);
        assert!(!results[0].passed());
        assert!(results[0].failures.iter().any(|f| f.contains("click_through")));
    }
}
