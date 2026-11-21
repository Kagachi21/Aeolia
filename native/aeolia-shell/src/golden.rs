//! Golden Matrix fixture contract, probe and machine-readable reporting.
//!
//! This is the stable content/behavior seam for every later native ticket
//! (issues #10/#12, ADR-0004). The fixture is machine-readable JSON.
//!
//! Row contract (schema `aeolia.golden-matrix.v1`):
//!   * `id`              stable unique row key (e.g. `PILL-CLOCK-001`)
//!   * `panel`           user-visible surface under test (e.g. `Pill`)
//!   * `source_pointer`  working-tree location that is the oracle
//!   * `trigger`         deterministic trigger/frame description
//!   * `fixture`         all pure inputs (clock, settings, monitor, dpi_scale)
//!   * `expected`        exact strings, state outcome and geometry outcomes
//!   * `probe`           how QA re-runs this row
//!   * `evidence`        OPTIONAL advisory pointer (e.g. screenshot path);
//!                       never compared, never a pixel gate
//!
//! `evaluate_all` recomputes each row's clock/date strings, state outcome and
//! geometry from its fixture inputs using the same pure modules the runtime
//! uses, then compares against the recorded expectations. The probe can fail
//! on a wrong string, a wrong state outcome, a wrong geometry outcome, or a
//! malformed fixture; unit tests prove all four with synthetic in-memory data.

use crate::app_state::{AppState, Intent};
use crate::clock::{self, ClockSnapshot};
use crate::geometry::{
    logical_to_physical, IslandPosition, IslandScale, IslandStyle, LogicalRect, MonitorRect,
    PhysicalRect,
};
use crate::panels;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Schema version enforced by the harness. Later contract changes must bump
/// this value and migrate the committed fixture explicitly.
pub const SCHEMA_VERSION: &str = "aeolia.golden-matrix.v1";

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
    /// Optional advisory evidence. Absent in most rows. Never compared by the
    /// probe: a screenshot is a pointer for human QA, not a pixel gate.
    #[serde(default)]
    #[allow(dead_code)]
    pub evidence: Option<RowEvidence>,
}

/// Advisory-only evidence attached to a row. The harness records these paths
/// in its JSON report for traceability but never opens, compares or gates on
/// them. A missing screenshot file is NOT a failure.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct RowEvidence {
    /// Optional screenshot path captured by a human/QA tool.
    #[serde(default)]
    pub screenshot: Option<String>,
    /// Free-form note about how/where the evidence was taken.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RowFixture {
    pub clock: ClockFixture,
    pub settings: SettingsFixture,
    pub monitor: MonitorFixture,
    pub dpi_scale: f64,
    /// Deterministic interaction sequence applied before evaluation. Empty
    /// for the original Pill clock rows, so their verdict is unchanged.
    #[serde(default)]
    pub interaction: InteractionFixture,
}

/// `["Open", "SelectTab(today)", "Close", ...]`. Parsed by `Intent::parse`;
/// an unknown token is a row failure, never a silent no-op.
#[derive(Clone, Debug, Deserialize, Default)]
pub struct InteractionFixture {
    #[serde(default)]
    pub intents: Vec<String>,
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
    /// Optional issue #14 assertions; defaults keep old rows compatible.
    #[serde(default = "default_card_width")]
    pub card_width: i64,
    #[serde(default = "default_animation_ms")]
    pub animation_ms: i64,
}

fn default_card_width() -> i64 {
    crate::geometry::CARD_LOGICAL_WIDTH
}
fn default_animation_ms() -> i64 {
    crate::geometry::DEFAULT_ANIMATION_MS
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
    // ---- Optional issue #13 assertions (v1 schema stays compatible) ----
    #[serde(default)]
    pub active_tab: Option<String>,
    #[serde(default)]
    pub persisted_last_tab: Option<String>,
    /// egui state after each applied intent, in order. Proves gating across a
    /// transition rather than at a single frozen frame.
    #[serde(default)]
    pub egui_sequence: Option<Vec<String>>,
    #[serde(default)]
    pub panel_status: Option<String>,
    #[serde(default)]
    pub stub_text: Option<String>,
    #[serde(default)]
    pub tab_strip_labels: Option<Vec<String>>,
    #[serde(default)]
    pub grid_labels: Option<Vec<String>>,
    #[serde(default)]
    pub open_source: Option<String>,
    #[serde(default)]
    pub today_strings: Option<TodayStringsExpected>,
    // ---- Optional issue #14 Settings assertions (v1 schema stays compatible) ----
    #[serde(default)]
    pub settings_open: Option<bool>,
    #[serde(default)]
    pub settings_page: Option<String>,
    #[serde(default)]
    pub settings_shell: Option<SettingsShellExpected>,
    #[serde(default)]
    pub settings_pages: Option<Vec<SettingsPageExpected>>,
    /// Exact General/Appearance strings from `SettingsRow::fingerprint()`.
    #[serde(default)]
    pub settings_general: Option<Vec<String>>,
    #[serde(default)]
    pub settings_appearance: Option<Vec<String>>,
    /// Issue #15: exact fingerprint for any of the twelve pages, including
    /// the ten pages flipped from honest stubs to real native pages.
    #[serde(default)]
    pub settings_page_content: Option<PageFingerprintExpected>,
    /// Arbitrary persisted keys asserted against canonical `CoreSettings`.
    /// Keys are the serde field names (`pillLyrics`, `robotEyeColor`, ...).
    #[serde(default)]
    pub core_values: Option<Map<String, Value>>,
    /// The same keys after an in-memory JSON save/load round-trip.
    #[serde(default)]
    pub persist_core_values: Option<Map<String, Value>>,
    /// Core values after applied setting intents (immediate re-application).
    #[serde(default)]
    pub core_expect: Option<CoreExpected>,
    /// Values after an in-memory JSON save/load round-trip (no HOME write).
    #[serde(default)]
    pub persist_round_trip: Option<CoreExpected>,
}

/// Exact fingerprint of one Settings page (`page|...`, `section|...`, rows).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PageFingerprintExpected {
    pub page: String,
    pub lines: Vec<String>,
}

/// Exact shell strings from `src/settings/settings.html:10-27`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SettingsShellExpected {
    pub brand: String,
    pub search_placeholder: String,
    pub footer: String,
    pub header: String,
    pub close_label: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SettingsPageExpected {
    pub token: String,
    pub implemented: bool,
}

/// Subset of core settings asserted by Geometry / persistence rows.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CoreExpected {
    pub card_width: Option<i64>,
    pub island_position: Option<String>,
    pub edge_margin: Option<i64>,
    pub animation_ms: Option<i64>,
    pub island_scale: Option<String>,
}

impl CoreExpected {
    /// Compare only the fields the row chose to assert; `None` means "don't
    /// care", so a row can check persistence of one value without restating
    /// the whole schema.
    fn mismatches(&self, core: &crate::settings::CoreSettings) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(v) = self.card_width {
            if core.cardWidth != v {
                out.push(format!("core.card_width: expected {v}, got {}", core.cardWidth));
            }
        }
        if let Some(v) = &self.island_position {
            if &core.islandPosition != v {
                out.push(format!("core.island_position: expected '{v}', got '{}'", core.islandPosition));
            }
        }
        if let Some(v) = self.edge_margin {
            if core.edgeMargin != v {
                out.push(format!("core.edge_margin: expected {v}, got {}", core.edgeMargin));
            }
        }
        if let Some(v) = self.animation_ms {
            if core.animationMs != v {
                out.push(format!("core.animation_ms: expected {v}, got {}", core.animationMs));
            }
        }
        if let Some(v) = &self.island_scale {
            if &core.islandScale != v {
                out.push(format!("core.island_scale: expected '{v}', got '{}'", core.islandScale));
            }
        }
        out
    }
}

/// Exact Today strings asserted by the fixture-backed panel row.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TodayStringsExpected {
    pub cal_date: String,
    pub cal_city: String,
    pub cal_month: String,
    pub week_header: String,
    pub holiday_agenda: String,
    pub task_count: String,
    pub tasks_empty: String,
    pub weather: String,
    pub next_event: String,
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

/// Parse a matrix from a JSON string. Used by the embedded fixture, the
/// `--fixture` CLI override and the synthetic negative-proof tests.
pub fn parse_matrix(json: &str) -> Result<GoldenMatrix, String> {
    let matrix: GoldenMatrix =
        serde_json::from_str(json).map_err(|e| format!("fixture JSON is malformed: {e}"))?;
    if matrix.schema != SCHEMA_VERSION {
        return Err(format!(
            "unsupported fixture schema '{}' (expected '{SCHEMA_VERSION}')",
            matrix.schema
        ));
    }
    Ok(matrix)
}

/// The committed fixture embedded at compile time (no file I/O, no network).
pub const EMBEDDED_FIXTURE_JSON: &str = include_str!("../fixtures/golden_matrix_pill.json");

/// Parse the committed fixture (embedded at compile time, no file I/O).
pub fn load() -> GoldenMatrix {
    parse_matrix(EMBEDDED_FIXTURE_JSON).expect("committed golden matrix fixture must parse")
}

pub fn evaluate_all(matrix: &GoldenMatrix) -> Vec<RowResult> {
    matrix.rows.iter().map(evaluate_row).collect()
}

/// One row's machine-readable verdict.
#[derive(Clone, Debug, Serialize)]
pub struct RowReport {
    pub id: String,
    pub panel: String,
    pub source_pointer: String,
    pub probe: String,
    pub passed: bool,
    /// Exact mismatch details; empty when passed.
    pub failures: Vec<String>,
    /// Advisory evidence pointer, echoed for traceability only. Presence or
    /// absence never affects `passed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<RowEvidence>,
}

/// Whole-run machine-readable verdict. `ok` is the gate: false on any row
/// mismatch, malformed fixture or unsupported schema.
#[derive(Clone, Debug, Serialize)]
pub struct MatrixReport {
    pub schema: String,
    /// `"embedded"` for the committed fixture, or the override path.
    pub fixture: String,
    pub total_rows: usize,
    pub passed_rows: usize,
    pub failed_rows: usize,
    pub ok: bool,
    pub rows: Vec<RowReport>,
    /// Set only when the fixture could not be parsed; `ok` is then false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Build a report from a parsed matrix.
pub fn report(matrix: &GoldenMatrix, fixture_label: &str) -> MatrixReport {
    let results = evaluate_all(matrix);
    let rows: Vec<RowReport> = matrix
        .rows
        .iter()
        .zip(results.iter())
        .map(|(row, result)| RowReport {
            id: result.id.clone(),
            panel: row.panel.clone(),
            source_pointer: row.source_pointer.clone(),
            probe: row.probe.clone(),
            passed: result.passed(),
            failures: result.failures.clone(),
            evidence: row.evidence.clone(),
        })
        .collect();
    let passed_rows = rows.iter().filter(|r| r.passed).count();
    let failed_rows = rows.len() - passed_rows;
    MatrixReport {
        schema: matrix.schema.clone(),
        fixture: fixture_label.to_string(),
        total_rows: rows.len(),
        passed_rows,
        failed_rows,
        ok: failed_rows == 0 && rows.iter().all(|r| r.failures.is_empty()),
        rows,
        error: None,
    }
}

/// Build a report from raw fixture JSON. A malformed fixture or unsupported
/// schema produces `ok: false` with an `error` instead of panicking, so the CLI
/// can still emit machine-readable results and exit nonzero.
pub fn report_from_json(json: &str, fixture_label: &str) -> MatrixReport {
    match parse_matrix(json) {
        Ok(matrix) => report(&matrix, fixture_label),
        Err(error) => MatrixReport {
            schema: SCHEMA_VERSION.to_string(),
            fixture: fixture_label.to_string(),
            total_rows: 0,
            passed_rows: 0,
            failed_rows: 0,
            ok: false,
            rows: Vec::new(),
            error: Some(error),
        },
    }
}

/// Serialize a report as pretty JSON.
pub fn to_json(report: &MatrixReport) -> String {
    serde_json::to_string_pretty(report).expect("MatrixReport must serialize")
}

/// Recompute and assert one row. The same pure modules the runtime uses
/// decide every value: no fixture supplies an answer directly.
pub fn evaluate_row(row: &GoldenRow) -> RowResult {
    let mut failures = Vec::new();
    let settings = crate::geometry::GeometrySettings {
        position: IslandPosition::parse(&row.fixture.settings.position),
        style: IslandStyle::parse(&row.fixture.settings.style),
        scale: IslandScale::parse(&row.fixture.settings.scale),
        edge_margin: row.fixture.settings.edge_margin,
        offset_x: row.fixture.settings.offset_x,
        offset_y: row.fixture.settings.offset_y,
        card_width: row.fixture.settings.card_width,
        animation_ms: row.fixture.settings.animation_ms,
    }
    .clamped();
    let monitor: MonitorRect = row.fixture.monitor.into();
    let snap: ClockSnapshot = row.fixture.clock.into();

    // Apply the deterministic interaction sequence to canonical state. The
    // original Pill rows have no intents and therefore stay exactly Pill.
    let mut state = AppState::with_fixture(settings, monitor, row.fixture.dpi_scale, vec![snap]);
    let mut egui_sequence = Vec::new();
    for token in &row.fixture.interaction.intents {
        match Intent::parse(token) {
            Some(intent) => {
                state.apply(intent);
                egui_sequence.push(if state.mode.egui_input() { "MOUNTED" } else { "SKIPPED" }.to_string());
            }
            None => failures.push(format!("interaction: unknown intent '{token}'")),
        }
    }

    let snapshot = state.snapshot();
    let mode = snapshot.mode;
    let clock_text = clock::format_clock(&snap);
    let date_text = clock::format_date(&snap);
    let logical = RectFixture::from(snapshot.logical_rect);
    let physical = RectFixture::from(logical_to_physical(
        snapshot.logical_rect,
        row.fixture.dpi_scale,
    ));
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

    // ---- Optional issue #13 assertions ----
    if let Some(expected) = &row.expected.active_tab {
        let got = state.active_tab.token();
        if got != expected {
            failures.push(format!("active_tab: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.persisted_last_tab {
        let got = state.persisted_last_tab.token();
        if got != expected {
            failures.push(format!("persisted_last_tab: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.egui_sequence {
        if &egui_sequence != expected {
            failures.push(format!(
                "egui_sequence: expected {:?}, got {:?}",
                expected, egui_sequence
            ));
        }
    }
    if let Some(expected) = &row.expected.panel_status {
        let got = state.active_tab.native_status();
        if got != expected {
            failures.push(format!("panel_status: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.stub_text {
        let got = panels::stub_text(state.active_tab);
        if &got != expected {
            failures.push(format!("stub_text: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.tab_strip_labels {
        let got: Vec<String> = panels::default_tab_labels()
            .into_iter()
            .map(str::to_string)
            .collect();
        if &got != expected {
            failures.push(format!("tab_strip_labels: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.grid_labels {
        let got: Vec<String> = panels::grid_labels().into_iter().map(str::to_string).collect();
        if &got != expected {
            failures.push(format!("grid_labels: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.open_source {
        let got = state.last_open_source.label();
        if got != expected {
            failures.push(format!("open_source: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.today_strings {
        let today = panels::build_today(&snap, state.city, state.task_count);
        let got = TodayStringsExpected {
            cal_date: today.cal_date,
            cal_city: today.cal_city,
            cal_month: today.cal_month,
            week_header: today.week_header,
            holiday_agenda: today.holiday_agenda,
            task_count: today.task_count,
            tasks_empty: today.tasks_empty,
            weather: today.weather,
            next_event: today.next_event,
        };
        if &got != expected {
            failures.push(format!("today_strings: expected {:?}, got {:?}", expected, got));
        }
    }

    // ---- Optional issue #14 Settings assertions ----
    let settings_view = state.settings_snapshot();
    if let Some(expected) = row.expected.settings_open {
        if settings_view.open != expected {
            failures.push(format!("settings_open: expected {expected}, got {}", settings_view.open));
        }
    }
    if let Some(expected) = &row.expected.settings_page {
        let got = settings_view.active_page.token();
        if got != expected {
            failures.push(format!("settings_page: expected '{expected}', got '{got}'"));
        }
    }
    if let Some(expected) = &row.expected.settings_shell {
        let got = SettingsShellExpected {
            brand: settings_view.brand.to_string(),
            search_placeholder: settings_view.search_placeholder.to_string(),
            footer: settings_view.footer.to_string(),
            header: settings_view.header.to_string(),
            close_label: settings_view.close_label.to_string(),
        };
        if &got != expected {
            failures.push(format!("settings_shell: expected {expected:?}, got {got:?}"));
        }
    }
    if let Some(expected) = &row.expected.settings_pages {
        let got: Vec<crate::settings::SettingsPageEntry> = settings_view.pages.clone();
        let got_simple: Vec<SettingsPageExpected> = got
            .iter()
            .map(|p| SettingsPageExpected { token: p.token.to_string(), implemented: p.implemented })
            .collect();
        if &got_simple != expected {
            failures.push(format!("settings_pages: expected {expected:?}, got {got_simple:?}"));
        }
    }
    if let Some(expected) = &row.expected.settings_general {
        let got = settings_view.general.fingerprint();
        if &got != expected {
            failures.push(format!("settings_general: expected {expected:?}, got {got:?}"));
        }
    }
    if let Some(expected) = &row.expected.settings_appearance {
        let got = settings_view.appearance.fingerprint();
        if &got != expected {
            failures.push(format!("settings_appearance: expected {expected:?}, got {got:?}"));
        }
    }
    if let Some(expected) = &row.expected.settings_page_content {
        let page = crate::settings::SettingsPage::parse(&expected.page);
        let got = settings_view.content(page).fingerprint();
        if got != expected.lines {
            failures.push(format!(
                "settings_page_content({}): expected {:?}, got {:?}",
                expected.page, expected.lines, got
            ));
        }
    }
    if let Some(expected) = &row.expected.core_values {
        failures.extend(crate::settings::core_value_mismatches(expected, &state.core));
    }
    if let Some(expected) = &row.expected.persist_core_values {
        let reloaded = crate::settings::from_json(&crate::settings::to_json(&state.core));
        failures.extend(crate::settings::core_value_mismatches(expected, &reloaded));
    }
    if let Some(expected) = &row.expected.core_expect {
        failures.extend(expected.mismatches(&state.core));
    }
    if let Some(expected) = &row.expected.persist_round_trip {
        // Pure in-memory JSON round-trip: the same serializer/deserializer the
        // file store uses, with no HOME write (ADR-0004 deterministic fixture).
        let json = crate::settings::to_json(&state.core);
        let reloaded = crate::settings::from_json(&json);
        failures.extend(expected.mismatches(&reloaded));
    }

    RowResult { id: row.id.clone(), failures }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic, self-contained fixture used by negative proofs. It never
    /// touches the committed production rows: every test mutates its own
    /// in-memory copy.
    fn synthetic_fixture_json() -> String {
        r#"{
          "schema": "aeolia.golden-matrix.v1",
          "description": "Synthetic in-memory fixture for issue #12 negative self-proof.",
          "source_of_truth": {
            "clock_and_date": "synthetic",
            "geometry": "synthetic",
            "locale_gap": "synthetic"
          },
          "rows": [
            {
              "id": "SYNTHETIC-001",
              "panel": "Pill",
              "source_pointer": "synthetic://row-contract",
              "trigger": "synthetic fixed frame",
              "fixture": {
                "clock": { "year": 2026, "month": 11, "day": 21, "hour": 9, "minute": 41 },
                "settings": { "position": "center", "style": "dynamic", "scale": "auto", "edge_margin": 4, "offset_x": 0, "offset_y": 0 },
                "monitor": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
                "dpi_scale": 1.0
              },
              "expected": {
                "clock_text": "09:41",
                "date_text": "21 Nov",
                "mode": "Pill",
                "click_through": false,
                "egui": "SKIPPED",
                "logical_rect": { "x": 885, "y": 4, "width": 150, "height": 36 },
                "physical_rect": { "x": 885, "y": 4, "width": 150, "height": 36 }
              },
              "probe": "cargo run -- --matrix --fixture <synthetic.json>",
              "evidence": {
                "screenshot": "evidence/SYNTHETIC-001.png",
                "note": "Advisory pointer only; path need not exist and is never compared."
              }
            }
          ]
        }"#
        .to_string()
    }

    fn synthetic_row() -> GoldenRow {
        parse_matrix(&synthetic_fixture_json())
            .expect("synthetic fixture must parse")
            .rows
            .remove(0)
    }

    #[test]
    fn golden_fixture_parses_with_expected_schema_and_rows() {
        let matrix = load();
        assert_eq!(matrix.schema, SCHEMA_VERSION);
        assert!(matrix.rows.len() >= 4);
        // Existing PILL-CLOCK rows remain compatible after the schema bump.
        assert_eq!(matrix.rows[0].id, "PILL-CLOCK-001");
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
        let report = report(&matrix, "embedded");
        assert!(report.ok);
        assert_eq!(report.total_rows, matrix.rows.len());
        assert_eq!(report.failed_rows, 0);
    }

    #[test]
    fn golden_probe_detects_a_wrong_string() {
        let mut row = synthetic_row();
        row.expected.clock_text = "99:99".to_string();
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("clock_text")));
    }

    #[test]
    fn golden_probe_detects_a_wrong_geometry_outcome() {
        let mut row = synthetic_row();
        row.expected.logical_rect.x += 1;
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("logical_rect")));
    }

    #[test]
    fn golden_probe_detects_a_wrong_state_outcome() {
        let mut row = synthetic_row();
        row.expected.click_through = true; // Pill must be non-click-through
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("click_through")));
    }

    #[test]
    fn golden_probe_detects_a_wrong_expanded_tab_outcome() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["Open".into(), "SelectTab(today)".into()];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.physical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.active_tab = Some("web".into());
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("active_tab")));
    }

    #[test]
    fn golden_probe_detects_wrong_today_strings() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["Open".into(), "SelectTab(today)".into()];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.physical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        let mut strings = TodayStringsExpected::default();
        strings.cal_date = "Sab, 22 November 2026".into(); // one day off
        row.expected.today_strings = Some(strings);
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("today_strings")));
    }

    #[test]
    fn golden_probe_detects_wrong_settings_route() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["Open".into(), "OpenSettings".into()];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.physical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.settings_open = Some(false); // wrong: OpenSettings sets it true
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("settings_open")));
    }

    #[test]
    fn golden_probe_detects_wrong_general_strings() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["OpenSettings".into()];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.physical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.settings_general = Some(vec!["page|Wrong".into()]);
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("settings_general")));
    }

    #[test]
    fn golden_probe_detects_wrong_persisted_core_value() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["OpenSettings".into(), "SetCardWidth(420)".into()];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 750, y: 4, width: 420, height: 242 };
        row.expected.physical_rect = RectFixture { x: 750, y: 4, width: 420, height: 242 };
        row.expected.persist_round_trip = Some(CoreExpected {
            card_width: Some(520), // wrong: 420 was saved
            ..CoreExpected::default()
        });
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("card_width")));
    }

    #[test]
    fn golden_probe_detects_wrong_page_content_and_core_value() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec![
            "OpenSettings".into(),
            "SettingsPage(Robot)".into(),
            "SetText(robotEyeColor,#b48cff)".into(),
        ];
        row.expected.mode = "Expanded Mode".into();
        row.expected.egui = "MOUNTED".into();
        row.expected.logical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.physical_rect = RectFixture { x: 780, y: 4, width: 360, height: 242 };
        row.expected.settings_page = Some("Robot".into());
        row.expected.settings_page_content = Some(PageFingerprintExpected {
            page: "Robot".into(),
            lines: vec!["page|Wrong".into()],
        });
        let mut values = Map::new();
        values.insert("robotEyeColor".into(), Value::String("#ffffff".into()));
        row.expected.core_values = Some(values);
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("settings_page_content")));
        assert!(result.failures.iter().any(|f| f.contains("core.robotEyeColor")));
    }

    #[test]
    fn golden_probe_rejects_an_unknown_interaction_intent() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["Explode".into()];
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("unknown intent")));
    }

    #[test]
    fn golden_probe_detects_a_malformed_fixture() {
        let report = report_from_json("{ this is not JSON", "synthetic-malformed");
        assert!(!report.ok);
        assert!(report.error.as_deref().unwrap_or("").contains("malformed"));
        assert!(report.rows.is_empty());
    }

    #[test]
    fn golden_probe_rejects_an_unsupported_schema() {
        let json = synthetic_fixture_json().replace(
            "\"schema\": \"aeolia.golden-matrix.v1\"",
            "\"schema\": \"aeolia.golden-matrix.pill.v1\"",
        );
        let report = report_from_json(&json, "synthetic-old-schema");
        assert!(!report.ok);
        assert!(report.error.as_deref().unwrap_or("").contains("schema"));
    }

    #[test]
    fn golden_report_is_machine_readable_and_evidence_is_advisory_only() {
        let matrix = parse_matrix(&synthetic_fixture_json()).unwrap();
        let report = report(&matrix, "synthetic://in-memory");
        assert!(report.ok);
        assert_eq!(report.total_rows, 1);
        assert_eq!(report.passed_rows, 1);
        let row = &report.rows[0];
        assert!(row.passed);
        assert!(row.failures.is_empty());
        // The screenshot pointer is echoed for traceability but is not a gate.
        assert!(row.evidence.as_ref().unwrap().screenshot.is_some());
        let json = to_json(&report);
        assert!(json.contains("\"ok\": true"));
        assert!(json.contains("\"passed\": true"));
        assert!(json.contains("evidence/SYNTHETIC-001.png"));
    }
}
