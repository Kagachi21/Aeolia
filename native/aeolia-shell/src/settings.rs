//! Settings foundation (issue #14, ADR-0002/0004/0005).
//!
//! Source of truth is the current working tree. The General and Appearance
//! pages reproduce the exact labels, descriptions and default control states
//! from `src/settings/settings.ts:737-885`; persisted defaults and clamp rules
//! come from `src/main/settings.ts:113-204,229-341`. The other ten pages stay
//! in the registry as honest stubs so ticket #15 can fill them in without
//! changing the surface contract.
//!
//! This module owns **no canonical island state**. It builds immutable views
//! (`SettingsSnapshot`) for the egui renderer and returns `SettingIntent`s.
//! `AppState::apply` is the only module allowed to mutate `CoreSettings`.
//!
//! Persistence is a narrow adapter (`SettingsStore`) with two implementations:
//! an in-memory store used by the deterministic self-test (no real HOME write)
//! and a file store for the interactive app. Both round-trip the same JSON.

use crate::geometry::{
    effective_scale_pct, GeometrySettings, IslandPosition, IslandScale, IslandStyle, MonitorRect,
    CARD_LOGICAL_WIDTH, DEFAULT_ANIMATION_MS,
};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Page registry — the extension seam for ticket #15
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

    /// Only General and Appearance are implemented in this ticket. Ticket #15
    /// flips the remaining entries to `true` and fills their content; the
    /// registry, route and persistence contract do not change.
    pub fn implemented(self) -> bool {
        matches!(self, Self::General | Self::Appearance)
    }

    pub fn stub_note(self) -> String {
        format!("{} - not implemented in the native build yet.", self.token())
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
// Core settings — persisted JSON contract, working-tree defaults
// ---------------------------------------------------------------------------

/// The subset of the working-tree settings schema needed by current native
/// geometry plus the General/Appearance control states. Field names mirror the
/// working-tree keys (`src/main/settings.ts:7-102`) so the JSON contract stays
/// recognizable. Unknown/missing fields fall back to these defaults honestly.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(non_snake_case)]
pub struct CoreSettings {
    // Geometry (Island + Appearance pages).
    pub islandPosition: String,
    pub islandStyle: String,
    pub islandScale: String,
    pub edgeMargin: i64,
    pub islandOffsetX: i64,
    pub islandOffsetY: i64,
    pub cardWidth: i64,
    pub animationMs: i64,

    // General page.
    pub runAtStartup: bool,
    pub pollIntervalMs: i64,
    pub slimStrip: bool,
    pub hiddenUntilHover: bool,
    pub openAction: String,
    pub hoverIdleResetMs: i64,

    // Appearance page.
    pub surface: String,
    pub accent: String,
    pub glassLevel: i64,
    pub islandContent: String,
    pub barOrder: Vec<String>,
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
    /// `src/main/settings.ts:252,269,273-300,285` and the geometry clamps.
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

        self.pollIntervalMs = self.pollIntervalMs.clamp(200, 1500);
        self.hoverIdleResetMs = self.hoverIdleResetMs.clamp(0, 600);
        self.glassLevel = self.glassLevel.clamp(20, 90);
        if !["last", "music"].contains(&self.openAction.as_str()) {
            self.openAction = "last".to_string();
        }
        if !["clock-battery", "clock-robot", "robot-only"].contains(&self.islandContent.as_str()) {
            self.islandContent = "clock-robot".to_string();
        }
        if self.accent.is_empty() {
            self.accent = "#e9eef7".to_string();
        }
        let allowed = ["clock", "cat", "battery", "media", "mic"];
        self.barOrder.retain(|b| allowed.contains(&b.as_str()));
        for token in allowed {
            if !self.barOrder.iter().any(|b| b == token) {
                self.barOrder.push(token.to_string());
            }
        }
        self
    }

    /// What the Appearance slider shows when Auto is selected: the resolved
    /// percentage for the current monitor (`src/settings/settings.ts:853-858`).
    pub fn auto_scale_pct(&self, monitor_width_dip: i32) -> i64 {
        effective_scale_pct(&self.to_geometry(), monitor_width_dip)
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
pub fn from_json(json: &str) -> CoreSettings {
    serde_json::from_str::<CoreSettings>(json)
        .unwrap_or_default()
        .clamped()
}

// ---------------------------------------------------------------------------
// Persistence adapter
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

// ---------------------------------------------------------------------------
// Setting intents — emitted by the UI, applied only by AppState
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// Generic edit for the remaining visible controls. The key is validated
    /// against a whitelist in `apply_to`; unknown keys are honest no-ops.
    SetBool(String, bool),
    SetNumber(String, i64),
    SetText(String, String),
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
            Self::SetBool(k, v) => match k.as_str() {
                "runAtStartup" => core.runAtStartup = *v,
                "slimStrip" => core.slimStrip = *v,
                "hiddenUntilHover" => core.hiddenUntilHover = *v,
                _ => {}
            },
            Self::SetNumber(k, v) => match k.as_str() {
                "pollIntervalMs" => core.pollIntervalMs = *v,
                "hoverIdleResetMs" => core.hoverIdleResetMs = *v,
                "glassLevel" => core.glassLevel = *v,
                _ => {}
            },
            Self::SetText(k, v) => match k.as_str() {
                "openAction" => core.openAction = v.clone(),
                "islandContent" => core.islandContent = v.clone(),
                "surface" => core.surface = v.clone(),
                "accent" => core.accent = v.clone(),
                _ => {}
            },
        }
        *core = core.clone().clamped();
    }
}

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRow {
    pub section: &'static str,
    pub label: String,
    pub description: String,
    pub control: &'static str,
    pub value: String,
    #[allow(dead_code)]
    pub action: Option<SettingIntent>,
}

impl SettingsRow {
    pub fn display(&self) -> String {
        format!("{}|{}|{}|{}|{}", self.section, self.label, self.description, self.control, self.value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsSnapshot {
    pub open: bool,
    pub active_page: SettingsPage,
    pub brand: &'static str,
    pub search_placeholder: &'static str,
    pub footer: &'static str,
    pub header: &'static str,
    pub close_label: &'static str,
    pub pages: Vec<SettingsPageEntry>,
    pub general: PageContent,
    pub appearance: PageContent,
}

impl SettingsSnapshot {
    pub fn active_page_content(&self) -> &PageContent {
        match self.active_page {
            SettingsPage::General => &self.general,
            SettingsPage::Appearance => &self.appearance,
            _ => &self.general,
        }
    }
}

fn onoff(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

/// Exact General page strings from `src/settings/settings.ts:745-755`.
fn general_content(core: &CoreSettings) -> PageContent {
    let rows = vec![
        SettingsRow {
            section: "Startup",
            label: "Run at startup".into(),
            description: "Daftarkan Aeolia ke login Windows.".into(),
            control: "toggle",
            value: onoff(core.runAtStartup),
            action: Some(SettingIntent::SetBool("runAtStartup".into(), !core.runAtStartup)),
        },
        SettingsRow {
            section: "Startup",
            label: "Poll interval".into(),
            description: "Seberapa sering jendela aktif diperiksa.".into(),
            control: "slider",
            value: format!("{} ms", core.pollIntervalMs),
            action: Some(SettingIntent::SetNumber("pollIntervalMs".into(), core.pollIntervalMs + 50)),
        },
        SettingsRow {
            section: "Behaviour",
            label: "Slim strip under maximized windows".into(),
            description: "Opsional: ciutkan island saat ada jendela maximized. Layar penuh tetap menciutkan island.".into(),
            control: "toggle",
            value: onoff(core.slimStrip),
            action: Some(SettingIntent::SetBool("slimStrip".into(), !core.slimStrip)),
        },
        SettingsRow {
            section: "Behaviour",
            label: "Hidden until hover".into(),
            description: "Pill tidak terlihat sampai kursor menyentuhnya.".into(),
            control: "toggle",
            value: onoff(core.hiddenUntilHover),
            action: Some(SettingIntent::SetBool("hiddenUntilHover".into(), !core.hiddenUntilHover)),
        },
        SettingsRow {
            section: "Behaviour",
            label: "When the island opens".into(),
            description: "Tab yang dibuka saat kartu muncul.".into(),
            control: "segment",
            value: if core.openAction == "music" { "Music".into() } else { "Last tab".into() },
            action: Some(SettingIntent::SetText(
                "openAction".into(),
                if core.openAction == "music" { "last".into() } else { "music".into() },
            )),
        },
        SettingsRow {
            section: "Behaviour",
            label: "Hover grace".into(),
            description: "Jeda sebelum kartu menutup saat kursor keluar.".into(),
            control: "slider",
            value: format!("{} ms", core.hoverIdleResetMs),
            action: Some(SettingIntent::SetNumber("hoverIdleResetMs".into(), core.hoverIdleResetMs + 20)),
        },
    ];
    PageContent { title: "General", rows, stub: None }
}

/// Exact Appearance page strings from `src/settings/settings.ts:756-885`.
fn appearance_content(core: &CoreSettings, monitor_width_dip: i32) -> PageContent {
    const SURFACES: [&str; 16] = [
        "Black", "Pure black", "Graphite", "Glass", "Acrylic", "Rosé", "Lavender", "Peach",
        "Sakura", "Candy glass", "Matcha", "Aurora", "Dusk", "Neon", "Liquid glass", "Translucent",
    ];
    const GLASS_SURFACES: [&str; 3] = ["Liquid glass", "Translucent", "Candy glass"];
    const ACCENTS: [&str; 13] = [
        "#e9eef7", "#ffffff", "#e9c46a", "#6ea8ff", "#b48cff", "#ff6b6b", "#ff9c6b",
        "#6ee7a0", "#46e0dc", "#ff8fc7", "#c3b1ff", "#ffcba4", "#ffd1dc",
    ];
    let mut rows: Vec<SettingsRow> = Vec::new();

    rows.push(SettingsRow {
        section: "Preview",
        label: "Preview".into(),
        description: String::new(),
        control: "preview",
        value: "live".into(),
        action: None,
    });

    for (label, desc, token) in [
        ("Dynamic", "A floating pill with a shadow.", "dynamic"),
        ("Notched", "Attached to the top edge of the screen.", "notched"),
    ] {
        rows.push(SettingsRow {
            section: "Island style",
            label: label.into(),
            description: desc.into(),
            control: "choice",
            value: onoff(core.islandStyle == token),
            action: Some(SettingIntent::SetStyle(IslandStyle::parse(token))),
        });
    }

    for surface in SURFACES {
        rows.push(SettingsRow {
            section: "Theme",
            label: surface.into(),
            description: String::new(),
            control: "swatch",
            value: onoff(core.surface == surface),
            action: Some(SettingIntent::SetText("surface".into(), surface.into())),
        });
    }

    let glass_visible = GLASS_SURFACES.contains(&core.surface.as_str());
    rows.push(SettingsRow {
        section: "Kekentalan kaca",
        label: "Kekentalan".into(),
        description: "Makin tinggi makin solid. Mengikuti material Liquid Glass iOS.".into(),
        control: if glass_visible { "slider" } else { "slider-hidden" },
        value: format!("{}%", core.glassLevel),
        action: Some(SettingIntent::SetNumber("glassLevel".into(), core.glassLevel + 5)),
    });

    for (label, desc, token) in [
        ("Clock + Battery", "Great for laptops.", "clock-battery"),
        ("Clock + Robot", "Great for desktops.", "clock-robot"),
        ("Robot only", "Robot eyes always show.", "robot-only"),
    ] {
        rows.push(SettingsRow {
            section: "Island content",
            label: label.into(),
            description: desc.into(),
            control: "choice",
            value: onoff(core.islandContent == token),
            action: Some(SettingIntent::SetText("islandContent".into(), token.into())),
        });
    }

    rows.push(SettingsRow {
        section: "Urutan bar",
        label: String::new(),
        description: "Atur urutan isi bar seenaknya dengan tombol naik / turun. Item yang sedang disembunyikan tetap mengikuti urutannya saat muncul.".into(),
        control: "note",
        value: String::new(),
        action: None,
    });
    for (token, label) in [
        ("clock", "Jam"), ("cat", "Kucing"), ("battery", "Baterai"),
        ("media", "Judul lagu"), ("mic", "Tombol mic rapat"),
    ] {
        let rank = core.barOrder.iter().position(|b| b == token).map(|p| p + 1).unwrap_or(0);
        rows.push(SettingsRow {
            section: "Urutan bar",
            label: label.into(),
            description: String::new(),
            control: "bar-order",
            value: rank.to_string(),
            action: None,
        });
    }

    for accent in ACCENTS {
        rows.push(SettingsRow {
            section: "Accent color",
            label: accent.into(),
            description: String::new(),
            control: "swatch",
            value: onoff(core.accent.eq_ignore_ascii_case(accent)),
            action: Some(SettingIntent::SetText("accent".into(), accent.into())),
        });
    }

    for (label, width) in [("Small", 320i64), ("Medium", 360), ("Large", 420), ("Extra", 520)] {
        rows.push(SettingsRow {
            section: "Size",
            label: label.into(),
            description: String::new(),
            control: "segment",
            value: onoff(core.cardWidth == width),
            action: Some(SettingIntent::SetCardWidth(width)),
        });
    }

    let auto = core.islandScale == "auto";
    rows.push(SettingsRow {
        section: "Ukuran island",
        label: "Otomatis".into(),
        description: "Ukuran island mengikuti lebar layar.".into(),
        control: "toggle",
        value: onoff(auto),
        action: Some(SettingIntent::SetScale(if auto {
            IslandScale::Fixed(core.auto_scale_pct(monitor_width_dip))
        } else {
            IslandScale::Auto
        })),
    });
    let slider_pct = if auto {
        core.auto_scale_pct(monitor_width_dip)
    } else {
        match IslandScale::parse(&core.islandScale) {
            IslandScale::Fixed(p) => p,
            IslandScale::Auto => 100,
        }
    };
    rows.push(SettingsRow {
        section: "Ukuran island",
        label: "Ukuran".into(),
        description: "Geser untuk memilih ukuran tetap 75-130%.".into(),
        control: "slider",
        value: format!("{slider_pct}%"),
        action: Some(SettingIntent::SetScale(IslandScale::Fixed(slider_pct))),
    });
    rows.push(SettingsRow {
        section: "Ukuran island",
        label: String::new(),
        description: if auto {
            format!("Menyesuaikan lebar layar secara otomatis. Di layar ini: {}%.", core.auto_scale_pct(monitor_width_dip))
        } else {
            "Ukuran tetap. Nyalakan Otomatis bila ingin mengikuti lebar layar.".into()
        },
        control: "note",
        value: String::new(),
        action: None,
    });
    rows.push(SettingsRow {
        section: "Ukuran island",
        label: String::new(),
        description: "Perubahan tampil langsung di kartu tanpa perlu memulai ulang.".into(),
        control: "note",
        value: String::new(),
        action: None,
    });

    PageContent { title: "Appearance", rows, stub: None }
}

/// Build the immutable Settings view. `monitor_width_dip` is the deterministic
/// fixture monitor so the Auto-scale note is stable across machines.
pub fn build_snapshot(open: bool, page: SettingsPage, core: &CoreSettings, monitor: MonitorRect) -> SettingsSnapshot {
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
        general: general_content(core),
        appearance: appearance_content(core, monitor.width),
    }
}

/// Honest stub copy for a page that is registered but not implemented yet.
pub fn page_stub(page: SettingsPage) -> String {
    page.stub_note()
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
    }

    #[test]
    fn memory_store_save_and_load_round_trip() {
        let store = MemorySettingsStore::default();
        // First load is the honest default without touching any file.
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
        let json = to_json(&core);
        assert_eq!(from_json(&json), core);
    }

    #[test]
    fn malformed_and_partial_json_fall_back_honestly() {
        let bad = from_json("{ not json");
        assert_eq!(bad, CoreSettings::default());
        let partial: CoreSettings = serde_json::from_str(r#"{"cardWidth":9999,"edgeMargin":-3}"#).unwrap();
        let clamped = partial.clamped();
        assert_eq!(clamped.cardWidth, 520); // working-tree clamp
        assert_eq!(clamped.edgeMargin, 0);
        assert_eq!(clamped.islandPosition, "center"); // missing field default
        assert_eq!(clamped.barOrder.len(), 5);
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
        assert_eq!(core.edgeMargin, 40); // clamped
        assert!(core.runAtStartup);
        let geo = core.to_geometry();
        assert_eq!(geo.card_width, 420);
        assert_eq!(geo.position, IslandPosition::Left);
    }

    #[test]
    fn intent_parser_covers_settings_route_and_geometry_edits() {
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
        assert_eq!(SettingIntent::parse("nonsense"), None);
    }

    #[test]
    fn registry_has_twelve_pages_with_only_two_implemented() {
        let pages = page_registry();
        assert_eq!(pages.len(), 12);
        assert_eq!(pages[0].token, "General");
        assert_eq!(pages[11].token, "About");
        assert_eq!(pages.iter().filter(|p| p.implemented).count(), 2);
        assert_eq!(page_stub(SettingsPage::Robot), "Robot - not implemented in the native build yet.");
    }

    #[test]
    fn general_and_appearance_fingerprints_are_exact() {
        let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
        let snap = build_snapshot(true, SettingsPage::General, &CoreSettings::default(), monitor);
        assert_eq!(snap.brand, "Aeolia");
        assert_eq!(snap.search_placeholder, "Cari pengaturan");
        assert_eq!(snap.footer, "Aeolia Island 1.2.5");
        let g = snap.general.fingerprint();
        assert!(g.contains(&"page|General".to_string()));
        assert!(g.contains(&"section|Startup".to_string()));
        assert!(g.contains(&"Startup|Run at startup|Daftarkan Aeolia ke login Windows.|toggle|off".to_string()));
        assert!(g.contains(&"Startup|Poll interval|Seberapa sering jendela aktif diperiksa.|slider|500 ms".to_string()));
        let a = snap.appearance.fingerprint();
        assert!(a.contains(&"page|Appearance".to_string()));
        assert!(a.contains(&"Island style|Dynamic|A floating pill with a shadow.|choice|on".to_string()));
        assert!(a.contains(&"Size|Medium||segment|on".to_string()));
        assert!(a.iter().any(|s| s.contains("Di layar ini: 100%.")));
    }
}
