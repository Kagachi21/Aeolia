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
use crate::capture::CaptureFixture;
use crate::controls::ControlsFixture;
use crate::extras::ExtrasFixture;
use crate::geometry::{
    logical_to_physical, IslandPosition, IslandScale, IslandStyle, LogicalRect, MonitorRect,
    PhysicalRect,
};
use crate::media::MediaFixture;
use crate::notifications::NotificationFixture;
use crate::panels;
use crate::pill_content::PillFixture;
use crate::utility::UtilityFixture;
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
    /// Issue #27: deterministic rotated-monitor input. Defaults to 0 so all
    /// 126 earlier rows keep their exact verdicts. This is a PURE geometry
    /// proof, not a live Windows display-rotation observation.
    #[serde(default)]
    pub rotation_deg: i32,
    /// Deterministic interaction sequence applied before evaluation. Empty
    /// for the original Pill clock rows, so their verdict is unchanged.
    #[serde(default)]
    pub interaction: InteractionFixture,
    /// Optional issue #16 Pill content inputs. Defaults to the honest fixture
    /// values, so all 27 earlier rows keep their exact verdicts.
    #[serde(default)]
    pub pill: PillFixture,
    /// Optional issue #17 notification inputs. Defaults to an inert adapter
    /// (no notices, no banner, no live DB), so earlier rows keep their verdicts.
    #[serde(default)]
    pub notifications: NotificationFixture,
    /// Optional issue #18 media/lyrics/colors/adhan inputs. Defaults to an
    /// inert adapter, so all earlier rows keep their exact verdicts.
    #[serde(default)]
    pub media: MediaFixture,
    /// Optional issue #19 utility panels A inputs. Defaults to working-tree
    /// inert fixtures, so all earlier rows keep their exact verdicts.
    #[serde(default)]
    pub utility: UtilityFixture,
    /// Optional issue #20 capture inputs. Defaults to the inert fixture
    /// backend (no disk I/O, honest outcomes), so all earlier rows keep their
    /// exact verdicts.
    #[serde(default)]
    pub capture: CaptureFixture,
    /// Optional issue #21 Controls / OS adapter inputs. Defaults to the inert
    /// fixture (honest unsupported brightness, no hotkey fired, no freed bytes),
    /// so all 93 earlier rows keep their exact verdicts.
    #[serde(default)]
    pub controls: ControlsFixture,
    /// Optional issue #22 external-extras inputs. Defaults to the inert
    /// adapter (no weather/iCal response, no download, no resume event), so all
    /// 107 earlier rows keep their exact verdicts.
    #[serde(default)]
    pub extras: ExtrasFixture,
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
    /// Issue #27: exact physical rect after the pure rotated-monitor
    /// calculation. Optional so all 126 earlier rows are unchanged. It is a
    /// deterministic geometry proof, never live OS DPI/rotation verification.
    #[serde(default)]
    pub rotated_physical_rect: Option<RectFixture>,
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
    /// Issue #16: exact Pill content view. Every field is optional so a row
    /// asserts only the state it is about; `content_line` is the full string.
    #[serde(default)]
    pub pill: Option<PillExpected>,
    /// Issue #17: exact, ordered notification fingerprint. Every line is an
    /// exact string or state fact produced by the same canonical AppState the
    /// runtime renders; no screenshot is compared.
    #[serde(default)]
    pub notification_fingerprint: Option<Vec<String>>,
    /// Issue #18: exact ordered media fingerprint (media, LRC, colors, adhan).
    #[serde(default)]
    pub media_fingerprint: Option<Vec<String>>,
    /// Issue #18: exact Music panel strings.
    #[serde(default)]
    pub music_strings: Option<MusicStringsExpected>,
    /// Issue #18: exact Sholat panel strings.
    #[serde(default)]
    pub sholat_strings: Option<SholatStringsExpected>,
    /// Issue #19: exact ordered utility fingerprint (six panels + intents).
    #[serde(default)]
    pub utility_fingerprint: Option<Vec<String>>,
    /// Issue #20: exact ordered capture fingerprint (panel strings, result,
    /// record NO-GO, glass seam, geometry and written PNG paths).
    #[serde(default)]
    pub capture_fingerprint: Option<Vec<String>>,
    /// Issue #19: exact Web panel strings.
    #[serde(default)]
    pub web_strings: Option<WebStringsExpected>,
    /// Issue #19: exact Shelf panel strings.
    #[serde(default)]
    pub shelf_strings: Option<ShelfStringsExpected>,
    /// Issue #19: exact Clipboard panel strings.
    #[serde(default)]
    pub clipboard_strings: Option<ClipboardStringsExpected>,
    /// Issue #19: exact Timer panel strings.
    #[serde(default)]
    pub timer_strings: Option<TimerStringsExpected>,
    /// Issue #19: exact Reminders (eye break) panel strings.
    #[serde(default)]
    pub reminders_strings: Option<RemindersStringsExpected>,
    /// Issue #19: exact Water panel strings.
    #[serde(default)]
    pub water_strings: Option<WaterStringsExpected>,
    /// Issue #21: exact ordered Controls fingerprint (panel, tiles, strip,
    /// brightness/volume, hotkeys, Clean RAM, Keys strings, intents).
    #[serde(default)]
    pub controls_fingerprint: Option<Vec<String>>,
    /// Issue #21: exact Controls panel and Keys page strings.
    #[serde(default)]
    pub controls_strings: Option<ControlsStringsExpected>,
    /// Issue #22: exact ordered external-extras fingerprint (recorded request
    /// shapes, weather/iCal parse results, download/resume outcomes, notices).
    #[serde(default)]
    pub extras_fingerprint: Option<Vec<String>>,
    /// Issue #22: exact external-extras user-visible strings.
    #[serde(default)]
    pub extras_strings: Option<ExtrasStringsExpected>,
    /// Issue #23: exact honest-stub view of the active Deck/Calls surface.
    #[serde(default)]
    pub stub_strings: Option<crate::stubs::StubStrings>,
    /// Issue #23: ordered Deck/Calls surface lines plus the no-fabrication
    /// honesty line. Every fabricated-success count must be zero.
    #[serde(default)]
    pub stub_fingerprint: Option<Vec<String>>,
}

/// Exact Music panel strings from `MediaSnapshot::music`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MusicStringsExpected {
    pub title: String,
    pub sub: String,
    pub time_cur: String,
    pub time_end: String,
    pub progress_title: String,
    pub lyric_heading: String,
    pub lyric_meta: String,
    pub lyric_state: String,
    pub lyric_empty: String,
    pub lyric_play: String,
    pub lyric_reset: String,
    pub rate: String,
}

/// Exact Sholat panel strings from `MediaSnapshot::sholat`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SholatStringsExpected {
    pub city: String,
    pub next_name: String,
    pub next_time: String,
    pub countdown: String,
    pub date: String,
    pub moon: String,
    pub hint: String,
    pub times: Vec<(String, String)>,
    pub empty: String,
}

/// Exact Web panel strings (issue #19), from `src/renderer/index.html:189-196`
/// and `src/renderer/renderer.ts:1055-1079`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WebStringsExpected {
    /// (site name, scheme-stripped display URL) in working-tree order.
    pub sites: Vec<(String, String)>,
    pub add_site: String,
    pub name_label: String,
    pub name_placeholder: String,
    pub url_label: String,
    pub url_placeholder: String,
    pub save_label: String,
    pub native_note: String,
}

/// Exact Shelf panel strings (issue #19): (name, `X.X KB`, relative time).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShelfStringsExpected {
    pub drop_label: String,
    pub empty_text: String,
    pub rows: Vec<(String, String, String)>,
    pub native_note: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ClipRowExpected {
    pub id: String,
    pub text: String,
    pub time: String,
    pub copy_label: String,
    pub paste_label: String,
    pub feedback: String,
}

/// Exact Clipboard panel strings (issue #19), text history only.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ClipboardStringsExpected {
    pub count_text: String,
    pub clear_label: String,
    pub hint: String,
    pub empty_text: String,
    pub rows: Vec<ClipRowExpected>,
    pub native_note: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TimerStringsExpected {
    pub chips: Vec<String>,
    pub stop_label: String,
    pub text: String,
}

/// Exact eye-break reminder strings (issue #19).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RemindersStringsExpected {
    pub title: String,
    pub sub: String,
    pub badge: String,
    pub toggle: String,
    pub chips: Vec<String>,
    pub active_min: u32,
    pub alarm_label: String,
    pub try_label: String,
    pub text: String,
    pub native_note: String,
}

/// Exact Water reminder strings (issue #19).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WaterStringsExpected {
    pub title: String,
    pub sub: String,
    pub badge: String,
    pub now_text: String,
    pub add_label: String,
    pub schedule: String,
    pub stepper_labels: Vec<String>,
    pub goal_text: String,
    pub start_text: String,
    pub end_text: String,
    pub every_text: String,
    pub test_label: String,
    pub sound_label: String,
    pub sound_on: bool,
    pub toggle_label: String,
}

/// Exact Controls panel / Keys page strings (issue #21), from
/// `src/renderer/index.html:398-455`, `src/renderer/renderer.ts:823-865,1418-1456`
/// and `src/settings/settings.ts:956-960,1032,1047`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ControlsStringsExpected {
    pub tab_label: String,
    pub brightness_label: String,
    pub brightness_value: String,
    pub volume_label: String,
    pub volume_value: String,
    pub tiles: Vec<(String, String)>,
    pub mute_label: String,
    pub cpu_text: String,
    pub ram_text: String,
    pub clean_ram_label: String,
    pub cleaning_label: String,
    pub hint: String,
    pub keys_section: String,
    pub hotkey_open_label: String,
    pub hotkey_open_hint: String,
    pub hotkey_open_default: String,
    pub hotkey_play_label: String,
    pub hotkey_play_hint: String,
    pub hotkey_play_default: String,
    pub capture_row_label: String,
    pub capture_row_hint: String,
    pub capture_row_default: String,
    pub keys_note: String,
    pub system_note: String,
}

/// Exact external-extras strings (issue #22), all derived from the same pure
/// module the runtime renders. Source pointers are in `extras.rs`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ExtrasStringsExpected {
    /// Today `calWeather` (`src/renderer/panels.ts:787-790`).
    pub weather_text: String,
    /// Today `calNextEvent` (`src/renderer/panels.ts:792-808`).
    pub next_event_text: String,
    /// Settings Calendar readout (`src/settings/settings.ts:541-546`).
    pub weather_status: String,
    pub calendar_status: String,
    /// Settings Meetings readout line (`src/settings/settings.ts:537`).
    pub resume_status: String,
    /// Service-bar resume variant (`src/renderer/renderer.ts:619-625`).
    pub service_text: String,
    /// `src/renderer/index.html:202-203`.
    pub service_action: String,
    pub service_dismiss: String,
    /// `src/main/extras.ts:340-341`.
    pub last_download: String,
    pub resume_offer: bool,
    /// Recorded `app|title|body` notice strings, never delivered.
    pub notice_lines: Vec<String>,
    /// Recorded request URL shapes.
    pub request_lines: Vec<String>,
}

/// Exact Pill content assertions (issue #16). Compared against the immutable
/// `PillSnapshot` produced by the same pure module the runtime renders.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PillExpected {
    pub island_content: Option<String>,
    pub bar_order: Option<Vec<String>>,
    pub tokens: Option<Vec<String>>,
    pub battery_text: Option<String>,
    pub battery_expression: Option<String>,
    pub greeting: Option<bool>,
    pub cat_pos: Option<String>,
    pub cat_rail: Option<String>,
    pub accessory: Option<String>,
    pub eye_palette_index: Option<i32>,
    pub eye_movement: Option<String>,
    pub mic_phase: Option<String>,
    pub mic_visible: Option<bool>,
    pub mic_muted_dataset: Option<String>,
    pub mic_aria_pressed: Option<String>,
    pub mic_title: Option<String>,
    pub cam_state: Option<String>,
    pub cam_verified: Option<bool>,
    /// True asserts `cam.enabled.is_none()` (no camera state source).
    pub cam_enabled_null: Option<bool>,
    pub media_track_text: Option<String>,
    pub media_duplicated: Option<bool>,
    pub media_speed: Option<String>,
    pub media_fallback_title: Option<String>,
    pub meeting_app: Option<String>,
    pub meeting_active: Option<bool>,
    /// Compact content-evidence string from `PillSnapshot::marks()`.
    pub marks: Option<String>,
    /// Full printable state from `PillSnapshot::content_line()`.
    pub content_line: Option<String>,
}

impl PillExpected {
    /// Compare only the fields a row / self-test step asserts. `None` means
    /// "don't care"; every present field produces an exact mismatch string.
    pub fn mismatches(&self, pill: &crate::pill_content::PillSnapshot) -> Vec<String> {
        let mut out = Vec::new();
        macro_rules! pill_eq {
            ($field:ident, $got:expr) => {
                if let Some(want) = &self.$field {
                    let got = $got;
                    if &got != want {
                        out.push(format!(
                            "pill.{}: expected {:?}, got {:?}",
                            stringify!($field), want, got
                        ));
                    }
                }
            };
        }
        pill_eq!(island_content, pill.island_content.clone());
        pill_eq!(bar_order, pill.bar_order.clone());
        pill_eq!(tokens, pill.tokens.clone());
        pill_eq!(battery_text, pill.battery.text.clone());
        pill_eq!(battery_expression, pill.battery.expression.to_string());
        pill_eq!(greeting, pill.companion.greeting);
        pill_eq!(cat_pos, pill.companion.cat_pos.to_string());
        pill_eq!(cat_rail, pill.companion.cat_rail.to_string());
        pill_eq!(accessory, pill.companion.accessory.clone());
        pill_eq!(eye_palette_index, pill.companion.eye_palette_index);
        pill_eq!(eye_movement, pill.companion.eye_movement.clone());
        pill_eq!(mic_phase, pill.mic.phase.to_string());
        pill_eq!(mic_visible, pill.mic.visible);
        pill_eq!(mic_muted_dataset, pill.mic.muted_dataset.to_string());
        pill_eq!(mic_aria_pressed, pill.mic.aria_pressed.to_string());
        pill_eq!(mic_title, pill.mic.title.clone());
        pill_eq!(cam_state, pill.cam.state.to_string());
        pill_eq!(cam_verified, pill.cam.verified);
        pill_eq!(cam_enabled_null, pill.cam.enabled.is_none());
        pill_eq!(media_track_text, pill.media.track_text.clone());
        pill_eq!(media_duplicated, pill.media.duplicated);
        pill_eq!(media_speed, pill.media.speed.to_string());
        pill_eq!(media_fallback_title, pill.media.fallback_title.clone());
        pill_eq!(meeting_app, pill.meeting_app.clone());
        pill_eq!(meeting_active, pill.meeting_active);
        pill_eq!(marks, pill.marks());
        pill_eq!(content_line, pill.content_line());
        out
    }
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
    // Inject Pill content inputs, then arm greeting / meeting edge exactly as
    // a fresh launch does. Earlier rows use the default fixture (no change).
    state.load_pill_fixture(&row.fixture.pill);
    // Issue #17: inject fixture events/results only. No live DB or OS focus.
    state.load_notification_fixture(&row.fixture.notifications);
    // Issue #18: inject media/lyrics/colors/adhan adapter results only.
    state.load_media_fixture(&row.fixture.media);
    // Issue #19: inject Web/Shelf/Clipboard/Timer/Reminders/Water fixture
    // results only. No real URL, file, clipboard or notification is touched.
    state.load_utility_fixture(&row.fixture.utility);
    // Issue #20: inject capture adapter results only. No real screenshot,
    // permission prompt, encoder or base64 frame stream is touched.
    state.load_capture_fixture(&row.fixture.capture);
    // Issue #21: inject Controls / OS adapter fixture results only. No real
    // hotkey, media keystroke, monitor query or working-set trim is touched.
    state.load_controls_fixture(&row.fixture.controls);
    // Issue #22: inject recorded weather/iCal/download/resume adapter results
    // only. No live HTTP request, Downloads watcher, OS notice or device lock
    // event is touched.
    state.load_extras_fixture(&row.fixture.extras);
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

    // Issue #27: pure rotated-monitor geometry. No Win32 call is involved;
    // this asserts exact arithmetic only and never claims a live OS state.
    if let Some(expected) = &row.expected.rotated_physical_rect {
        let rotated = RectFixture::from(crate::geometry::rotated_physical_rect(
            snapshot.logical_rect,
            monitor,
            row.fixture.dpi_scale,
            row.fixture.rotation_deg,
        ));
        if &rotated != expected {
            failures.push(format!(
                "rotated_physical_rect: expected {:?}, got {:?} (dpi={} rotation={})",
                expected, rotated, row.fixture.dpi_scale, row.fixture.rotation_deg
            ));
        }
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
        let mut today = panels::build_today(&snap, state.city, state.task_count);
        // Today weather/agenda come from the same extras view the renderer
        // reads (issue #22); rows without an extras fixture stay empty.
        let extras_view = state.extras_snapshot();
        today.weather = extras_view.weather_text.clone();
        today.next_event = extras_view.next_event_text.clone();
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

    // ---- Optional issue #16 Pill content assertions ----
    if let Some(expected) = &row.expected.pill {
        failures.extend(expected.mismatches(&snapshot.pill));
    }

    // ---- Optional issue #17 notification assertions ----
    if let Some(expected) = &row.expected.notification_fingerprint {
        let got = state.notification_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "notification_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "notification_fingerprint length: expected {}, got {}",
                    expected.len(),
                    got.len()
                ));
            }
        }
    }

    // ---- Optional issue #18 media assertions ----
    if let Some(expected) = &row.expected.media_fingerprint {
        let got = state.media_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "media_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "media_fingerprint length: expected {}, got {}",
                    expected.len(), got.len()
                ));
            }
        }
    }
    if let Some(expected) = &row.expected.music_strings {
        let m = &snapshot.media.music;
        let got = MusicStringsExpected {
            title: m.title.clone(), sub: m.sub.clone(), time_cur: m.time_cur.clone(),
            time_end: m.time_end.clone(), progress_title: m.progress_title.clone(),
            lyric_heading: m.lyric_heading.clone(), lyric_meta: m.lyric_meta.clone(),
            lyric_state: m.lyric_state.clone(), lyric_empty: m.lyric_empty.clone(),
            lyric_play: m.lyric_play.clone(), lyric_reset: m.lyric_reset.clone(),
            rate: m.rate.clone(),
        };
        if &got != expected {
            failures.push(format!("music_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.sholat_strings {
        let sh = &snapshot.media.sholat;
        let got = SholatStringsExpected {
            city: sh.city.clone(), next_name: sh.next_name.clone(),
            next_time: sh.next_time.clone(), countdown: sh.countdown.clone(),
            date: sh.date.clone(), moon: sh.moon.clone(), hint: sh.hint.clone(),
            times: sh.times.clone(), empty: sh.empty.clone(),
        };
        if &got != expected {
            failures.push(format!("sholat_strings: expected {:?}, got {:?}", expected, got));
        }
    }

    // ---- Optional issue #19 utility panel assertions ----
    let u = &snapshot.utility;
    if let Some(expected) = &row.expected.utility_fingerprint {
        let got = state.utility_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "utility_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "utility_fingerprint length: expected {}, got {}",
                    expected.len(),
                    got.len()
                ));
            }
        }
    }

    // ---- Optional issue #20 capture pipeline assertions ----
    if let Some(expected) = &row.expected.capture_fingerprint {
        let got = state.capture_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "capture_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "capture_fingerprint length: expected {}, got {}",
                    expected.len(),
                    got.len()
                ));
            }
        }
    }
    if let Some(expected) = &row.expected.web_strings {
        let w = &u.web;
        let got = WebStringsExpected {
            sites: w.sites.clone(),
            add_site: w.add_site.clone(),
            name_label: w.name_label.clone(),
            name_placeholder: w.name_placeholder.clone(),
            url_label: w.url_label.clone(),
            url_placeholder: w.url_placeholder.clone(),
            save_label: w.save_label.clone(),
            native_note: w.native_note.clone(),
        };
        if &got != expected {
            failures.push(format!("web_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.shelf_strings {
        let s = &u.shelf;
        let got = ShelfStringsExpected {
            drop_label: s.drop_label.clone(),
            empty_text: s.empty_text.clone(),
            rows: s.rows.iter().map(|r| (r.name.clone(), r.size.clone(), r.time.clone())).collect(),
            native_note: s.native_note.clone(),
        };
        if &got != expected {
            failures.push(format!("shelf_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.clipboard_strings {
        let c = &u.clipboard;
        let got = ClipboardStringsExpected {
            count_text: c.count_text.clone(),
            clear_label: c.clear_label.clone(),
            hint: c.hint.clone(),
            empty_text: c.empty_text.clone(),
            rows: c.rows.iter().map(|r| ClipRowExpected {
                id: r.id.clone(),
                text: r.text.clone(),
                time: r.time.clone(),
                copy_label: r.copy_label.clone(),
                paste_label: r.paste_label.clone(),
                feedback: r.feedback.clone(),
            }).collect(),
            native_note: c.native_note.clone(),
        };
        if &got != expected {
            failures.push(format!("clipboard_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.timer_strings {
        let t = &u.timer;
        let got = TimerStringsExpected {
            chips: t.chips.clone(), stop_label: t.stop_label.clone(), text: t.text.clone(),
        };
        if &got != expected {
            failures.push(format!("timer_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.reminders_strings {
        let r = &u.reminders;
        let got = RemindersStringsExpected {
            title: r.title.clone(), sub: r.sub.clone(), badge: r.badge.clone(),
            toggle: r.toggle.clone(), chips: r.chips.clone(), active_min: r.active_min,
            alarm_label: r.alarm_label.clone(), try_label: r.try_label.clone(),
            text: r.text.clone(), native_note: r.native_note.clone(),
        };
        if &got != expected {
            failures.push(format!("reminders_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.water_strings {
        let w = &u.water;
        let got = WaterStringsExpected {
            title: w.title.clone(), sub: w.sub.clone(), badge: w.badge.clone(),
            now_text: w.now_text.clone(), add_label: w.add_label.clone(),
            schedule: w.schedule.clone(), stepper_labels: w.stepper_labels.clone(),
            goal_text: w.goal_text.clone(), start_text: w.start_text.clone(),
            end_text: w.end_text.clone(), every_text: w.every_text.clone(),
            test_label: w.test_label.clone(), sound_label: w.sound_label.clone(),
            sound_on: w.sound_on, toggle_label: w.toggle_label.clone(),
        };
        if &got != expected {
            failures.push(format!("water_strings: expected {:?}, got {:?}", expected, got));
        }
    }

    // ---- Optional issue #21 Controls assertions ----
    if let Some(expected) = &row.expected.controls_fingerprint {
        let got = state.controls_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "controls_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "controls_fingerprint length: expected {}, got {}",
                    expected.len(), got.len()
                ));
            }
        }
    }
    if let Some(expected) = &row.expected.controls_strings {
        let c = &snapshot.controls;
        let got = ControlsStringsExpected {
            tab_label: c.tab_label.clone(),
            brightness_label: c.brightness_label.clone(),
            brightness_value: c.brightness_value.clone(),
            volume_label: c.volume_label.clone(),
            volume_value: c.volume_value.clone(),
            tiles: c.tiles.clone(),
            mute_label: c.mute_label.clone(),
            cpu_text: c.cpu_text.clone(),
            ram_text: c.ram_text.clone(),
            clean_ram_label: c.clean_ram_label.clone(),
            cleaning_label: crate::controls::CLEANING_LABEL.to_string(),
            hint: c.hint.clone(),
            keys_section: crate::controls::KEYS_SECTION.to_string(),
            hotkey_open_label: crate::controls::HOTKEY_OPEN_LABEL.to_string(),
            hotkey_open_hint: crate::controls::HOTKEY_OPEN_HINT.to_string(),
            hotkey_open_default: c.hotkey_open.clone(),
            hotkey_play_label: crate::controls::HOTKEY_PLAY_LABEL.to_string(),
            hotkey_play_hint: crate::controls::HOTKEY_PLAY_HINT.to_string(),
            hotkey_play_default: c.hotkey_play.clone(),
            capture_row_label: crate::controls::CAPTURE_ROW_LABEL.to_string(),
            capture_row_hint: crate::controls::CAPTURE_ROW_HINT.to_string(),
            capture_row_default: crate::controls::CAPTURE_ROW_DEFAULT.to_string(),
            keys_note: crate::controls::KEYS_NOTE.to_string(),
            system_note: crate::controls::SYSTEM_NOTE.to_string(),
        };
        if &got != expected {
            failures.push(format!("controls_strings: expected {:?}, got {:?}", expected, got));
        }
    }

    // ---- Optional issue #22 external-extras assertions ----
    if let Some(expected) = &row.expected.extras_fingerprint {
        let got = state.extras_fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "extras_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "extras_fingerprint length: expected {}, got {}",
                    expected.len(),
                    got.len()
                ));
            }
        }
    }
    if let Some(expected) = &row.expected.extras_strings {
        let e = &snapshot.extras;
        let got = ExtrasStringsExpected {
            weather_text: e.weather_text.clone(),
            next_event_text: e.next_event_text.clone(),
            weather_status: e.weather_status.clone(),
            calendar_status: e.calendar_status.clone(),
            resume_status: e.resume_status.clone(),
            service_text: e.service_text.clone(),
            service_action: e.service_action.clone(),
            service_dismiss: e.service_dismiss.clone(),
            last_download: e.last_download.clone(),
            resume_offer: e.resume_offer,
            notice_lines: e.notice_lines.clone(),
            request_lines: e.request_lines.clone(),
        };
        if &got != expected {
            failures.push(format!("extras_strings: expected {:?}, got {:?}", expected, got));
        }
    }

    // ---- Optional issue #23 honest-stub assertions ----
    if let Some(expected) = &row.expected.stub_strings {
        let got = crate::stubs::strings_for(state.active_tab);
        if &got != expected {
            failures.push(format!("stub_strings: expected {:?}, got {:?}", expected, got));
        }
    }
    if let Some(expected) = &row.expected.stub_fingerprint {
        let got = crate::stubs::fingerprint();
        if &got != expected {
            for (index, line) in expected.iter().enumerate() {
                let actual = got.get(index).map(String::as_str).unwrap_or("<missing>");
                if line != actual {
                    failures.push(format!(
                        "stub_fingerprint[{index}]: expected '{line}', got '{actual}'"
                    ));
                }
            }
            if got.len() != expected.len() {
                failures.push(format!(
                    "stub_fingerprint length: expected {}, got {}",
                    expected.len(),
                    got.len()
                ));
            }
        }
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
    fn golden_probe_detects_wrong_pill_content() {
        let mut row = synthetic_row();
        let mut pill = PillExpected::default();
        pill.battery_text = Some("AC".into());
        pill.tokens = Some(vec!["clock".into(), "cat".into()]);
        pill.greeting = Some(true);
        pill.meeting_app = Some(String::new());
        row.expected.pill = Some(pill);
        let ok = evaluate_row(&row);
        assert!(ok.passed(), "the default Pill fixture must satisfy these facts");

        // Flip each fact: every mutation must be caught independently.
        let mut wrong_text = row.clone();
        wrong_text.expected.pill.as_mut().unwrap().battery_text = Some("8%".into());
        let result = evaluate_row(&wrong_text);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("pill.battery_text")));

        let mut wrong_tokens = row.clone();
        wrong_tokens.expected.pill.as_mut().unwrap().tokens = Some(vec!["cat".into()]);
        let result = evaluate_row(&wrong_tokens);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("pill.tokens")));

        let mut wrong_meeting = row.clone();
        wrong_meeting.expected.pill.as_mut().unwrap().meeting_app = Some("zoom".into());
        let result = evaluate_row(&wrong_meeting);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("pill.meeting_app")));
    }

    #[test]
    fn golden_probe_detects_wrong_pill_content_line_and_cam_claim() {
        let mut row = synthetic_row();
        let mut pill = PillExpected::default();
        pill.cam_verified = Some(false);
        pill.cam_enabled_null = Some(true);
        pill.content_line = Some(
            "content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat] \
             battery=AC/ok greeting=true cat=center/right mic=off/false cam=unverified \
             media=short/plain meeting=-".to_string(),
        );
        row.expected.pill = Some(pill);
        assert!(evaluate_row(&row).passed(), "full content line must match the default fixture");

        let mut wrong = row;
        wrong.expected.pill.as_mut().unwrap().cam_verified = Some(true); // dishonest camera claim
        let result = evaluate_row(&wrong);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("pill.cam_verified")));
    }

    #[test]
    fn golden_probe_parses_pill_intents_from_interaction_sequence() {
        let mut row = synthetic_row();
        row.fixture.interaction.intents = vec!["Launch".into(), "GreetingEnd".into(), "MicToggle".into()];
        row.expected.pill = Some(PillExpected {
            greeting: Some(false),
            cat_pos: Some("right".into()),
            ..PillExpected::default()
        });
        let result = evaluate_row(&row);
        assert!(result.passed(), "Pill intents must parse and mutate canonical state: {:?}", result.failures);
    }

    #[test]
    fn golden_probe_detects_wrong_notification_fingerprint() {
        use crate::notifications::ToastRow;

        let mut row = synthetic_row();
        row.fixture.notifications.toasts = vec![ToastRow {
            id: "1".into(),
            aumid: "5319275A.WhatsAppDesktop!App".into(),
            at: "134000000000000000".into(),
            payload: "<toast><text>Halo</text><text>Dunia</text></toast>".into(),
        }];
        row.fixture.interaction.intents = vec!["PollToasts".into()];

        // Compute the correct fingerprint from the same canonical path the
        // runtime uses, then prove the probe accepts it and rejects drift.
        let mut state = AppState::with_fixture(
            crate::geometry::GeometrySettings::default(),
            row.fixture.monitor.into(),
            row.fixture.dpi_scale,
            vec![row.fixture.clock.into()],
        );
        state.load_notification_fixture(&row.fixture.notifications);
        for token in &row.fixture.interaction.intents {
            state.apply(Intent::parse(token).expect("notification intent parses"));
        }
        let correct = state.notification_fingerprint();
        row.expected.notification_fingerprint = Some(correct.clone());
        assert!(
            evaluate_row(&row).passed(),
            "the canonical notification fingerprint must satisfy the probe"
        );

        let mut wrong = row;
        let lines = wrong.expected.notification_fingerprint.as_mut().unwrap();
        lines[0] = "banner|active=false|title=WRONG".into();
        let result = evaluate_row(&wrong);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("notification_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_dishonest_smtc_claim_and_wrong_media_strings() {
        let mut row = synthetic_row();
        row.fixture.media.windows = vec![crate::media::MediaWindowFixture {
            process: "chrome.exe".into(),
            title: "Lagu - Artis - YouTube Music".into(),
        }];
        row.fixture.interaction.intents = vec!["PollMedia".into(), "FetchLyrics".into(),
            "FetchColors".into(), "AdhanTrigger(Dzuhur)".into()];
        let mut state = AppState::with_fixture(
            crate::geometry::GeometrySettings::default(),
            row.fixture.monitor.into(),
            row.fixture.dpi_scale,
            vec![row.fixture.clock.into()],
        );
        state.load_media_fixture(&row.fixture.media);
        for token in &row.fixture.interaction.intents {
            state.apply(Intent::parse(token).expect("media intent parses"));
        }
        let correct = state.media_fingerprint();
        assert!(correct[0].contains("smtc=false"));
        assert!(correct.iter().any(|l| l.starts_with("adhan|") && l.contains("native=")));
        row.expected.media_fingerprint = Some(correct.clone());
        assert!(evaluate_row(&row).passed(), "canonical media fingerprint must pass");

        let mut lying = row;
        let lines = lying.expected.media_fingerprint.as_mut().unwrap();
        lines[0] = lines[0].replace("smtc=false", "smtc=true");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("media_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_dishonest_focus_and_meeting_hold() {
        use crate::notifications::ToastRow;

        let mut row = synthetic_row();
        row.fixture.notifications.toasts = vec![ToastRow {
            id: "1".into(),
            aumid: "WhatsApp".into(),
            at: "134000000000000000".into(),
            payload: "<toast><text>Halo</text><text>Dunia</text></toast>".into(),
        }];
        row.fixture.notifications.meeting = true;
        row.fixture.interaction.intents = vec!["PollToasts".into(), "NoticeOpen".into()];

        let mut state = AppState::with_fixture(
            crate::geometry::GeometrySettings::default(),
            row.fixture.monitor.into(),
            row.fixture.dpi_scale,
            vec![row.fixture.clock.into()],
        );
        state.load_notification_fixture(&row.fixture.notifications);
        for token in &row.fixture.interaction.intents {
            state.apply(Intent::parse(token).expect("notification intent parses"));
        }
        let correct = state.notification_fingerprint();
        // Native focus is simulated: focused must be false and nothing held.
        assert!(correct.iter().any(|l| l.starts_with("launch|") && l.contains("focused=false")));
        assert!(correct.iter().any(|l| l.starts_with("meeting|") && l.contains("held=false")));
        row.expected.notification_fingerprint = Some(correct.clone());
        assert!(evaluate_row(&row).passed());

        let mut lying = row;
        let launch_line = lying
            .expected
            .notification_fingerprint
            .as_ref()
            .unwrap()
            .iter()
            .position(|l| l.starts_with("launch|"))
            .unwrap();
        lying.expected.notification_fingerprint.as_mut().unwrap()[launch_line] =
            correct[launch_line].replace("focused=false", "focused=true");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("notification_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_a_lying_capture_fingerprint() {
        let matrix = load();
        let correct = matrix
            .rows
            .iter()
            .find(|r| r.id == "CAPTURE-FULL-001")
            .expect("capture full row must be committed");
        assert!(evaluate_row(correct).passed());

        // A row that claims a PNG was written (the fixture backend never
        // touches the disk in matrix mode) must fail the gate.
        let mut lying = correct.clone();
        lying.expected.capture_fingerprint.as_mut().unwrap()[1] =
            correct.expected.capture_fingerprint.as_ref().unwrap()[1]
                .replace("wrote_png=false", "wrote_png=true");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("capture_fingerprint")));

        // A row that claims video recording is supported must also fail: the
        // record tile is an honest NO-GO in every capture row.
        let mut lying = correct.clone();
        lying.expected.capture_fingerprint.as_mut().unwrap()[2] =
            correct.expected.capture_fingerprint.as_ref().unwrap()[2]
                .replace("supported=false", "supported=true");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("capture_fingerprint")));
    }

    #[test]
    fn golden_capture_adapter_failure_rows_are_sensitive_and_honest() {
        // The three adapter-failure rows (no window / blank window / no screen)
        // are implemented in capture.rs and walked by --self-test but were
        // missing from the Golden Matrix. Prove they are not vacuous: each
        // row must report the exact honest outcome token, reject a fabricated
        // PNG claim, and fail if its injected adapter failure is removed.
        let matrix = load();
        let cases = [
            ("CAPTURE-NO-WINDOW-009", "no-window"),
            ("CAPTURE-BLANK-WINDOW-010", "blank-window"),
            ("CAPTURE-NO-SCREEN-011", "no-screen"),
        ];
        for (id, token) in cases {
            let correct = matrix
                .rows
                .iter()
                .find(|r| r.id == id)
                .unwrap_or_else(|| panic!("{id} must be committed"));
            assert!(evaluate_row(correct).passed(), "{id} must pass the gate");

            let result_line = &correct.expected.capture_fingerprint.as_ref().unwrap()[1];
            assert!(result_line.contains(token), "{id} must report outcome {token}");
            assert!(result_line.contains("wrote_png=false"), "{id} must not fabricate a PNG");
            assert!(result_line.contains("supported=true"), "{id} adapter is reachable but failed");

            let mut lying = correct.clone();
            lying.expected.capture_fingerprint.as_mut().unwrap()[1] =
                result_line.replace("wrote_png=false", "wrote_png=true");
            let r = evaluate_row(&lying);
            assert!(!r.passed(), "{id} must reject a fabricated PNG claim");
            assert!(r.failures.iter().any(|f| f.contains("capture_fingerprint")));

            let mut no_failure = correct.clone();
            no_failure.fixture.capture = CaptureFixture::default();
            let r = evaluate_row(&no_failure);
            assert!(!r.passed(), "{id} must be sensitive to its adapter failure flag");
            assert!(r.failures.iter().any(|f| f.contains("capture_fingerprint")));
        }
    }

    #[test]
    fn golden_probe_detects_a_lying_controls_fingerprint() {
        let matrix = load();
        let correct = matrix
            .rows
            .iter()
            .find(|r| r.id == "CONTROLS-DEFAULT-001")
            .expect("controls default row must be committed");
        assert!(evaluate_row(correct).passed());

        // Claiming DDC/CI support when the fixture reports unsupported must
        // fail: no row may fabricate a monitor capability.
        let mut lying = correct.clone();
        let brightness_line = correct
            .expected
            .controls_fingerprint
            .as_ref()
            .unwrap()
            .iter()
            .position(|l| l.starts_with("controls-brightness|"))
            .unwrap();
        lying.expected.controls_fingerprint.as_mut().unwrap()[brightness_line] =
            correct.expected.controls_fingerprint.as_ref().unwrap()[brightness_line]
                .replace("supported=false", "supported=true");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("controls_fingerprint")));

        // Claiming freed bytes when the Clean RAM adapter failed must fail;
        // no row may fabricate a "cleaned X MB" outcome.
        let mut lying = correct.clone();
        let ram_line = correct
            .expected
            .controls_fingerprint
            .as_ref()
            .unwrap()
            .iter()
            .position(|l| l.starts_with("controls-clean-ram|"))
            .unwrap();
        lying.expected.controls_fingerprint.as_mut().unwrap()[ram_line] =
            correct.expected.controls_fingerprint.as_ref().unwrap()[ram_line]
                .replace("freed_mb=0", "freed_mb=99");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("controls_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_a_lying_controls_string() {
        let matrix = load();
        let correct = matrix
            .rows
            .iter()
            .find(|r| r.id == "CONTROLS-DEFAULT-001")
            .expect("controls default row must be committed");
        let mut lying = correct.clone();
        lying.expected.controls_strings.as_mut().unwrap().hint = "Wrong hint".to_string();
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("controls_strings")));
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

    /// Build the six exact expected string sets from the same pure utility
    /// snapshot the runtime renders, then prove each comparison catches a lie.
    #[test]
    fn golden_probe_detects_wrong_utility_panel_strings() {
        let u = crate::utility::UtilityContentState::default().snapshot();
        let mut row = synthetic_row();
        let web = WebStringsExpected {
            sites: u.web.sites.clone(),
            add_site: u.web.add_site.clone(),
            name_label: u.web.name_label.clone(),
            name_placeholder: u.web.name_placeholder.clone(),
            url_label: u.web.url_label.clone(),
            url_placeholder: u.web.url_placeholder.clone(),
            save_label: u.web.save_label.clone(),
            native_note: u.web.native_note.clone(),
        };
        let timer = TimerStringsExpected {
            chips: u.timer.chips.clone(),
            stop_label: u.timer.stop_label.clone(),
            text: u.timer.text.clone(),
        };
        let water = WaterStringsExpected {
            title: u.water.title.clone(),
            sub: u.water.sub.clone(),
            badge: u.water.badge.clone(),
            now_text: u.water.now_text.clone(),
            add_label: u.water.add_label.clone(),
            schedule: u.water.schedule.clone(),
            stepper_labels: u.water.stepper_labels.clone(),
            goal_text: u.water.goal_text.clone(),
            start_text: u.water.start_text.clone(),
            end_text: u.water.end_text.clone(),
            every_text: u.water.every_text.clone(),
            test_label: u.water.test_label.clone(),
            sound_label: u.water.sound_label.clone(),
            sound_on: u.water.sound_on,
            toggle_label: u.water.toggle_label.clone(),
        };
        row.expected.web_strings = Some(web.clone());
        row.expected.timer_strings = Some(timer.clone());
        row.expected.water_strings = Some(water.clone());
        assert!(evaluate_row(&row).passed(), "correct strings must pass");

        let mut wrong_web = row.clone();
        wrong_web.expected.web_strings.as_mut().unwrap().add_site = "Open browser".into();
        let result = evaluate_row(&wrong_web);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("web_strings")));

        let mut wrong_timer = row.clone();
        wrong_timer.expected.timer_strings.as_mut().unwrap().text = "0:00 tersisa".into();
        let result = evaluate_row(&wrong_timer);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("timer_strings")));

        let mut wrong_water = row.clone();
        wrong_water.expected.water_strings.as_mut().unwrap().schedule = "9 kali sehari".into();
        let result = evaluate_row(&wrong_water);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("water_strings")));
    }

    #[test]
    fn golden_probe_detects_dishonest_utility_capability_claims() {
        let lines = AppState::default().utility_fingerprint();
        let mut row = synthetic_row();
        row.expected.utility_fingerprint = Some(lines.clone());
        assert!(evaluate_row(&row).passed(), "default utility fingerprint must pass");

        // No embedded browser and no auto-paste may be claimed by any row.
        let web_index = lines.iter().position(|l| l.starts_with("web|")).unwrap();
        let clip_index = lines.iter().position(|l| l.starts_with("clipboard|")).unwrap();
        let mut lying = row.clone();
        lying.expected.utility_fingerprint.as_mut().unwrap()[web_index] =
            lines[web_index].replace("no embedded browser", "embedded browser ready");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("utility_fingerprint")));

        let mut lying = row;
        lying.expected.utility_fingerprint.as_mut().unwrap()[clip_index] =
            lines[clip_index].replace("auto_pastes=0", "auto_pastes=1");
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("utility_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_a_lying_extras_fingerprint() {
        let mut row = synthetic_row();
        let lines = AppState::default().extras_fingerprint();
        row.expected.extras_fingerprint = Some(lines.clone());
        assert!(evaluate_row(&row).passed(), "default extras fingerprint must pass");

        // A falsified request shape or an unverified resume offer must fail
        // the probe; no row may claim a source that was never recorded.
        let request_index = lines.iter().position(|l| l.starts_with("weather-request|")).unwrap();
        let mut lying = row.clone();
        lying.expected.extras_fingerprint.as_mut().unwrap()[request_index] =
            lines[request_index].replace("latitude=-6.2088", "latitude=0");
        let result = evaluate_row(&lying);
        assert!(result.failures.iter().any(|f| f.contains("extras_fingerprint")));

        let resume_index = lines.iter().position(|l| l.starts_with("extras-resume|")).unwrap();
        let mut lying = row;
        lying.expected.extras_fingerprint.as_mut().unwrap()[resume_index] =
            lines[resume_index].replace("offer=false", "offer=true");
        let result = evaluate_row(&lying);
        assert!(result.failures.iter().any(|f| f.contains("extras_fingerprint")));
    }

    #[test]
    fn golden_probe_detects_wrong_extras_strings() {
        let mut row = synthetic_row();
        let view = AppState::default().extras_snapshot();
        row.expected.extras_strings = Some(crate::golden::ExtrasStringsExpected {
            weather_text: view.weather_text.clone(),
            next_event_text: view.next_event_text.clone(),
            weather_status: view.weather_status.clone(),
            calendar_status: view.calendar_status.clone(),
            resume_status: view.resume_status.clone(),
            service_text: view.service_text.clone(),
            service_action: view.service_action.clone(),
            service_dismiss: view.service_dismiss.clone(),
            last_download: view.last_download.clone(),
            resume_offer: view.resume_offer,
            notice_lines: view.notice_lines.clone(),
            request_lines: view.request_lines.clone(),
        });
        assert!(evaluate_row(&row).passed(), "correct extras strings must pass");

        let mut lying = row;
        lying.expected.extras_strings.as_mut().unwrap().weather_text = "99°C · Cerah".into();
        let result = evaluate_row(&lying);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("extras_strings")));
    }

    fn committed_stub_row(id: &str) -> GoldenRow {
        load()
            .rows
            .into_iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("missing committed row {id}"))
    }

    #[test]
    fn golden_stub_rows_cover_deck_and_calls() {
        for (id, token, copy) in [
            ("EXP-STUB-008", "deck", "Deck - not implemented in the native build yet."),
            ("EXP-STUB-CALLS-009", "calls", "Calls - not implemented in the native build yet."),
        ] {
            let row = committed_stub_row(id);
            assert_eq!(row.expected.active_tab.as_deref(), Some(token));
            assert_eq!(row.expected.stub_text.as_deref(), Some(copy));
            let s = row.expected.stub_strings.as_ref().unwrap_or_else(|| panic!("{id} stub_strings"));
            assert_eq!(s.token, token);
            assert_eq!(s.native_copy, copy);
            assert_eq!(s.native_status, "STUB");
            assert!(!s.active);
            assert_eq!(s.action_count, 0);
            let fp = row.expected.stub_fingerprint.as_ref().unwrap_or_else(|| panic!("{id} fingerprint"));
            assert!(fp.iter().any(|l| l.contains("fabricated_success=0")));
            assert!(evaluate_row(&row).passed(), "{id} must pass as committed");
        }
    }

    #[test]
    fn golden_probe_detects_lying_stub_copy() {
        let mut row = committed_stub_row("EXP-STUB-008");
        row.expected.stub_strings.as_mut().unwrap().native_copy = "Deck is now active".into();
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("stub_strings")));
    }

    #[test]
    fn golden_probe_detects_fabricated_stub_success() {
        let mut row = committed_stub_row("EXP-STUB-CALLS-009");
        let fp = row.expected.stub_fingerprint.as_mut().unwrap();
        let index = fp.iter().position(|l| l.starts_with("honesty|")).unwrap();
        fp[index] = fp[index].replace("fabricated_success=0", "fabricated_success=1");
        let result = evaluate_row(&row);
        assert!(!result.passed());
        assert!(result.failures.iter().any(|f| f.contains("stub_fingerprint")));
    }
}
