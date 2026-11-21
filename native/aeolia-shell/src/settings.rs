//! Settings surface and persisted schema (issues #14/#15, ADR-0002/0004/0005).
//!
//! Source of truth is the current working tree. All twelve pages reproduce the
//! exact labels, descriptions and default control states from
//! `src/settings/settings.ts:737-1049`; shell chrome comes from
//! `src/settings/settings.html:10-27`. Persisted defaults and clamp/migration
//! rules mirror `src/main/settings.ts:7-341` (settings.json) and
//! `src/main/store.ts:11-111` (state.json).
//!
//! This module owns **no canonical island state**. It builds immutable views
//! (`SettingsSnapshot`) for the egui renderer and returns `SettingIntent`s.
//! `AppState::apply` is the only module allowed to mutate `CoreSettings`.
//!
//! Persistence is a narrow adapter (`SettingsStore` / `StateStore`) with an
//! in-memory store used by the deterministic self-test (no real HOME write)
//! and a file store for the interactive app. Both round-trip the same JSON.
//!
//! Honest native limitations (documented subset per issue #15 AC): settings
//! values are persisted and displayed exactly, but OS capabilities that the
//! native build does not own are shown as `not available in native build`
//! with no fabricated success. Specifically: global hotkey re-registration,
//! live meeting/network/download detection, weather/iCal fetching, audio/file
//! pickers, adhan playback, and screen capture/encoding (encoder NO-GO). The
//! Keys/Meetings/Calendar/Worship/Capture pages expose their real persisted
//! controls plus an explicit unsupported note; no cloud/package identity,
//! meeting state, download result or notification permission is invented.

use crate::geometry::{
    effective_scale_pct, GeometrySettings, IslandPosition, IslandScale, IslandStyle, MonitorRect,
    CARD_LOGICAL_WIDTH, DEFAULT_ANIMATION_MS,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Page registry — stable route, all twelve pages implemented in #15
// ---------------------------------------------------------------------------

/// Deterministic content reservation for the Settings surface. Like the panel
/// heights in `panels.rs`, this is a fixture measurement, not a pixel gate.
pub const SETTINGS_MEASURED_CONTENT_HEIGHT: i64 = 204;

/// Exact `PAGES` order from `src/settings/settings.ts:6-7`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Appearance,
    Robot,
    Island,
    Panels,
    Keys,
    Music,
    Meetings,
    Calendar,
    Worship,
    Capture,
    About,
}

pub const SETTINGS_PAGES: [SettingsPage; 12] = [
    SettingsPage::General,
    SettingsPage::Appearance,
    SettingsPage::Robot,
    SettingsPage::Island,
    SettingsPage::Panels,
    SettingsPage::Keys,
    SettingsPage::Music,
    SettingsPage::Meetings,
    SettingsPage::Calendar,
    SettingsPage::Worship,
    SettingsPage::Capture,
    SettingsPage::About,
];

impl SettingsPage {
    pub fn token(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Robot => "Robot",
            Self::Island => "Island",
            Self::Panels => "Panels",
            Self::Keys => "Keys",
            Self::Music => "Music",
            Self::Meetings => "Meetings",
            Self::Calendar => "Calendar",
            Self::Worship => "Worship",
            Self::Capture => "Capture",
            Self::About => "About",
        }
    }

    pub fn parse(value: &str) -> Self {
        for page in SETTINGS_PAGES {
            if page.token().eq_ignore_ascii_case(value) {
                return page;
            }
        }
        Self::General
    }

    /// Issue #15 flipped every registered page to a real native page. The
    /// route, one-AppState ownership and persistence seam are unchanged.
    pub fn implemented(self) -> bool {
        let _ = self;
        true
    }

    pub fn index(self) -> usize {
        SETTINGS_PAGES.iter().position(|p| *p == self).unwrap_or(0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPageEntry {
    pub token: &'static str,
    pub implemented: bool,
}

pub fn page_registry() -> Vec<SettingsPageEntry> {
    SETTINGS_PAGES
        .iter()
        .map(|p| SettingsPageEntry { token: p.token(), implemented: p.implemented() })
        .collect()
}

// ---------------------------------------------------------------------------
// Core settings — full settings.json contract, working-tree defaults
// ---------------------------------------------------------------------------

/// One user worship schedule entry (`src/main/settings.ts:90,192`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorshipItem {
    pub day: i64,
    pub time: String,
    pub label: String,
}

impl Default for WorshipItem {
    fn default() -> Self {
        Self { day: 0, time: "08:00".to_string(), label: "Sunday service".to_string() }
    }
}

/// The complete persisted `settings.json` schema. Field names mirror the
/// working-tree keys (`src/main/settings.ts:7-102`) so the JSON contract stays
/// recognizable; `islandOffset` is stored as `islandOffsetX`/`islandOffsetY`
/// from #14. Unknown/missing fields fall back to working-tree defaults and
/// every numeric/enum field is clamped honestly, never panicking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct CoreSettings {
    // ---- Geometry (Island + Appearance pages) ----
    pub islandPosition: String,
    pub islandStyle: String,
    pub islandScale: String,
    pub edgeMargin: i64,
    pub islandOffsetX: i64,
    pub islandOffsetY: i64,
    pub cardWidth: i64,
    pub animationMs: i64,

    // ---- Persisted sizes (no Settings control; schema fidelity) ----
    pub miniWidth: i64,
    pub miniHeight: i64,
    pub pillWidth: i64,
    pub pillHeight: i64,
    pub openWidth: i64,
    pub openHeight: i64,

    // ---- General page ----
    pub runAtStartup: bool,
    pub pollIntervalMs: i64,
    pub slimStrip: bool,
    pub hiddenUntilHover: bool,
    pub openAction: String,
    pub hoverIdleResetMs: i64,

    // ---- Appearance page ----
    pub surface: String,
    pub accent: String,
    pub glassLevel: i64,
    pub islandContent: String,
    pub barOrder: Vec<String>,

    // ---- Robot page ----
    pub robotEyeColor: String,
    pub robotAccessory: String,
    pub robotEyeMovement: String,
    pub robotIdleOnly: bool,
    pub robotIdleAfterMs: i64,
    pub robotBatteryExpressions: bool,
    pub robotHoldsItems: bool,

    // ---- Island page ----
    pub openDelayMs: i64,
    pub openDelayBusyMs: i64,
    pub monitor: String,
    pub miniMode: String,
    pub miniTrigger: String,
    pub mediaMiniBehavior: String,
    pub catGreeting: bool,
    pub catIdleCenter: bool,

    // ---- Panels page ----
    pub visibleTabs: Vec<String>,

    // ---- Keys page ----
    pub hotkeyOpen: String,
    pub hotkeyPlayPause: String,

    // ---- Music page ----
    pub pillLyrics: bool,
    pub visualizer: String,
    pub musicCardBackground: String,
    pub musicCardProgress: String,
    pub lyricsSpeed: f64,
    pub lyricsOffsetSec: f64,
    pub lyricsText: String,

    // ---- Meetings page ----
    pub meetingAuto: bool,
    pub meetingMicButton: bool,
    pub meetingIgnoreApps: Vec<String>,
    pub cameraMode: String,
    pub noticeOpenLinks: bool,
    pub notifyDownloads: bool,
    pub notifyInternet: bool,
    pub notifyResumeMusic: bool,

    // ---- Calendar page ----
    pub weatherEnabled: bool,
    pub weatherRainAlert: bool,
    pub calendarIcalUrl: String,
    pub calendarCountdown: bool,

    // ---- Worship page ----
    pub worshipMode: String,
    pub worshipRemind: bool,
    pub worshipCountdown: bool,
    pub worshipPauseMusic: bool,
    pub worshipImsakIftar: bool,
    pub worshipOther: Vec<WorshipItem>,
    pub adhanEnabled: bool,
    pub adhanVolume: i64,
    pub adhanFajr: bool,
    pub adhanFile: String,

    // ---- Capture page ----
    pub captureShortcut: String,
    pub captureShowIsland: bool,
    pub captureMic: bool,
    pub captureClipboard: bool,
    pub captureShotDir: String,
    pub captureVideoDir: String,
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            islandPosition: "center".to_string(),
            islandStyle: "dynamic".to_string(),
            islandScale: "auto".to_string(),
            edgeMargin: 4,
            islandOffsetX: 0,
            islandOffsetY: 0,
            cardWidth: CARD_LOGICAL_WIDTH,
            animationMs: DEFAULT_ANIMATION_MS,

            miniWidth: 64,
            miniHeight: 14,
            pillWidth: 150,
            pillHeight: 36,
            openWidth: 360,
            openHeight: 92,

            runAtStartup: false,
            pollIntervalMs: 500,
            slimStrip: false,
            hiddenUntilHover: false,
            openAction: "last".to_string(),
            hoverIdleResetMs: 60,

            surface: "Black".to_string(),
            accent: "#e9eef7".to_string(),
            glassLevel: 55,
            islandContent: "clock-robot".to_string(),
            barOrder: vec![
                "clock".to_string(),
                "cat".to_string(),
                "battery".to_string(),
                "media".to_string(),
                "mic".to_string(),
            ],

            robotEyeColor: "#46e0dc".to_string(),
            robotAccessory: "none".to_string(),
            robotEyeMovement: "relaxed".to_string(),
            robotIdleOnly: false,
            robotIdleAfterMs: 30000,
            robotBatteryExpressions: true,
            robotHoldsItems: false,

            openDelayMs: 150,
            openDelayBusyMs: 400,
            monitor: "main".to_string(),
            miniMode: "clock".to_string(),
            miniTrigger: "fullscreen".to_string(),
            mediaMiniBehavior: "mini".to_string(),
            catGreeting: true,
            catIdleCenter: true,

            visibleTabs: vec![
                "web".into(), "notifications".into(), "shelf".into(), "clipboard".into(),
                "music".into(), "today".into(), "controls".into(), "panels".into(),
            ],

            hotkeyOpen: "Ctrl+Alt+N".to_string(),
            hotkeyPlayPause: "Ctrl+Alt+P".to_string(),

            pillLyrics: false,
            visualizer: "pixels".to_string(),
            musicCardBackground: "album".to_string(),
            musicCardProgress: "Wave".to_string(),
            lyricsSpeed: 1.0,
            lyricsOffsetSec: 0.0,
            lyricsText: String::new(),

            meetingAuto: true,
            meetingMicButton: true,
            meetingIgnoreApps: Vec::new(),
            cameraMode: "both".to_string(),
            noticeOpenLinks: true,
            notifyDownloads: false,
            notifyInternet: false,
            notifyResumeMusic: false,

            weatherEnabled: false,
            weatherRainAlert: false,
            calendarIcalUrl: String::new(),
            calendarCountdown: true,

            worshipMode: "prayer".to_string(),
            worshipRemind: true,
            worshipCountdown: true,
            worshipPauseMusic: false,
            worshipImsakIftar: false,
            worshipOther: vec![WorshipItem::default()],
            adhanEnabled: false,
            adhanVolume: 70,
            adhanFajr: true,
            adhanFile: String::new(),

            captureShortcut: "default".to_string(),
            captureShowIsland: false,
            captureMic: false,
            captureClipboard: true,
            captureShotDir: String::new(),
            captureVideoDir: String::new(),
        }
    }
}

impl CoreSettings {
    /// Build persisted settings from the pure fixture geometry used by the
    /// Golden Matrix and self-test. All non-geometry values stay at defaults.
    pub fn from_geometry(g: GeometrySettings) -> Self {
        let scale = match g.scale {
            IslandScale::Auto => "auto".to_string(),
            IslandScale::Fixed(pct) => pct.to_string(),
        };
        let position = match g.position {
            IslandPosition::Left => "left",
            IslandPosition::LeftSide => "left-side",
            IslandPosition::Center => "center",
            IslandPosition::Right => "right",
            IslandPosition::RightSide => "right-side",
        };
        Self {
            islandPosition: position.to_string(),
            islandStyle: if g.style == IslandStyle::Notched { "notched" } else { "dynamic" }.to_string(),
            islandScale: scale,
            edgeMargin: g.edge_margin,
            islandOffsetX: g.offset_x,
            islandOffsetY: g.offset_y,
            cardWidth: g.card_width,
            animationMs: g.animation_ms,
            ..Self::default()
        }
    }

    /// Convert to the pure geometry inputs. Parse helpers fall back to the
    /// working-tree defaults for unknown strings, so bad JSON cannot crash.
    pub fn to_geometry(&self) -> GeometrySettings {
        GeometrySettings {
            position: IslandPosition::parse(&self.islandPosition),
            style: IslandStyle::parse(&self.islandStyle),
            scale: IslandScale::parse(&self.islandScale),
            edge_margin: self.edgeMargin,
            offset_x: self.islandOffsetX,
            offset_y: self.islandOffsetY,
            card_width: self.cardWidth,
            animation_ms: self.animationMs,
        }
        .clamped()
    }

    /// Re-apply the working-tree clamps after a load or an edit. Mirrors
    /// `src/main/settings.ts:238-340` and the pure geometry clamps. Every
    /// value is normalized in place; no field is ever left in an invalid state.
    pub fn clamped(mut self) -> Self {
        let geo = self.to_geometry();
        self.islandPosition = match geo.position {
            IslandPosition::Left => "left",
            IslandPosition::LeftSide => "left-side",
            IslandPosition::Center => "center",
            IslandPosition::Right => "right",
            IslandPosition::RightSide => "right-side",
        }
        .to_string();
        self.islandStyle = if geo.style == IslandStyle::Notched { "notched" } else { "dynamic" }.to_string();
        self.islandScale = match geo.scale {
            IslandScale::Auto => "auto".to_string(),
            IslandScale::Fixed(pct) => pct.to_string(),
        };
        self.edgeMargin = geo.edge_margin;
        self.islandOffsetX = geo.offset_x.clamp(-4000, 4000);
        self.islandOffsetY = geo.offset_y.clamp(-4000, 4000);
        self.cardWidth = geo.card_width;
        self.animationMs = geo.animation_ms;

        // Persisted sizes: working-tree merge() fixes heights and clamps widths
        // (`src/main/settings.ts:240-252`). Legacy default notch sizes migrate
        // in `from_json` where the raw JSON is still available.
        self.pillHeight = 36;
        self.pillWidth = self.pillWidth.clamp(110, 180);
        self.openHeight = 92;
        self.openWidth = self.openWidth.clamp(320, 520);
        self.miniWidth = self.miniWidth.clamp(1, 4000);
        self.miniHeight = self.miniHeight.clamp(1, 4000);

        self.pollIntervalMs = self.pollIntervalMs.clamp(200, 1500);
        self.hoverIdleResetMs = self.hoverIdleResetMs.clamp(0, 600);
        self.glassLevel = self.glassLevel.clamp(20, 90);
        self.openDelayMs = self.openDelayMs.clamp(0, 600);
        self.openDelayBusyMs = self.openDelayBusyMs.clamp(0, 1000);
        self.robotIdleAfterMs = self.robotIdleAfterMs.clamp(5000, 120000);
        self.adhanVolume = self.adhanVolume.clamp(0, 100);
        self.lyricsSpeed = if self.lyricsSpeed.is_finite() { self.lyricsSpeed.clamp(0.5, 2.0) } else { 1.0 };
        self.lyricsOffsetSec = if self.lyricsOffsetSec.is_finite() {
            (self.lyricsOffsetSec.clamp(-5.0, 5.0) * 10.0).round() / 10.0
        } else {
            0.0
        };
        self.lyricsText.truncate(20000);
        self.calendarIcalUrl.truncate(500);

        self.openAction = whitelist(self.openAction, &["last", "music"], "last");
        self.islandContent = whitelist(self.islandContent, &["clock-battery", "clock-robot", "robot-only"], "clock-robot");
        self.robotAccessory = whitelist(self.robotAccessory, &["none", "glasses", "hat", "headphones"], "none");
        self.robotEyeMovement = whitelist(self.robotEyeMovement, &["relaxed", "cursor"], "relaxed");
        self.robotEyeColor = whitelist(
            self.robotEyeColor,
            &["#46e0dc", "#6ea8ff", "#b48cff", "#ff8fc7", "#e9c46a", "#ff9c6b", "#ffffff"],
            "#46e0dc",
        );
        self.surface = whitelist(
            self.surface,
            &["Black", "Pure black", "Graphite", "Glass", "Acrylic", "Rosé", "Lavender", "Peach",
              "Sakura", "Candy glass", "Matcha", "Aurora", "Dusk", "Neon", "Liquid glass", "Translucent"],
            "Black",
        );
        self.visualizer = whitelist(self.visualizer, &["pixels", "bars"], "pixels");
        self.musicCardBackground = whitelist(self.musicCardBackground, &["album", "plain"], "album");
        self.musicCardProgress = whitelist(
            self.musicCardProgress,
            &["Wave", "Pixels", "Comet", "Song shape", "Simple", "Hearts"],
            "Wave",
        );
        self.monitor = whitelist(self.monitor, &["main", "cursor"], "main");
        self.miniMode = whitelist(self.miniMode, &["off", "hide", "clock", "clock-date", "cat"], "clock");
        self.miniTrigger = whitelist(self.miniTrigger, &["fullscreen", "busy", "maximized"], "fullscreen");
        self.mediaMiniBehavior = whitelist(self.mediaMiniBehavior, &["keep", "mini", "hide"], "mini");
        self.worshipMode = whitelist(self.worshipMode, &["prayer", "other", "off"], "prayer");
        self.cameraMode = whitelist(self.cameraMode, &["shortcut", "privacy", "both"], "both");
        self.captureShortcut = whitelist(self.captureShortcut, &["default", "off"], "default");
        if self.accent.is_empty() {
            self.accent = "#e9eef7".to_string();
        }

        // The Settings tab strip keeps working-tree membership order and drops
        // unknown tokens. `panels` is in the default list (`settings.ts:130`)
        // even though it is pinned, so keep it valid rather than stripping it.
        let tab_tokens = [
            "web", "notifications", "shelf", "clipboard", "music", "today", "sholat",
            "timer", "reminders", "water", "capture", "controls", "deck", "calls", "panels",
        ];
        self.visibleTabs = dedupe_filter(&self.visibleTabs, &tab_tokens);

        let bar_tokens = ["clock", "cat", "battery", "media", "mic"];
        let mut order = dedupe_filter(&self.barOrder, &bar_tokens);
        for token in bar_tokens {
            if !order.iter().any(|b| b == token) {
                order.push(token.to_string());
            }
        }
        self.barOrder = order;

        self.meetingIgnoreApps = self
            .meetingIgnoreApps
            .iter()
            .take(40)
            .cloned()
            .collect();
        self.worshipOther = self
            .worshipOther
            .iter()
            .filter(|x| !x.label.is_empty() && !x.time.is_empty())
            .take(20)
            .cloned()
            .collect();
        if self.worshipOther.is_empty() {
            self.worshipOther = vec![WorshipItem::default()];
        }
        self
    }

    /// What the Appearance slider shows when Auto is selected: the resolved
    /// percentage for the current monitor (`src/settings/settings.ts:853-858`).
    pub fn auto_scale_pct(&self, monitor_width_dip: i32) -> i64 {
        effective_scale_pct(&self.to_geometry(), monitor_width_dip)
    }
}

fn whitelist(mut value: String, allowed: &[&str], fallback: &str) -> String {
    if !allowed.contains(&value.as_str()) {
        value = fallback.to_string();
    }
    value
}

fn dedupe_filter(values: &[String], allowed: &[&str]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for value in values {
        if allowed.contains(&value.as_str()) && seen.insert(value.clone()) {
            out.push(value.clone());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Persisted state.json schema (src/main/store.ts:11-111)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct StoreSite {
    pub id: String,
    pub name: String,
    pub url: String,
}
impl Default for StoreSite {
    fn default() -> Self { Self { id: String::new(), name: String::new(), url: String::new() } }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct StoreShelfItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size: i64,
    pub at: i64,
}
impl Default for StoreShelfItem {
    fn default() -> Self { Self { id: String::new(), name: String::new(), path: String::new(), size: 0, at: 0 } }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct StoreClip {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub at: i64,
}
impl Default for StoreClip {
    fn default() -> Self { Self { id: String::new(), kind: "text".into(), text: String::new(), at: 0 } }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct StoreNotice {
    pub id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub at: i64,
    pub aumid: Option<String>,
}
impl Default for StoreNotice {
    fn default() -> Self {
        Self { id: String::new(), app: String::new(), title: String::new(), body: String::new(), at: 0, aumid: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct StoreTask {
    pub id: String,
    pub name: String,
    pub done: bool,
}
impl Default for StoreTask {
    fn default() -> Self { Self { id: String::new(), name: String::new(), done: false } }
}

/// Full `state.json` schema and working-tree defaults (`src/main/store.ts`).
/// Settings pages only edit `settings.json` keys, but the persisted schema is
/// modeled here so no working-tree key is silently lost on the native path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct CoreStore {
    pub lastTab: String,
    pub sites: Vec<StoreSite>,
    pub shelf: Vec<StoreShelfItem>,
    pub clips: Vec<StoreClip>,
    pub notices: Vec<StoreNotice>,
    pub tasks: Vec<StoreTask>,
    pub waterMl: i64,
    pub waterGoalMl: i64,
    pub waterStartHour: i64,
    pub waterEndHour: i64,
    pub waterEveryMin: i64,
    pub waterEnabled: bool,
    pub waterSound: bool,
    pub waterDay: String,
    pub eyeBreakMin: i64,
    pub eyeBreakSound: bool,
    pub prayerCity: String,
    pub greetingSeen: bool,
}

impl Default for CoreStore {
    fn default() -> Self {
        Self {
            lastTab: "web".to_string(),
            sites: vec![
                StoreSite { id: "ytmusic".into(), name: "YT Music".into(), url: "https://music.youtube.com".into() },
                StoreSite { id: "youtube".into(), name: "YouTube".into(), url: "https://www.youtube.com".into() },
                StoreSite { id: "spotify".into(), name: "Spotify".into(), url: "https://open.spotify.com".into() },
            ],
            shelf: Vec::new(),
            clips: Vec::new(),
            notices: Vec::new(),
            tasks: Vec::new(),
            waterMl: 0,
            waterGoalMl: 2000,
            waterStartHour: 8,
            waterEndHour: 22,
            waterEveryMin: 60,
            waterEnabled: false,
            waterSound: true,
            waterDay: String::new(),
            eyeBreakMin: 0,
            eyeBreakSound: true,
            prayerCity: "Jakarta".to_string(),
            greetingSeen: false,
        }
    }
}

impl CoreStore {
    /// Apply the `store.ts:83-100` validation/caps; wrong JSON types fall back
    /// to working-tree defaults instead of panicking.
    pub fn clamped(mut self) -> Self {
        self.waterGoalMl = self.waterGoalMl.clamp(500, 5000);
        self.waterStartHour = self.waterStartHour.clamp(0, 23);
        self.waterEndHour = self.waterEndHour.clamp(0, 23);
        self.waterEveryMin = self.waterEveryMin.clamp(15, 180);
        self.waterMl = self.waterMl.max(0);
        self.eyeBreakMin = self.eyeBreakMin.max(0);
        if self.prayerCity.is_empty() {
            self.prayerCity = "Jakarta".to_string();
        }
        self.shelf.truncate(24);
        self.clips.truncate(24);
        self.notices.truncate(24);
        self
    }
}

// ---------------------------------------------------------------------------
// Deterministic JSON round-trip (pure; no file I/O)
// ---------------------------------------------------------------------------

pub fn to_json(core: &CoreSettings) -> String {
    serde_json::to_string_pretty(core).expect("CoreSettings must serialize")
}

/// Parse persisted JSON with honest fallback: malformed JSON, a wrong type or
/// a missing field never panics; the working-tree default is used instead.
/// Legacy size/style migrations are applied here where the raw JSON is still
/// available (`src/main/settings.ts:107-111,212,248-251,317-319`).
pub fn from_json(json: &str) -> CoreSettings {
    // Legacy files wrote islandScale as a number (or one of 85/120/140).
    // Normalize that one field before deserializing so the rest of a valid
    // settings object is not discarded by a single legacy type mismatch.
    let mut value: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let legacy_numeric_scale = if let Value::Object(ref mut raw) = value {
        let numeric = raw.get("islandScale").and_then(Value::as_i64);
        if let Some(scale) = numeric {
            raw.insert("islandScale".to_string(), Value::String(scale.to_string()));
        }
        numeric
    } else {
        None
    };
    let mut core: CoreSettings = serde_json::from_value(value.clone()).unwrap_or_default();
    if let Value::Object(raw) = &value {
        // Notch sizes shipped by earlier builds snap to the current default.
        let mini_legacy = [(64, 14), (150, 32), (112, 26)];
        let legacy_mini = raw.get("mini").and_then(Value::as_object).and_then(|m| {
            let w = m.get("width").and_then(Value::as_i64)?;
            let h = m.get("height").and_then(Value::as_i64)?;
            Some(mini_legacy.iter().any(|(lw, lh)| *lw == w && *lh == h))
        }).unwrap_or(false);
        if legacy_mini {
            core.miniWidth = 64;
            core.miniHeight = 14;
        }
        if raw.get("pill").and_then(Value::as_object)
            .and_then(|p| p.get("width")).and_then(Value::as_i64) == Some(138)
        {
            core.pillWidth = 150;
        }
        // Fixed percents written before the slider existed map onto the
        // nearest current step; other numbers fall through clamped().
        if let Some(scale) = legacy_numeric_scale {
            core.islandScale = match scale {
                85 => "90".to_string(),
                120 => "115".to_string(),
                140 => "130".to_string(),
                other => other.to_string(),
            };
        }
        // Builds before islandScale existed wrote meetingAuto:false from the
        // old inert default; wake it up for those files only.
        if raw.get("islandScale").is_none()
            && raw.get("meetingAuto").and_then(Value::as_bool) == Some(false)
        {
            core.meetingAuto = true;
        }
    }
    core.clamped()
}

pub fn store_to_json(store: &CoreStore) -> String {
    serde_json::to_string_pretty(store).expect("CoreStore must serialize")
}

pub fn store_from_json(json: &str) -> CoreStore {
    serde_json::from_str::<CoreStore>(json)
        .unwrap_or_default()
        .clamped()
}

// ---------------------------------------------------------------------------
// Persistence adapters
// ---------------------------------------------------------------------------

pub trait SettingsStore {
    fn load(&self) -> CoreSettings;
    fn save(&self, core: &CoreSettings) -> Result<(), String>;
    fn describe(&self) -> String;
}

/// In-memory store for the deterministic self-test and unit tests. No file is
/// touched, so no real user HOME is written during verification.
#[derive(Debug, Default)]
pub struct MemorySettingsStore {
    current: RefCell<CoreSettings>,
    saves: RefCell<usize>,
}

impl MemorySettingsStore {
    pub fn save_count(&self) -> usize {
        *self.saves.borrow()
    }
}

impl SettingsStore for MemorySettingsStore {
    fn load(&self) -> CoreSettings {
        self.current.borrow().clone()
    }

    fn save(&self, core: &CoreSettings) -> Result<(), String> {
        *self.current.borrow_mut() = core.clone();
        *self.saves.borrow_mut() += 1;
        Ok(())
    }

    fn describe(&self) -> String {
        "in-memory fixture (no HOME write)".to_string()
    }
}

/// Local application-data JSON file. The path is injectable so tests can point
/// it at a temp dir; `default_path()` mirrors the working-tree userData file.
pub struct FileSettingsStore {
    path: PathBuf,
}

impl FileSettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_path() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self::new(base.join("Aeolia").join("settings.json"))
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }
}

impl SettingsStore for FileSettingsStore {
    fn load(&self) -> CoreSettings {
        match fs::read_to_string(&self.path) {
            Ok(json) => from_json(&json),
            Err(_) => CoreSettings::default().clamped(),
        }
    }

    fn save(&self, core: &CoreSettings) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create settings dir: {e}"))?;
        }
        fs::write(&self.path, to_json(core)).map_err(|e| format!("cannot write settings file: {e}"))
    }

    fn describe(&self) -> String {
        self.path.to_string_lossy().to_string()
    }
}

/// In-memory state.json adapter used by schema round-trip tests.
#[derive(Debug, Default)]
pub struct MemoryStateStore {
    current: RefCell<CoreStore>,
    saves: RefCell<usize>,
}

impl MemoryStateStore {
    pub fn save_count(&self) -> usize {
        *self.saves.borrow()
    }
}

/// File state.json adapter; path injectable for temp-dir tests.
pub struct FileStateStore {
    path: PathBuf,
}

impl FileStateStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_path() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self::new(base.join("Aeolia").join("state.json"))
    }
}

impl MemoryStateStore {
    pub fn load(&self) -> CoreStore {
        self.current.borrow().clone()
    }

    pub fn save(&self, store: &CoreStore) -> Result<(), String> {
        *self.current.borrow_mut() = store.clone().clamped();
        *self.saves.borrow_mut() += 1;
        Ok(())
    }
}

impl FileStateStore {
    pub fn load(&self) -> CoreStore {
        match fs::read_to_string(&self.path) {
            Ok(json) => store_from_json(&json),
            Err(_) => CoreStore::default().clamped(),
        }
    }

    pub fn save(&self, store: &CoreStore) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create state dir: {e}"))?;
        }
        fs::write(&self.path, store_to_json(&store.clone().clamped()))
            .map_err(|e| format!("cannot write state file: {e}"))
    }
}

// ---------------------------------------------------------------------------
// Setting intents — emitted by the UI, applied only by AppState
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum SettingIntent {
    OpenSettings,
    CloseSettings,
    SelectPage(SettingsPage),
    SetCardWidth(i64),
    SetPosition(IslandPosition),
    SetStyle(IslandStyle),
    SetScale(IslandScale),
    SetEdgeMargin(i64),
    SetOffset(i64, i64),
    ResetOffset,
    SetAnimationMs(i64),
    /// Generic edit for the many non-geometry controls. The key is validated
    /// against a whitelist in `apply_to`; unknown keys are honest no-ops.
    SetBool(String, bool),
    SetNumber(String, i64),
    SetText(String, String),
    /// Fractional settings (`lyricsSpeed`, `lyricsOffsetSec`).
    SetFloat(String, f64),
    /// String-list settings (`visibleTabs`, `barOrder`, `meetingIgnoreApps`).
    SetStringList(String, Vec<String>),
    /// The user worship schedule editor.
    SetWorshipOther(Vec<WorshipItem>),
}

impl SettingIntent {
    /// Machine-readable parse used by `--self-test` and the Golden Matrix.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "OpenSettings" => return Some(Self::OpenSettings),
            "CloseSettings" => return Some(Self::CloseSettings),
            "ResetOffset" => return Some(Self::ResetOffset),
            _ => {}
        }
        if let Some(rest) = value.strip_prefix("SettingsPage(").and_then(|s| s.strip_suffix(')')) {
            return Some(Self::SelectPage(SettingsPage::parse(rest)));
        }
        if let Some(rest) = value.strip_prefix("SetCardWidth(").and_then(|s| s.strip_suffix(')')) {
            return rest.parse::<i64>().ok().map(Self::SetCardWidth);
        }
        if let Some(rest) = value.strip_prefix("SetPosition(").and_then(|s| s.strip_suffix(')')) {
            return Some(Self::SetPosition(IslandPosition::parse(rest)));
        }
        if let Some(rest) = value.strip_prefix("SetStyle(").and_then(|s| s.strip_suffix(')')) {
            return Some(Self::SetStyle(IslandStyle::parse(rest)));
        }
        if let Some(rest) = value.strip_prefix("SetScale(").and_then(|s| s.strip_suffix(')')) {
            let scale = if rest == "auto" { IslandScale::Auto } else { IslandScale::parse(rest) };
            return Some(Self::SetScale(scale));
        }
        if let Some(rest) = value.strip_prefix("SetEdgeMargin(").and_then(|s| s.strip_suffix(')')) {
            return rest.parse::<i64>().ok().map(Self::SetEdgeMargin);
        }
        if let Some(rest) = value.strip_prefix("SetOffset(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.split(',');
            let x = parts.next()?.parse::<i64>().ok()?;
            let y = parts.next()?.parse::<i64>().ok()?;
            return Some(Self::SetOffset(x, y));
        }
        if let Some(rest) = value.strip_prefix("SetAnimationMs(").and_then(|s| s.strip_suffix(')')) {
            return rest.parse::<i64>().ok().map(Self::SetAnimationMs);
        }
        if let Some(rest) = value.strip_prefix("SetBool(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.split(',');
            let key = parts.next()?.to_string();
            let v = parts.next()?.parse::<bool>().ok()?;
            return Some(Self::SetBool(key, v));
        }
        if let Some(rest) = value.strip_prefix("SetNumber(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.split(',');
            let key = parts.next()?.to_string();
            let v = parts.next()?.parse::<i64>().ok()?;
            return Some(Self::SetNumber(key, v));
        }
        if let Some(rest) = value.strip_prefix("SetFloat(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.split(',');
            let key = parts.next()?.to_string();
            let v = parts.next()?.parse::<f64>().ok()?;
            return Some(Self::SetFloat(key, v));
        }
        if let Some(rest) = value.strip_prefix("SetList(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.split(',');
            let key = parts.next()?.to_string();
            let values = parts.filter(|s| !s.is_empty()).map(str::to_string).collect();
            return Some(Self::SetStringList(key, values));
        }
        if let Some(rest) = value.strip_prefix("SetWorship(").and_then(|s| s.strip_suffix(')')) {
            let mut items = Vec::new();
            for part in rest.split(';').filter(|s| !s.is_empty()) {
                let mut fields = part.splitn(3, '|');
                let day = fields.next()?.parse::<i64>().ok()?;
                let time = fields.next()?.to_string();
                let label = fields.next()?.to_string();
                items.push(WorshipItem { day, time, label });
            }
            return Some(Self::SetWorshipOther(items));
        }
        if let Some(rest) = value.strip_prefix("SetText(").and_then(|s| s.strip_suffix(')')) {
            let mut parts = rest.splitn(2, ',');
            let key = parts.next()?.to_string();
            let v = parts.next()?.to_string();
            return Some(Self::SetText(key, v));
        }
        None
    }

    pub fn label(&self) -> String {
        match self {
            Self::OpenSettings => "OpenSettings".to_string(),
            Self::CloseSettings => "CloseSettings".to_string(),
            Self::SelectPage(p) => format!("SettingsPage({})", p.token()),
            Self::SetCardWidth(v) => format!("SetCardWidth({v})"),
            Self::SetPosition(p) => format!("SetPosition({})", p.parse_label()),
            Self::SetStyle(s) => format!("SetStyle({})", s.parse_label()),
            Self::SetScale(s) => match s {
                IslandScale::Auto => "SetScale(auto)".to_string(),
                IslandScale::Fixed(p) => format!("SetScale({p})"),
            },
            Self::SetEdgeMargin(v) => format!("SetEdgeMargin({v})"),
            Self::SetOffset(x, y) => format!("SetOffset({x},{y})"),
            Self::ResetOffset => "ResetOffset".to_string(),
            Self::SetAnimationMs(v) => format!("SetAnimationMs({v})"),
            Self::SetBool(k, v) => format!("SetBool({k},{v})"),
            Self::SetNumber(k, v) => format!("SetNumber({k},{v})"),
            Self::SetText(k, v) => format!("SetText({k},{v})"),
            Self::SetFloat(k, v) => format!("SetFloat({k},{v})"),
            Self::SetStringList(k, v) => format!("SetList({},{})", k, v.join(",")),
            Self::SetWorshipOther(items) => format!(
                "SetWorship({})",
                items.iter().map(|i| format!("{}|{}|{}", i.day, i.time, i.label)).collect::<Vec<_>>().join(";")
            ),
        }
    }

    /// Apply to the canonical settings. This is called ONLY by AppState.
    pub fn apply_to(&self, core: &mut CoreSettings) {
        match self {
            Self::OpenSettings | Self::CloseSettings | Self::SelectPage(_) => {}
            Self::SetCardWidth(v) => core.cardWidth = *v,
            Self::SetPosition(p) => core.islandPosition = p.parse_label().to_string(),
            Self::SetStyle(s) => core.islandStyle = s.parse_label().to_string(),
            Self::SetScale(s) => {
                core.islandScale = match s {
                    IslandScale::Auto => "auto".to_string(),
                    IslandScale::Fixed(p) => p.to_string(),
                }
            }
            Self::SetEdgeMargin(v) => core.edgeMargin = *v,
            Self::SetOffset(x, y) => {
                core.islandOffsetX = *x;
                core.islandOffsetY = *y;
            }
            Self::ResetOffset => {
                core.islandOffsetX = 0;
                core.islandOffsetY = 0;
            }
            Self::SetAnimationMs(v) => core.animationMs = *v,
            Self::SetBool(k, v) => {
                let key = k.as_str();
                if BOOL_KEYS.contains(&key) {
                    match key {
                        "runAtStartup" => core.runAtStartup = *v,
                        "slimStrip" => core.slimStrip = *v,
                        "hiddenUntilHover" => core.hiddenUntilHover = *v,
                        "robotIdleOnly" => core.robotIdleOnly = *v,
                        "robotHoldsItems" => core.robotHoldsItems = *v,
                        "robotBatteryExpressions" => core.robotBatteryExpressions = *v,
                        "catGreeting" => core.catGreeting = *v,
                        "catIdleCenter" => core.catIdleCenter = *v,
                        "pillLyrics" => core.pillLyrics = *v,
                        "meetingAuto" => core.meetingAuto = *v,
                        "meetingMicButton" => core.meetingMicButton = *v,
                        "noticeOpenLinks" => core.noticeOpenLinks = *v,
                        "notifyDownloads" => core.notifyDownloads = *v,
                        "notifyInternet" => core.notifyInternet = *v,
                        "notifyResumeMusic" => core.notifyResumeMusic = *v,
                        "weatherEnabled" => core.weatherEnabled = *v,
                        "weatherRainAlert" => core.weatherRainAlert = *v,
                        "calendarCountdown" => core.calendarCountdown = *v,
                        "worshipRemind" => core.worshipRemind = *v,
                        "worshipCountdown" => core.worshipCountdown = *v,
                        "worshipPauseMusic" => core.worshipPauseMusic = *v,
                        "worshipImsakIftar" => core.worshipImsakIftar = *v,
                        "adhanEnabled" => core.adhanEnabled = *v,
                        "adhanFajr" => core.adhanFajr = *v,
                        "captureShowIsland" => core.captureShowIsland = *v,
                        "captureMic" => core.captureMic = *v,
                        "captureClipboard" => core.captureClipboard = *v,
                        _ => {}
                    }
                }
            }
            Self::SetNumber(k, v) => match k.as_str() {
                "pollIntervalMs" => core.pollIntervalMs = *v,
                "hoverIdleResetMs" => core.hoverIdleResetMs = *v,
                "glassLevel" => core.glassLevel = *v,
                "openDelayMs" => core.openDelayMs = *v,
                "openDelayBusyMs" => core.openDelayBusyMs = *v,
                "robotIdleAfterMs" => core.robotIdleAfterMs = *v,
                "adhanVolume" => core.adhanVolume = *v,
                _ => {}
            },
            Self::SetFloat(k, v) => match k.as_str() {
                "lyricsSpeed" => core.lyricsSpeed = *v,
                "lyricsOffsetSec" => core.lyricsOffsetSec = *v,
                _ => {}
            },
            Self::SetStringList(k, v) => match k.as_str() {
                "visibleTabs" => {
                    let allowed = [
                        "web", "notifications", "shelf", "clipboard", "music", "today", "sholat",
                        "timer", "reminders", "water", "capture", "controls", "deck", "calls", "panels",
                    ];
                    core.visibleTabs = dedupe_filter(v, &allowed);
                }
                "barOrder" => {
                    let allowed = ["clock", "cat", "battery", "media", "mic"];
                    let mut order = dedupe_filter(v, &allowed);
                    for token in allowed {
                        if !order.iter().any(|b| b == token) {
                            order.push(token.to_string());
                        }
                    }
                    core.barOrder = order;
                }
                "meetingIgnoreApps" => {
                    core.meetingIgnoreApps = v.iter().filter(|s| !s.is_empty()).take(40).cloned().collect();
                }
                _ => {}
            },
            Self::SetWorshipOther(items) => {
                core.worshipOther = items.clone();
            }
            Self::SetText(k, v) => match k.as_str() {
                "openAction" => core.openAction = v.clone(),
                "islandContent" => core.islandContent = v.clone(),
                "surface" => core.surface = v.clone(),
                "accent" => core.accent = v.clone(),
                "robotEyeColor" => core.robotEyeColor = v.clone(),
                "robotAccessory" => core.robotAccessory = v.clone(),
                "robotEyeMovement" => core.robotEyeMovement = v.clone(),
                "monitor" => core.monitor = v.clone(),
                "miniMode" => core.miniMode = v.clone(),
                "miniTrigger" => core.miniTrigger = v.clone(),
                "mediaMiniBehavior" => core.mediaMiniBehavior = v.clone(),
                "hotkeyOpen" => core.hotkeyOpen = v.clone(),
                "hotkeyPlayPause" => core.hotkeyPlayPause = v.clone(),
                "visualizer" => core.visualizer = v.clone(),
                "musicCardBackground" => core.musicCardBackground = v.clone(),
                "musicCardProgress" => core.musicCardProgress = v.clone(),
                "lyricsText" => core.lyricsText = v.clone(),
                "cameraMode" => core.cameraMode = v.clone(),
                "calendarIcalUrl" => core.calendarIcalUrl = v.clone(),
                "worshipMode" => core.worshipMode = v.clone(),
                "adhanFile" => core.adhanFile = v.clone(),
                "captureShortcut" => core.captureShortcut = v.clone(),
                "captureShotDir" => core.captureShotDir = v.clone(),
                "captureVideoDir" => core.captureVideoDir = v.clone(),
                _ => {}
            },
        }
        *core = core.clone().clamped();
    }
}

const BOOL_KEYS: [&str; 27] = [
    "runAtStartup", "slimStrip", "hiddenUntilHover", "robotIdleOnly", "robotHoldsItems",
    "robotBatteryExpressions", "catGreeting", "catIdleCenter", "pillLyrics", "meetingAuto",
    "meetingMicButton", "noticeOpenLinks", "notifyDownloads", "notifyInternet", "notifyResumeMusic",
    "weatherEnabled", "weatherRainAlert", "calendarCountdown", "worshipRemind", "worshipCountdown",
    "worshipPauseMusic", "worshipImsakIftar", "adhanEnabled", "adhanFajr", "captureShowIsland",
    "captureMic", "captureClipboard",
];

// Small helpers so intents can round-trip through their string tokens without
// depending on `Display` impls living in geometry.rs.
trait ParseLabel {
    fn parse_label(&self) -> &'static str;
}
impl ParseLabel for IslandPosition {
    fn parse_label(&self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::LeftSide => "left-side",
            Self::Center => "center",
            Self::Right => "right",
            Self::RightSide => "right-side",
        }
    }
}
impl ParseLabel for IslandStyle {
    fn parse_label(&self) -> &'static str {
        if *self == Self::Notched { "notched" } else { "dynamic" }
    }
}

// ---------------------------------------------------------------------------
// Immutable view built from settings — exact working-tree strings
// ---------------------------------------------------------------------------

/// One visible Settings row. `display()` is the canonical machine-readable
/// string the Golden Matrix asserts; `action` is the optional intent emitted
/// when the native surface's control is activated.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsRow {
    pub section: &'static str,
    pub label: String,
    pub description: String,
    pub control: &'static str,
    pub value: String,
    pub action: Option<SettingIntent>,
}

impl SettingsRow {
    pub fn display(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.section, self.label, self.description, self.control, self.value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageContent {
    pub title: &'static str,
    pub rows: Vec<SettingsRow>,
    pub stub: Option<String>,
}

impl PageContent {
    /// Canonical exact-string fingerprint in source order: page title, then
    /// each new section header, then its rows (`label|desc|control=value`).
    pub fn fingerprint(&self) -> Vec<String> {
        let mut lines = vec![format!("page|{}", self.title)];
        let mut last = "";
        for row in &self.rows {
            if row.section != last {
                lines.push(format!("section|{}", row.section));
                last = row.section;
            }
            lines.push(row.display());
        }
        if let Some(stub) = &self.stub {
            lines.push(format!("stub|{}", stub));
        }
        lines
    }
}

/// Immutable snapshot handed to the egui Settings surface. No canonical state
/// is stored here: values are computed from `CoreSettings` on demand.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSnapshot {
    pub open: bool,
    pub active_page: SettingsPage,
    pub brand: &'static str,
    pub search_placeholder: &'static str,
    pub footer: &'static str,
    pub header: &'static str,
    pub close_label: &'static str,
    pub pages: Vec<SettingsPageEntry>,
    /// All twelve page views in `SETTINGS_PAGES` order.
    pub contents: Vec<PageContent>,
    /// Compatibility aliases for the #14 General/Appearance assertions.
    pub general: PageContent,
    pub appearance: PageContent,
}

impl SettingsSnapshot {
    pub fn active_page_content(&self) -> &PageContent {
        &self.contents[self.active_page.index()]
    }

    pub fn content(&self, page: SettingsPage) -> &PageContent {
        &self.contents[page.index()]
    }
}

fn onoff(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

fn simple(section: &'static str, label: impl Into<String>, description: impl Into<String>,
          control: &'static str, value: impl Into<String>, action: Option<SettingIntent>) -> SettingsRow {
    SettingsRow {
        section,
        label: label.into(),
        description: description.into(),
        control,
        value: value.into(),
        action,
    }
}

fn note(section: &'static str, description: &str) -> SettingsRow {
    simple(section, "", description, "note", "", None)
}

/// A control whose OS capability is intentionally not implemented in the
/// native build. It never claims success and never fabricates live state.
fn unsupported(section: &'static str, label: &str, description: &str) -> SettingsRow {
    simple(section, label, description, "unsupported", "not available in native build", None)
}

fn choice_rows<F>(section: &'static str,
                  options: &[(&str, &str, &str)],
                  selected: &str,
                  action: F) -> Vec<SettingsRow>
where
    F: Fn(&str) -> SettingIntent,
{
    options.iter().map(|(label, desc, token)| {
        simple(section, *label, *desc, "choice", onoff(selected == *token), Some(action(token)))
    }).collect()
}

fn swatch_rows(section: &'static str, colors: &[&str], selected: &str, key: &str) -> Vec<SettingsRow> {
    colors.iter().map(|hex| {
        simple(section, *hex, "", "swatch", onoff(selected.eq_ignore_ascii_case(hex)),
               Some(SettingIntent::SetText(key.to_string(), hex.to_string())))
    }).collect()
}

/// Exact General page strings from `src/settings/settings.ts:745-755`.
fn general_content(core: &CoreSettings) -> PageContent {
    let rows = vec![
        simple("Startup", "Run at startup", "Daftarkan Aeolia ke login Windows.", "toggle",
               onoff(core.runAtStartup),
               Some(SettingIntent::SetBool("runAtStartup".into(), !core.runAtStartup))),
        simple("Startup", "Poll interval", "Seberapa sering jendela aktif diperiksa.", "slider",
               format!("{} ms", core.pollIntervalMs),
               Some(SettingIntent::SetNumber("pollIntervalMs".into(), core.pollIntervalMs + 50))),
        simple("Behaviour", "Slim strip under maximized windows",
               "Opsional: ciutkan island saat ada jendela maximized. Layar penuh tetap menciutkan island.",
               "toggle", onoff(core.slimStrip),
               Some(SettingIntent::SetBool("slimStrip".into(), !core.slimStrip))),
        simple("Behaviour", "Hidden until hover", "Pill tidak terlihat sampai kursor menyentuhnya.",
               "toggle", onoff(core.hiddenUntilHover),
               Some(SettingIntent::SetBool("hiddenUntilHover".into(), !core.hiddenUntilHover))),
        simple("Behaviour", "When the island opens", "Tab yang dibuka saat kartu muncul.", "segment",
               if core.openAction == "music" { "Music" } else { "Last tab" },
               Some(SettingIntent::SetText(
                   "openAction".into(),
                   if core.openAction == "music" { "last".into() } else { "music".into() },
               ))),
        simple("Behaviour", "Hover grace", "Jeda sebelum kartu menutup saat kursor keluar.", "slider",
               format!("{} ms", core.hoverIdleResetMs),
               Some(SettingIntent::SetNumber("hoverIdleResetMs".into(), core.hoverIdleResetMs + 20))),
    ];
    PageContent { title: "General", rows, stub: None }
}

/// Exact Appearance page strings from `src/settings/settings.ts:756-885`.
fn appearance_content(core: &CoreSettings, monitor_width_dip: i32) -> PageContent {
    const SURFACES: [&str; 16] = [
        "Black", "Pure black", "Graphite", "Glass", "Acrylic", "Rosé", "Lavender", "Peach",
        "Sakura", "Candy glass", "Matcha", "Aurora", "Dusk", "Neon", "Liquid glass", "Translucent",
    ];
    const ACCENTS: [&str; 13] = [
        "#e9eef7", "#ffffff", "#e9c46a", "#6ea8ff", "#b48cff", "#ff6b6b", "#ff9c6b",
        "#6ee7a0", "#46e0dc", "#ff8fc7", "#c3b1ff", "#ffcba4", "#ffd1dc",
    ];
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.push(simple("Preview", "Preview", "", "preview", "live", None));

    rows.extend(choice_rows("Island style", &[
        ("Dynamic", "A floating pill with a shadow.", "dynamic"),
        ("Notched", "Attached to the top edge of the screen.", "notched"),
    ], &core.islandStyle, |token| SettingIntent::SetStyle(IslandStyle::parse(token))));

    rows.extend(swatch_rows("Theme", &SURFACES, &core.surface, "surface"));

    let glass_visible = ["Liquid glass", "Translucent", "Candy glass"].contains(&core.surface.as_str());
    rows.push(simple("Kekentalan kaca", "Kekentalan",
        "Makin tinggi makin solid. Mengikuti material Liquid Glass iOS.",
        if glass_visible { "slider" } else { "slider-hidden" },
        format!("{}%", core.glassLevel),
        Some(SettingIntent::SetNumber("glassLevel".into(), core.glassLevel + 5))));

    rows.extend(choice_rows("Island content", &[
        ("Clock + Battery", "Great for laptops.", "clock-battery"),
        ("Clock + Robot", "Great for desktops.", "clock-robot"),
        ("Robot only", "Robot eyes always show.", "robot-only"),
    ], &core.islandContent, |token| SettingIntent::SetText("islandContent".into(), token.to_string())));

    rows.push(note("Urutan bar",
        "Atur urutan isi bar seenaknya dengan tombol naik / turun. Item yang sedang disembunyikan tetap mengikuti urutannya saat muncul."));
    for (token, label) in [
        ("clock", "Jam"), ("cat", "Kucing"), ("battery", "Baterai"),
        ("media", "Judul lagu"), ("mic", "Tombol mic rapat"),
    ] {
        let rank = core.barOrder.iter().position(|b| b == token).map(|p| p + 1).unwrap_or(0);
        let mut swapped = core.barOrder.clone();
        if let Some(pos) = swapped.iter().position(|b| b == token) {
            if pos + 1 < swapped.len() {
                swapped.swap(pos, pos + 1);
            }
        }
        rows.push(simple("Urutan bar", label, "", "bar-order", rank.to_string(),
            Some(SettingIntent::SetStringList("barOrder".into(), swapped))));
    }

    rows.extend(swatch_rows("Accent color", &ACCENTS, &core.accent, "accent"));

    for (label, width) in [("Small", 320i64), ("Medium", 360), ("Large", 420), ("Extra", 520)] {
        rows.push(simple("Size", label, "", "segment", onoff(core.cardWidth == width),
            Some(SettingIntent::SetCardWidth(width))));
    }

    let auto = core.islandScale == "auto";
    rows.push(simple("Ukuran island", "Otomatis", "Ukuran island mengikuti lebar layar.", "toggle",
        onoff(auto),
        Some(SettingIntent::SetScale(if auto {
            IslandScale::Fixed(core.auto_scale_pct(monitor_width_dip))
        } else {
            IslandScale::Auto
        }))));
    let slider_pct = if auto {
        core.auto_scale_pct(monitor_width_dip)
    } else {
        match IslandScale::parse(&core.islandScale) {
            IslandScale::Fixed(p) => p,
            IslandScale::Auto => 100,
        }
    };
    rows.push(simple("Ukuran island", "Ukuran", "Geser untuk memilih ukuran tetap 75-130%.", "slider",
        format!("{slider_pct}%"),
        Some(SettingIntent::SetScale(IslandScale::Fixed(slider_pct)))));
    let auto_note = if auto {
        format!("Menyesuaikan lebar layar secara otomatis. Di layar ini: {}%.", core.auto_scale_pct(monitor_width_dip))
    } else {
        "Ukuran tetap. Nyalakan Otomatis bila ingin mengikuti lebar layar.".to_string()
    };
    rows.push(note("Ukuran island", &auto_note));
    rows.push(note("Ukuran island", "Perubahan tampil langsung di kartu tanpa perlu memulai ulang."));

    PageContent { title: "Appearance", rows, stub: None }
}

/// Exact Robot page strings from `src/settings/settings.ts:885-900`.
fn robot_content(core: &CoreSettings) -> PageContent {
    const EYES: [&str; 7] = ["#46e0dc", "#6ea8ff", "#b48cff", "#ff8fc7", "#e9c46a", "#ff9c6b", "#ffffff"];
    let mut rows = vec![simple("Preview", "Preview", "", "preview", "live", None)];
    rows.push(simple("Eye colour", "Eye colour",
        "Warna mata kucing. Tanpa pilihan khusus, mata memakai warna identik kucing, bukan aksen island.",
        "swatches", core.robotEyeColor.clone(), None));
    rows.extend(swatch_rows("Eye colour", &EYES, &core.robotEyeColor, "robotEyeColor"));
    rows.push(note("Eye colour",
        "Mata merah dipakai untuk peringatan baterai, hijau saat penuh. Warna di atas untuk tampilan biasanya."));
    rows.extend(choice_rows("Accessories", &[
        ("None", "Eyes only.", "none"),
        ("Glasses", "Looks smart.", "glasses"),
        ("Hat", "Relaxed.", "hat"),
        ("Headphones", "A music buddy.", "headphones"),
    ], &core.robotAccessory, |token| SettingIntent::SetText("robotAccessory".into(), token.to_string())));
    rows.extend(choice_rows("Eye movement", &[
        ("Relaxed", "Glances around now and then.", "relaxed"),
        ("Follow cursor", "Pupils follow the pointer.", "cursor"),
    ], &core.robotEyeMovement, |token| SettingIntent::SetText("robotEyeMovement".into(), token.to_string())));
    rows.push(simple("Behaviour", "Show the robot when idle", "Sembunyikan kucing saat Anda sedang aktif.",
        "toggle", onoff(core.robotIdleOnly),
        Some(SettingIntent::SetBool("robotIdleOnly".into(), !core.robotIdleOnly))));
    rows.push(simple("Behaviour", "Robot holds items", "Kucing memegang item yang anda seret ke island.",
        "toggle", onoff(core.robotHoldsItems),
        Some(SettingIntent::SetBool("robotHoldsItems".into(), !core.robotHoldsItems))));
    rows.push(simple("Behaviour", "Appears after", "Tunda kemunculan kucing setelah komputer tidak dipakai.",
        "slider", format!("{} detik", core.robotIdleAfterMs / 1000),
        Some(SettingIntent::SetNumber("robotIdleAfterMs".into(), core.robotIdleAfterMs + 5000))));
    rows.push(simple("Behaviour", "Battery expressions",
        "Mata merah di bawah 10%, hijau saat penuh atau mengisi daya.",
        "toggle", onoff(core.robotBatteryExpressions),
        Some(SettingIntent::SetBool("robotBatteryExpressions".into(), !core.robotBatteryExpressions))));
    rows.push(note("Behaviour", "Aksesori kamera dan mikrofon memerlukan deteksi perangkat dan belum tersedia."));
    PageContent { title: "Robot", rows, stub: None }
}

/// Exact Island page strings from `src/settings/settings.ts:901-947`.
fn island_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    let (position_label, position_token) = match core.islandPosition.as_str() {
        "left" => ("Left", "left"),
        "right" => ("Right", "right"),
        _ => ("Center", "center"),
    };
    let next_position = match position_token {
        "left" => IslandPosition::Center,
        "center" => IslandPosition::Right,
        _ => IslandPosition::Left,
    };
    rows.push(simple("Placement", "Position",
        "Posisi island di layar. Seret badan island untuk memindahkannya; posisi geser tersimpan otomatis.",
        "segment", position_label, Some(SettingIntent::SetPosition(next_position))));
    rows.push(simple("Placement", "Posisi geser",
        "Hapus offset dari seret terakhir dan kembali ke posisi di atas.",
        "button", "Kembalikan posisi geser", Some(SettingIntent::ResetOffset)));
    rows.push(simple("Placement", "Edge margin", "Jarak dari tepi atas dan samping.", "slider",
        format!("{} px", core.edgeMargin),
        Some(SettingIntent::SetEdgeMargin(core.edgeMargin + 1))));
    rows.push(note("Placement",
        "Saat island mengambang (Jarak dari tepi lebih dari 0), area antara tepi atas layar dan island tetap aktif. Arahkan kursor ke tepi atas untuk membuka kartu."));
    let (monitor_label, monitor_token) = if core.monitor == "cursor" {
        ("Display under cursor", "main")
    } else {
        ("Main display", "cursor")
    };
    rows.push(simple("Placement", "Monitor", "Layar yang dipakai.", "segment", monitor_label,
        Some(SettingIntent::SetText("monitor".into(), monitor_token.to_string()))));

    rows.push(simple("Timing", "Open delay", "Kursor harus diam selama ini sebelum kartu terbuka.", "slider",
        format!("{} ms", core.openDelayMs),
        Some(SettingIntent::SetNumber("openDelayMs".into(), core.openDelayMs + 10))));
    rows.push(simple("Timing", "Open delay when busy", "Jeda lebih lama saat layar penuh atau aplikasi sibuk.", "slider",
        format!("{} ms", core.openDelayBusyMs),
        Some(SettingIntent::SetNumber("openDelayBusyMs".into(), core.openDelayBusyMs + 20))));
    let (animation_label, animation_next) = match core.animationMs {
        400 => ("Relaxed", 250),
        120 => ("Quick", 400),
        _ => ("Normal", 120),
    };
    rows.push(simple("Timing", "Animation speed", "Durasi animasi buka/tutup.", "segment", animation_label,
        Some(SettingIntent::SetAnimationMs(animation_next))));

    rows.push(note("Notch kecil (banyak tab / Word)",
        "Saat jendela penuh atau aplikasi sibuk, island bisa menyusut jadi notch 14 px. Pilih apa yang ditampilkan di dalamnya."));
    rows.extend(choice_rows("Notch kecil (banyak tab / Word)", &[
        ("Off", "Jangan pernah menyusut; tetap pill penuh.", "off"),
        ("Hide", "Notch disembunyikan seluruhnya.", "hide"),
        ("Jam", "Hanya jam di notch.", "clock"),
        ("Jam + tanggal", "Jam dan tanggal ringkas.", "clock-date"),
        ("Kucing", "Hanya kucing di notch.", "cat"),
    ], &core.miniMode, |token| SettingIntent::SetText("miniMode".into(), token.to_string())));

    rows.push(note("Saat musik diputar",
        "Aplikasi layar penuh tetap memprioritaskan notch agar video tidak tertutup."));
    let (media_label, media_token) = match core.mediaMiniBehavior.as_str() {
        "keep" => ("Biarkan", "mini"),
        "hide" => ("Sembunyi", "keep"),
        _ => ("Kecil", "hide"),
    };
    rows.push(simple("Saat musik diputar", "Perilaku media", "Apa yang dilakukan island saat lagu berjalan.",
        "segment", media_label,
        Some(SettingIntent::SetText("mediaMiniBehavior".into(), media_token.to_string()))));

    rows.push(note("Pemicu notch",
        "Kondisi yang membuat island menyusut. \"Aplikasi sibuk\" mencakup browser dengan banyak tab dan Word."));
    rows.extend(choice_rows("Pemicu notch", &[
        ("Layar penuh", "Hanya saat fullscreen.", "fullscreen"),
        ("Aplikasi sibuk", "Browser, Word, atau fullscreen.", "busy"),
        ("Maximized", "Semua jendela maximized.", "maximized"),
    ], &core.miniTrigger, |token| SettingIntent::SetText("miniTrigger".into(), token.to_string())));

    rows.push(simple("Kucing", "Sapaan saat dibuka",
        "Setiap Aeolia dibuka, kucing senyum di tengah sebentar lalu pindah ke kanan.",
        "toggle", onoff(core.catGreeting),
        Some(SettingIntent::SetBool("catGreeting".into(), !core.catGreeting))));
    PageContent { title: "Island", rows, stub: None }
}

const CARD_TABS: [(&str, &str); 14] = [
    ("Web", "web"), ("Notifications", "notifications"), ("Shelf", "shelf"),
    ("Clipboard", "clipboard"), ("Music", "music"), ("Today", "today"),
    ("Sholat", "sholat"), ("Timer", "timer"), ("Reminders", "reminders"),
    ("Water", "water"), ("Capture", "capture"), ("Controls", "controls"),
    ("Deck", "deck"), ("Calls", "calls"),
];

/// Exact Panels page strings from `src/settings/settings.ts:948-955`.
fn panels_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.push(note("Visible tabs",
        "Pilih tab yang tampil di bilah kartu. Mengosongkan semua menyembunyikan seluruh tab panel; tombol grid dan Settings tetap tersedia di kartu."));
    for (label, token) in CARD_TABS {
        let mut next = core.visibleTabs.clone();
        if next.iter().any(|t| t == token) {
            next.retain(|t| t != token);
        } else {
            next.push(token.to_string());
        }
        rows.push(simple("Visible tabs", label, "", "tabchip",
            onoff(core.visibleTabs.iter().any(|t| t == token)),
            Some(SettingIntent::SetStringList("visibleTabs".into(), next))));
    }
    rows.push(note("Urutan tab",
        "Urutan ini dipakai di bilah tab kartu. Tab yang tidak dipilih tetap bisa dibuka lewat tombol grid."));
    for (index, token) in core.visibleTabs.iter().enumerate() {
        let label = CARD_TABS.iter().find(|(_, t)| t == token).map(|(l, _)| *l).unwrap_or(token);
        let mut swapped = core.visibleTabs.clone();
        if index + 1 < swapped.len() {
            swapped.swap(index, index + 1);
        }
        rows.push(simple("Urutan tab", label, "", "tab-order", (index + 1).to_string(),
            Some(SettingIntent::SetStringList("visibleTabs".into(), swapped))));
    }
    rows.push(note("Urutan tab",
        "Urutan juga bisa diubah langsung di kartu: seret ikon tab satu ke tab lain untuk menukar posisinya. Urutan yang diseret akan tersimpan di sini."));
    PageContent { title: "Panels", rows, stub: None }
}

/// Exact Keys page strings from `src/settings/settings.ts:956-960`.
fn keys_content(core: &CoreSettings) -> PageContent {
    let mut rows = vec![
        simple("Global shortcuts", "Open or close the island", "Contoh: Ctrl+Alt+N", "text",
               core.hotkeyOpen.clone(),
               Some(SettingIntent::SetText("hotkeyOpen".into(), "Ctrl+Shift+N".into()))),
        simple("Global shortcuts", "Play / pause", "Contoh: Ctrl+Alt+P", "text",
               core.hotkeyPlayPause.clone(),
               Some(SettingIntent::SetText("hotkeyPlayPause".into(), "Ctrl+Shift+P".into()))),
        note("Global shortcuts", "Tekan Enter setelah mengetik. Hotkey didaftarkan ulang otomatis."),
        unsupported("Global shortcuts", "Pendaftaran hotkey",
            "Kunci disimpan, tetapi pendaftaran hotkey global tidak tersedia di build native."),
    ];
    PageContent { title: "Keys", rows: std::mem::take(&mut rows), stub: None }
}

/// Exact Music page strings from `src/settings/settings.ts:961-978`.
fn music_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.push(simple("Tampilan music card", "Lirik di island",
        "Tampilkan baris lirik yang sedang berjalan di samping judul saat pill memutar musik.",
        "toggle", onoff(core.pillLyrics),
        Some(SettingIntent::SetBool("pillLyrics".into(), !core.pillLyrics))));
    let (viz_label, viz_token) = if core.visualizer == "bars" { ("Bars", "pixels") } else { ("Pixels", "bars") };
    rows.push(simple("Tampilan music card", "Visualizer", "Gaya indikator pemutaran di pill dan music card.",
        "segment", viz_label,
        Some(SettingIntent::SetText("visualizer".into(), viz_token.to_string()))));
    let (bg_label, bg_token) = if core.musicCardBackground == "plain" {
        ("Polos", "album")
    } else {
        ("Gradasi aksen", "plain")
    };
    rows.push(simple("Tampilan music card", "Background", "Warna dasar music card.", "segment", bg_label,
        Some(SettingIntent::SetText("musicCardBackground".into(), bg_token.to_string()))));
    let styles = ["Wave", "Pixels", "Comet", "Song shape", "Simple", "Hearts"];
    let next_style = styles.iter().position(|s| *s == core.musicCardProgress)
        .map(|i| styles[(i + 1) % styles.len()]).unwrap_or("Wave");
    rows.push(simple("Tampilan music card", "Progress bar",
        "Gaya garis kemajuan. Progress mengikuti timeline lirik, bukan posisi lagu.", "dropdown",
        core.musicCardProgress.clone(),
        Some(SettingIntent::SetText("musicCardProgress".into(), next_style.to_string()))));
    rows.push(note("Tampilan music card",
        "Windows tidak membuka posisi lagu ke aplikasi, jadi kemajuan mengikat ke lirik LRC yang Anda tempel. Tanpa lirik, garis menampilkan keadaan kosong."));

    rows.push(simple("Kecepatan lirik", "Kecepatan",
        "Percepat atau pelan-kan berjalannya lirik (0,5× – 2×).", "slider",
        format!("{}×", core.lyricsSpeed),
        Some(SettingIntent::SetFloat("lyricsSpeed".into(), (core.lyricsSpeed + 0.1).min(2.0)))));
    rows.push(simple("Kecepatan lirik", "Geser waktu",
        "Koreksi bila lirik terlalu cepat atau lambat terhadap lagu.", "slider",
        format!("{} dtk", core.lyricsOffsetSec),
        Some(SettingIntent::SetFloat("lyricsOffsetSec".into(), (core.lyricsOffsetSec + 0.5).min(5.0)))));
    rows.push(note("Kecepatan lirik",
        "Kedua pengaturan langsung berlaku pada panel Music tanpa memulai ulang. Tekan Mulai di kartu bersamaan dengan lagu yang diputar."));

    rows.push(simple("Teks lirik", "Teks lirik (LRC)", "", "textarea", core.lyricsText.clone(),
        Some(SettingIntent::SetText("lyricsText".into(),
            "[00:00.00] Baris pertama\n[00:12.50] Baris kedua\n[00:24.00] Baris ketiga".into()))));
    rows.push(note("Teks lirik",
        "Format LRC dengan stempel [menit:detik]. Teks polos juga bisa: tiap baris akan bergulir setiap 4 detik. Windows tidak membuka posisi lagu ke aplikasi, jadi sinkron dimulai dari tombol Mulai."));
    PageContent { title: "Music", rows, stub: None }
}

/// Exact Meetings page strings from `src/settings/settings.ts:979-995`.
fn meetings_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.push(unsupported("Status", "Status",
        "Status rapat dan koneksi tidak dipantau di build native."));
    rows.push(simple("Mode rapat", "Deteksi otomatis",
        "Kenali rapat dari judul jendela Zoom, Teams, Meet, dan sejenisnya.",
        "toggle", onoff(core.meetingAuto),
        Some(SettingIntent::SetBool("meetingAuto".into(), !core.meetingAuto))));
    rows.push(simple("Mode rapat", "Tombol mikrofon",
        "Tampilkan tombol bisu satu klik di island saat rapat.",
        "toggle", onoff(core.meetingMicButton),
        Some(SettingIntent::SetBool("meetingMicButton".into(), !core.meetingMicButton))));
    let (camera_label, camera_token) = match core.cameraMode.as_str() {
        "shortcut" => ("Shortcut", "privacy"),
        "privacy" => ("Privasi Windows", "both"),
        _ => ("Keduanya", "shortcut"),
    };
    rows.push(simple("Mode rapat", "Kontrol kamera",
        "Shortcut aplikasi rapat, izin kamera Windows (HKCU, tanpa admin), atau keduanya. Mode izin membaca status dari Windows setelah perubahan.",
        "segment", camera_label,
        Some(SettingIntent::SetText("cameraMode".into(), camera_token.to_string()))));
    rows.push(simple("Mode rapat", "Abaikan aplikasi", "Pisahkan dengan koma; nama proses atau judul jendela.",
        "text", core.meetingIgnoreApps.join(", "),
        Some(SettingIntent::SetStringList("meetingIgnoreApps".into(), vec!["Discord.exe".into(), "Game launch".into()]))));
    rows.push(note("Mode rapat",
        "Saat rapat: notifikasi ditahan, kode OTP/verifikasi tetap lewat, dan musik yang sedang diputar dijeda. Windows tidak membuka status mikrofon, jadi deteksi memakai judul jendela."));

    rows.push(simple("Notifikasi", "Klik notifikasi membuka aplikasi",
        "Izinkan klik notifikasi dan tombol Balas membuka aplikasi sumber. Dimatikan: keduanya tidak membuka apa pun.",
        "toggle", onoff(core.noticeOpenLinks),
        Some(SettingIntent::SetBool("noticeOpenLinks".into(), !core.noticeOpenLinks))));
    rows.push(simple("Notifikasi", "Unduhan selesai",
        "Beri tahu saat berkas baru muncul di folder Downloads.", "toggle",
        onoff(core.notifyDownloads),
        Some(SettingIntent::SetBool("notifyDownloads".into(), !core.notifyDownloads))));
    rows.push(simple("Notifikasi", "Internet putus / pulih",
        "Pantau koneksi dan beri tahu saat berubah.", "toggle", onoff(core.notifyInternet),
        Some(SettingIntent::SetBool("notifyInternet".into(), !core.notifyInternet))));
    rows.push(simple("Notifikasi", "Tawarkan lanjut musik",
        "Setelah layar dikunci cukup lama, tawarkan memutar lagi.", "toggle",
        onoff(core.notifyResumeMusic),
        Some(SettingIntent::SetBool("notifyResumeMusic".into(), !core.notifyResumeMusic))));
    rows.push(note("Notifikasi",
        "Notifikasi perangkat Bluetooth belum tersedia: Windows tidak membuka peristiwa pasang/lepas perangkat ke aplikasi. Tombol Bluetooth ada di kartu Controls."));
    rows.push(unsupported("Notifikasi", "Pemantauan notifikasi",
        "Unduhan dan perubahan koneksi tidak dipantau di build native; tidak ada izin notifikasi yang diminta."));
    PageContent { title: "Meetings", rows, stub: None }
}

/// Exact Calendar page strings from `src/settings/settings.ts:996-1005`.
fn calendar_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.push(unsupported("Status", "Status",
        "Cuaca dan agenda tidak dimuat di build native."));
    rows.push(simple("Cuaca", "Tampilkan cuaca",
        "Suhu dan kondisi dari Open-Meteo, mengikuti kota di kartu Sholat.",
        "toggle", onoff(core.weatherEnabled),
        Some(SettingIntent::SetBool("weatherEnabled".into(), !core.weatherEnabled))));
    rows.push(simple("Cuaca", "Peringatan hujan", "Beri tahu saat hujan diperkirakan.",
        "toggle", onoff(core.weatherRainAlert),
        Some(SettingIntent::SetBool("weatherRainAlert".into(), !core.weatherRainAlert))));
    rows.push(simple("Agenda", "URL kalender iCal", "Feed .ics pribadi (Google Calendar / Outlook).",
        "text", core.calendarIcalUrl.clone(),
        Some(SettingIntent::SetText("calendarIcalUrl".into(), "https://example.com/basic.ics".into()))));
    rows.push(simple("Agenda", "Hitung mundur agenda", "Tampilkan sisa waktu menuju acara berikutnya.",
        "toggle", onoff(core.calendarCountdown),
        Some(SettingIntent::SetBool("calendarCountdown".into(), !core.calendarCountdown))));
    rows.push(note("Agenda",
        "Hanya acara dengan DTSTART dan SUMMARY yang dibaca. Feed dibaca ulang tiap 10 menit; kegagalan jaringan ditampilkan di kartu, tidak menghentikan island."));
    rows.push(unsupported("Agenda", "Pembacaan feed",
        "Feed iCal dan data cuaca langsung tidak diambil di build native."));
    PageContent { title: "Calendar", rows, stub: None }
}

const DAY_NAMES: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];

/// Exact Worship page strings from `src/settings/settings.ts:1006-1029`.
fn worship_content(core: &CoreSettings) -> PageContent {
    let mut rows: Vec<SettingsRow> = Vec::new();
    rows.extend(choice_rows("Sesuaikan dengan ibadah Anda", &[
        ("Jadwal sholat", "Perkiraan astronomis 5 waktu, 9 kota.", "prayer"),
        ("Ibadah lain", "Pakai jadwal Anda sendiri, agama apa pun.", "other"),
        ("Nonaktif", "Sembunyikan tab ibadah sepenuhnya.", "off"),
    ], &core.worshipMode, |token| SettingIntent::SetText("worshipMode".into(), token.to_string())));
    rows.push(note("Sesuaikan dengan ibadah Anda",
        "Mode \"Ibadah lain\" memakai daftar di bawah. Nama, hari, dan jam bebas ditentukan, misalnya kebaktian Minggu, puja, atau waktu hening."));

    for (index, item) in core.worshipOther.iter().enumerate() {
        let day = DAY_NAMES.get(item.day as usize).copied().unwrap_or("Minggu");
        let mut next = core.worshipOther.clone();
        if let Some(slot) = next.get_mut(index) {
            slot.day = (slot.day + 1) % 7;
        }
        rows.push(simple("Jadwal ibadah sendiri", item.label.clone(),
            format!("{day} · {}", item.time),
            "schedule", "on", Some(SettingIntent::SetWorshipOther(next))));
    }
    let mut added = core.worshipOther.clone();
    if added.len() < 20 {
        added.push(WorshipItem { day: 0, time: "09:00".into(), label: "Ibadah".into() });
    }
    rows.push(simple("Jadwal ibadah sendiri", "+ Tambah jadwal", "", "button", "",
        Some(SettingIntent::SetWorshipOther(added))));

    rows.push(simple("Pengingat", "Notifikasi saat waktu ibadah", "Kirim pengingat tepat pada jadwal.",
        "toggle", onoff(core.worshipRemind),
        Some(SettingIntent::SetBool("worshipRemind".into(), !core.worshipRemind))));
    rows.push(simple("Pengingat", "Hitung mundur", "Tampilkan sisa waktu di kartu ibadah.",
        "toggle", onoff(core.worshipCountdown),
        Some(SettingIntent::SetBool("worshipCountdown".into(), !core.worshipCountdown))));
    rows.push(simple("Pengingat", "Jeda musik", "Hentikan musik yang sedang diputar saat ibadah masuk.",
        "toggle", onoff(core.worshipPauseMusic),
        Some(SettingIntent::SetBool("worshipPauseMusic".into(), !core.worshipPauseMusic))));
    rows.push(simple("Pengingat", "Imsak & Iftar",
        "Khusus jadwal sholat: tambahkan penanda Imsak (10 menit sebelum Subuh) dan Iftar (Maghrib), serta keterangan saat waktunya tiba.",
        "toggle", onoff(core.worshipImsakIftar),
        Some(SettingIntent::SetBool("worshipImsakIftar".into(), !core.worshipImsakIftar))));

    rows.push(simple("Adhan / bunyi pengingat", "Mainkan bunyi",
        "Putar berkas audio saat waktu ibadah tiba.", "toggle", onoff(core.adhanEnabled),
        Some(SettingIntent::SetBool("adhanEnabled".into(), !core.adhanEnabled))));
    rows.push(simple("Adhan / bunyi pengingat", "Berkas audio",
        "MP3/WAV/OGG/M4A/FLAC dari komputer Anda.", "path", core.adhanFile.clone(),
        Some(SettingIntent::SetText("adhanFile".into(), "C:\\Audio\\adhan.mp3".into()))));
    rows.push(simple("Adhan / bunyi pengingat", "Volume", "Kerasnya pemutaran adhan.", "slider",
        format!("{}%", core.adhanVolume),
        Some(SettingIntent::SetNumber("adhanVolume".into(), core.adhanVolume + 5))));
    rows.push(simple("Adhan / bunyi pengingat", "Adhan penuh saat Subuh",
        "Matikan bila Subuh cukup bunyi pendek.", "toggle", onoff(core.adhanFajr),
        Some(SettingIntent::SetBool("adhanFajr".into(), !core.adhanFajr))));
    rows.push(note("Adhan / bunyi pengingat",
        "Tanpa berkas audio, pengingat memakai bunyi pendek bawaan, tidak ada tombol yang diam. Jadwal sholat adalah perkiraan astronomis, bukan jadwal resmi Kemenag."));
    rows.push(unsupported("Adhan / bunyi pengingat", "Pemutaran adhan",
        "Pemilih berkas audio dan pemutaran adhan tidak tersedia di build native."));
    PageContent { title: "Worship", rows, stub: None }
}

/// Exact Capture page strings from `src/settings/settings.ts:1030-1042`.
fn capture_content(core: &CoreSettings) -> PageContent {
    let shortcut_label = if core.captureShortcut == "off" { "Mati" } else { "Aktif" };
    let shortcut_token = if core.captureShortcut == "off" { "default" } else { "off" };
    let mut rows = vec![
        simple("Pintasan", "Ctrl+Shift+S", "Matikan bila pintasan ini dipakai aplikasi lain.",
            "segment", shortcut_label,
            Some(SettingIntent::SetText("captureShortcut".into(), shortcut_token.to_string()))),
        simple("Perilaku", "Tampilkan island di hasil",
            "Biarkan island ikut tertangkap; bila mati, island disembunyikan dulu.",
            "toggle", onoff(core.captureShowIsland),
            Some(SettingIntent::SetBool("captureShowIsland".into(), !core.captureShowIsland))),
        simple("Perilaku", "Rekam mikrofon", "Sertakan suara Anda saat merekam layar.",
            "toggle", onoff(core.captureMic),
            Some(SettingIntent::SetBool("captureMic".into(), !core.captureMic))),
        simple("Perilaku", "Salin ke clipboard", "Gambar hasil tangkapan langsung tersalin.",
            "toggle", onoff(core.captureClipboard),
            Some(SettingIntent::SetBool("captureClipboard".into(), !core.captureClipboard))),
        simple("Penyimpanan", "Folder tangkapan", "Kosongkan untuk Pictures/Aeolia.",
            "path", core.captureShotDir.clone(),
            Some(SettingIntent::SetText("captureShotDir".into(), "C:\\Pictures\\Aeolia".into()))),
        simple("Penyimpanan", "Folder rekaman", "Kosongkan untuk folder yang sama.",
            "path", core.captureVideoDir.clone(),
            Some(SettingIntent::SetText("captureVideoDir".into(), "C:\\Videos\\Aeolia".into()))),
        note("Penyimpanan",
            "Folder yang tidak bisa ditulis otomatis kembali ke Pictures/Aeolia. Clipboard berlaku untuk gambar; berkas rekaman selalu disimpan ke folder."),
        unsupported("Penyimpanan", "Perekaman layar",
            "Perekaman layar, pemilih folder dan penyalinan hasil tidak tersedia di build native."),
    ];
    PageContent { title: "Capture", rows: std::mem::take(&mut rows), stub: None }
}

/// Exact About page strings from `src/settings/settings.ts:1043-1048`.
fn about_content() -> PageContent {
    let rows = vec![
        simple("Aeolia Island", "Version", "Build yang sedang berjalan.", "note", "1.2.5", None),
        note("Aeolia Island",
            "Panel aktif: kalender + tugas, jadwal sholat (perkiraan astronomis, 9 kota), pengingat mata, pengingat minum, capture layar (full/area/window/rekam), timer, dan kontrol sistem."),
        note("Aeolia Island",
            "Kontrol sistem nyata: brightness lewat DDC/CI, volume dan mute lewat tombol media, CPU/RAM lewat Win32, Clear RAM lewat EmptyWorkingSet."),
        note("Aeolia Island",
            "Belum aktif: kartu musik (butuh SMTC) dan Deck (butuh penghubung ponsel). Waktu sholat bukan jadwal resmi Kemenag; hari libur keagamaan belum tercantum di kalender."),
    ];
    PageContent { title: "About", rows, stub: None }
}

fn content_for(page: SettingsPage, core: &CoreSettings, monitor_width_dip: i32) -> PageContent {
    match page {
        SettingsPage::General => general_content(core),
        SettingsPage::Appearance => appearance_content(core, monitor_width_dip),
        SettingsPage::Robot => robot_content(core),
        SettingsPage::Island => island_content(core),
        SettingsPage::Panels => panels_content(core),
        SettingsPage::Keys => keys_content(core),
        SettingsPage::Music => music_content(core),
        SettingsPage::Meetings => meetings_content(core),
        SettingsPage::Calendar => calendar_content(core),
        SettingsPage::Worship => worship_content(core),
        SettingsPage::Capture => capture_content(core),
        SettingsPage::About => about_content(),
    }
}

/// Build the immutable Settings view. `monitor_width_dip` is the deterministic
/// fixture monitor so the Auto-scale note is stable across machines.
pub fn build_snapshot(open: bool, page: SettingsPage, core: &CoreSettings, monitor: MonitorRect) -> SettingsSnapshot {
    let contents: Vec<PageContent> = SETTINGS_PAGES
        .iter()
        .map(|p| content_for(*p, core, monitor.width))
        .collect();
    SettingsSnapshot {
        open,
        active_page: page,
        // src/settings/settings.html:10-27
        brand: "Aeolia",
        search_placeholder: "Cari pengaturan",
        footer: "Aeolia Island 1.2.5",
        header: "Settings",
        close_label: "Tutup",
        pages: page_registry(),
        general: contents[SettingsPage::General.index()].clone(),
        appearance: contents[SettingsPage::Appearance.index()].clone(),
        contents,
    }
}

/// Compare a JSON object of expected key/value pairs against canonical
/// settings. Used by the Golden Matrix for arbitrary persisted keys.
pub fn core_value_mismatches(expected: &Map<String, Value>, core: &CoreSettings) -> Vec<String> {
    let serialized = serde_json::to_value(core).unwrap_or(Value::Null);
    let mut out = Vec::new();
    for (key, value) in expected {
        let got = serialized.get(key).unwrap_or(&Value::Null);
        if got != value {
            out.push(format!("core.{key}: expected {value}, got {got}"));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_working_tree() {
        let c = CoreSettings::default();
        assert_eq!(c.islandPosition, "center");
        assert_eq!(c.islandScale, "auto");
        assert_eq!(c.islandStyle, "dynamic");
        assert_eq!(c.edgeMargin, 4);
        assert_eq!(c.cardWidth, 360);
        assert_eq!(c.animationMs, 250);
        assert_eq!(c.surface, "Black");
        assert_eq!(c.accent, "#e9eef7");
        assert_eq!(c.glassLevel, 55);
        assert_eq!(c.islandContent, "clock-robot");
        assert_eq!(c.runAtStartup, false);
        assert_eq!(c.pollIntervalMs, 500);
        assert_eq!(c.hoverIdleResetMs, 60);
        assert_eq!(c.openAction, "last");
        assert_eq!(c.barOrder, vec!["clock", "cat", "battery", "media", "mic"]);
        // Issue #15 schema coverage.
        assert_eq!(c.pillWidth, 150);
        assert_eq!(c.pillHeight, 36);
        assert_eq!(c.openWidth, 360);
        assert_eq!(c.openHeight, 92);
        assert_eq!(c.miniWidth, 64);
        assert_eq!(c.miniHeight, 14);
        assert_eq!(c.visibleTabs.len(), 8);
        assert_eq!(c.robotEyeColor, "#46e0dc");
        assert_eq!(c.robotIdleAfterMs, 30000);
        assert_eq!(c.miniMode, "clock");
        assert_eq!(c.mediaMiniBehavior, "mini");
        assert_eq!(c.hotkeyOpen, "Ctrl+Alt+N");
        assert_eq!(c.hotkeyPlayPause, "Ctrl+Alt+P");
        assert_eq!(c.visualizer, "pixels");
        assert_eq!(c.musicCardProgress, "Wave");
        assert_eq!(c.lyricsSpeed, 1.0);
        assert_eq!(c.cameraMode, "both");
        assert_eq!(c.meetingAuto, true);
        assert_eq!(c.noticeOpenLinks, true);
        assert_eq!(c.calendarCountdown, true);
        assert_eq!(c.worshipMode, "prayer");
        assert_eq!(c.worshipOther, vec![WorshipItem::default()]);
        assert_eq!(c.adhanVolume, 70);
        assert_eq!(c.captureShortcut, "default");
        assert_eq!(c.captureClipboard, true);
    }

    #[test]
    fn memory_store_save_and_load_round_trip() {
        let store = MemorySettingsStore::default();
        assert_eq!(store.load(), CoreSettings::default());
        let mut core = store.load();
        core.cardWidth = 420;
        core.islandPosition = "left".to_string();
        core.edgeMargin = 12;
        store.save(&core).expect("in-memory save");
        let loaded = store.load();
        assert_eq!(loaded.cardWidth, 420);
        assert_eq!(loaded.islandPosition, "left");
        assert_eq!(loaded.edgeMargin, 12);
        assert_eq!(store.save_count(), 1);
        assert!(store.describe().contains("no HOME write"));
    }

    #[test]
    fn json_round_trip_preserves_all_core_fields() {
        let mut core = CoreSettings::default();
        core.cardWidth = 520;
        core.animationMs = 400;
        core.runAtStartup = true;
        core.islandContent = "robot-only".to_string();
        core.robotEyeColor = "#6ea8ff".to_string();
        core.hotkeyOpen = "Ctrl+Shift+N".to_string();
        core.lyricsSpeed = 1.5;
        core.worshipMode = "other".to_string();
        core.captureShortcut = "off".to_string();
        let json = to_json(&core);
        assert_eq!(from_json(&json), core);
    }

    #[test]
    fn malformed_and_partial_json_fall_back_honestly() {
        let bad = from_json("{ not json");
        assert_eq!(bad, CoreSettings::default());
        let partial: CoreSettings = serde_json::from_str(r#"{"cardWidth":9999,"edgeMargin":-3}"#).unwrap();
        let clamped = partial.clamped();
        assert_eq!(clamped.cardWidth, 520);
        assert_eq!(clamped.edgeMargin, 0);
        assert_eq!(clamped.islandPosition, "center");
        assert_eq!(clamped.barOrder.len(), 5);
        let bad_types = from_json(r#"{"glassLevel":"oops","pillLyrics":"yes","lyricsSpeed":"fast"}"#);
        assert_eq!(bad_types.glassLevel, 55);
        assert!(!bad_types.pillLyrics);
        assert_eq!(bad_types.lyricsSpeed, 1.0);
    }

    #[test]
    fn legacy_json_migrations_do_not_panic() {
        let legacy = from_json(r#"{
            "mini": {"width":150, "height":32},
            "pill": {"width":138, "height":36},
            "islandScale": 85,
            "meetingAuto": false
        }"#);
        assert_eq!(legacy.miniWidth, 64);
        assert_eq!(legacy.pillWidth, 150);
        assert_eq!(legacy.islandScale, "90");
        // islandScale present -> the old meetingAuto migration does not fire.
        assert!(!legacy.meetingAuto);
        let old = from_json(r#"{"meetingAuto":false}"#);
        assert!(old.meetingAuto); // migrated for pre-islandScale files
    }

    #[test]
    fn setting_intents_mutate_core_only_and_clamp() {
        let mut core = CoreSettings::default();
        SettingIntent::SetCardWidth(420).apply_to(&mut core);
        SettingIntent::SetPosition(IslandPosition::Left).apply_to(&mut core);
        SettingIntent::SetEdgeMargin(99).apply_to(&mut core);
        SettingIntent::SetBool("runAtStartup".into(), true).apply_to(&mut core);
        SettingIntent::SetText("nonsense".into(), "x".into()).apply_to(&mut core);
        assert_eq!(core.cardWidth, 420);
        assert_eq!(core.islandPosition, "left");
        assert_eq!(core.edgeMargin, 40);
        assert!(core.runAtStartup);
        let geo = core.to_geometry();
        assert_eq!(geo.card_width, 420);
        assert_eq!(geo.position, IslandPosition::Left);
    }

    #[test]
    fn issue15_intents_cover_all_new_control_kinds() {
        let mut core = CoreSettings::default();
        SettingIntent::SetBool("meetingAuto".into(), false).apply_to(&mut core);
        SettingIntent::SetNumber("openDelayMs".into(), 9999).apply_to(&mut core);
        SettingIntent::SetText("robotEyeColor".into(), "#b48cff".into()).apply_to(&mut core);
        SettingIntent::SetFloat("lyricsSpeed".into(), 9.0).apply_to(&mut core);
        SettingIntent::SetStringList("visibleTabs".into(), vec!["web".into(), "bogus".into()]).apply_to(&mut core);
        SettingIntent::SetWorshipOther(vec![WorshipItem { day: 2, time: "10:30".into(), label: "Ibadah".into() }])
            .apply_to(&mut core);
        assert!(!core.meetingAuto);
        assert_eq!(core.openDelayMs, 600); // clamped
        assert_eq!(core.robotEyeColor, "#b48cff");
        assert_eq!(core.lyricsSpeed, 2.0); // clamped
        assert_eq!(core.visibleTabs, vec!["web"]);
        assert_eq!(core.worshipOther.len(), 1);
        assert_eq!(core.worshipOther[0].day, 2);
    }

    #[test]
    fn intent_parser_covers_settings_route_and_all_edit_kinds() {
        assert_eq!(SettingIntent::parse("OpenSettings"), Some(SettingIntent::OpenSettings));
        assert_eq!(SettingIntent::parse("CloseSettings"), Some(SettingIntent::CloseSettings));
        assert_eq!(
            SettingIntent::parse("SettingsPage(Appearance)"),
            Some(SettingIntent::SelectPage(SettingsPage::Appearance))
        );
        assert_eq!(SettingIntent::parse("SetCardWidth(520)"), Some(SettingIntent::SetCardWidth(520)));
        assert_eq!(SettingIntent::parse("SetPosition(left)"), Some(SettingIntent::SetPosition(IslandPosition::Left)));
        assert_eq!(SettingIntent::parse("SetScale(auto)"), Some(SettingIntent::SetScale(IslandScale::Auto)));
        assert_eq!(SettingIntent::parse("ResetOffset"), Some(SettingIntent::ResetOffset));
        assert_eq!(
            SettingIntent::parse("SetBool(pillLyrics,true)"),
            Some(SettingIntent::SetBool("pillLyrics".into(), true))
        );
        assert_eq!(
            SettingIntent::parse("SetFloat(lyricsSpeed,1.5)"),
            Some(SettingIntent::SetFloat("lyricsSpeed".into(), 1.5))
        );
        assert_eq!(
            SettingIntent::parse("SetList(visibleTabs,web,today)"),
            Some(SettingIntent::SetStringList("visibleTabs".into(), vec!["web".into(), "today".into()]))
        );
        assert!(matches!(SettingIntent::parse("SetWorship(0|08:00|Sunday service)"), Some(SettingIntent::SetWorshipOther(_))));
        assert_eq!(SettingIntent::parse("nonsense"), None);
    }

    #[test]
    fn registry_has_twelve_implemented_pages() {
        let pages = page_registry();
        assert_eq!(pages.len(), 12);
        assert_eq!(pages[0].token, "General");
        assert_eq!(pages[11].token, "About");
        assert_eq!(pages.iter().filter(|p| p.implemented).count(), 12);
    }

    #[test]
    fn general_and_appearance_fingerprints_are_exact() {
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        let snap = build_snapshot(true, SettingsPage::General, &CoreSettings::default(), monitor);
        let g = snap.content(SettingsPage::General).fingerprint();
        assert!(g.contains(&"page|General".to_string()));
        assert!(g.contains(&"section|Startup".to_string()));
        assert!(g.contains(&"Startup|Run at startup|Daftarkan Aeolia ke login Windows.|toggle|off".to_string()));
        assert!(g.contains(&"Startup|Poll interval|Seberapa sering jendela aktif diperiksa.|slider|500 ms".to_string()));
        let a = snap.content(SettingsPage::Appearance).fingerprint();
        assert!(a.contains(&"page|Appearance".to_string()));
        assert!(a.contains(&"Island style|Dynamic|A floating pill with a shadow.|choice|on".to_string()));
        assert!(a.contains(&"Size|Medium||segment|on".to_string()));
        assert!(a.iter().any(|s| s.contains("Di layar ini: 100%.")));
    }

    #[test]
    fn all_twelve_pages_render_deterministic_nonempty_fingerprints() {
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        let snap = build_snapshot(true, SettingsPage::General, &CoreSettings::default(), monitor);
        assert_eq!(snap.contents.len(), 12);
        for page in SETTINGS_PAGES {
            let fingerprint = snap.content(page).fingerprint();
            assert!(fingerprint.len() >= 4, "page {} has too few rows", page.token());
            assert_eq!(fingerprint[0], format!("page|{}", page.token()));
        }
        assert!(snap.content(SettingsPage::Robot).fingerprint().iter()
            .any(|s| s.contains("Eye colour|#46e0dc||swatch|on")));
        assert!(snap.content(SettingsPage::Island).fingerprint().iter()
            .any(|s| s.contains("Monitor|Layar yang dipakai.|segment|Main display")));
        assert!(snap.content(SettingsPage::Keys).fingerprint().iter()
            .any(|s| s.contains("Open or close the island|Contoh: Ctrl+Alt+N|text|Ctrl+Alt+N")));
        assert!(snap.content(SettingsPage::Music).fingerprint().iter()
            .any(|s| s.contains("Progress bar|Gaya garis kemajuan") && s.ends_with("|dropdown|Wave")));
        assert!(snap.content(SettingsPage::Meetings).fingerprint().iter()
            .any(|s| s.contains("Keduanya")));
        assert!(snap.content(SettingsPage::Calendar).fingerprint().iter()
            .any(|s| s.contains("Hitung mundur agenda")));
        assert!(snap.content(SettingsPage::Worship).fingerprint().iter()
            .any(|s| s.contains("Jadwal sholat|Perkiraan astronomis 5 waktu, 9 kota.")));
        assert!(snap.content(SettingsPage::Capture).fingerprint().iter()
            .any(|s| s.contains("Ctrl+Shift+S|Matikan bila pintasan ini dipakai aplikasi lain.|segment|Aktif")));
        assert!(snap.content(SettingsPage::About).fingerprint().iter()
            .any(|s| s.contains("Version|Build yang sedang berjalan.|note|1.2.5")));
    }

    #[test]
    fn unsupported_controls_are_honest() {
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        let snap = build_snapshot(true, SettingsPage::General, &CoreSettings::default(), monitor);
        for page in [SettingsPage::Keys, SettingsPage::Meetings, SettingsPage::Calendar,
                     SettingsPage::Worship, SettingsPage::Capture] {
            let rows: Vec<&SettingsRow> = snap.content(page).rows.iter()
                .filter(|r| r.control == "unsupported").collect();
            assert!(!rows.is_empty(), "page {} has no honest unsupported note", page.token());
            for row in rows {
                assert_eq!(row.value, "not available in native build");
                assert!(row.action.is_none());
            }
        }
    }

    #[test]
    fn file_store_temp_round_trip() {
        let dir = std::env::temp_dir().join(format!("aeolia-settings-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("settings.json");
        let _ = fs::remove_file(&path);
        let store = FileSettingsStore::new(path.clone());
        assert_eq!(store.load(), CoreSettings::default());
        let mut core = store.load();
        core.glassLevel = 90;
        core.worshipMode = "off".into();
        core.captureClipboard = false;
        store.save(&core).expect("temp file save");
        let reloaded = store.load();
        assert_eq!(reloaded.glassLevel, 90);
        assert_eq!(reloaded.worshipMode, "off");
        assert!(!reloaded.captureClipboard);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn state_schema_defaults_and_temp_round_trip() {
        let store = CoreStore::default().clamped();
        assert_eq!(store.lastTab, "web");
        assert_eq!(store.sites.len(), 3);
        assert_eq!(store.sites[0].name, "YT Music");
        assert_eq!(store.waterGoalMl, 2000);
        assert_eq!(store.waterStartHour, 8);
        assert_eq!(store.waterEndHour, 22);
        assert_eq!(store.waterEveryMin, 60);
        assert!(store.waterSound);
        assert!(store.eyeBreakSound);
        assert_eq!(store.prayerCity, "Jakarta");
        assert!(!store.greetingSeen);

        let memory = MemoryStateStore::default();
        assert_eq!(memory.load(), CoreStore::default());
        let mut next = memory.load();
        next.prayerCity = "Bandung".into();
        next.greetingSeen = true;
        next.waterGoalMl = 99999;
        memory.save(&next).expect("memory state save");
        let loaded = memory.load();
        assert_eq!(loaded.prayerCity, "Bandung");
        assert!(loaded.greetingSeen);
        assert_eq!(loaded.waterGoalMl, 5000); // clamped on the way in
        assert_eq!(memory.save_count(), 1);

        let dir = std::env::temp_dir().join(format!("aeolia-state-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("state.json");
        let _ = fs::remove_file(&path);
        let file = FileStateStore::new(path.clone());
        let mut on_disk = file.load();
        on_disk.eyeBreakMin = 30;
        on_disk.sites.clear();
        file.save(&on_disk).expect("temp state save");
        let reloaded = file.load();
        assert_eq!(reloaded.eyeBreakMin, 30);
        assert!(reloaded.sites.is_empty());
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn store_json_invalid_values_fall_back_honestly() {
        let bad = store_from_json("{ not json");
        assert_eq!(bad, CoreStore::default());
        // A single wrong-typed field makes serde fall back to the full working-
        // tree default (honest, never a partial fabricated object).
        let wrong_type = store_from_json(r#"{"greetingSeen":"yes"}"#);
        assert_eq!(wrong_type, CoreStore::default());
        let partial = store_from_json(r#"{"waterGoalMl":-4,"waterStartHour":99,"prayerCity":""}"#);
        assert_eq!(partial.waterGoalMl, 500);
        assert_eq!(partial.waterStartHour, 23);
        assert_eq!(partial.prayerCity, "Jakarta");
    }
}
