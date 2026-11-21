//! Utility panels A: Web, Shelf, Clipboard, Timer, Reminders and Water
//! (issue #19, ADR-0002/0004/0005).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * Web: `src/renderer/index.html:189-196`, `src/renderer/renderer.ts:1055-1079`,
//!     `src/main/main.ts:762-764`, default sites `src/main/store.ts:36-40`
//!   * Shelf: `src/renderer/index.html:210-213`, `src/renderer/renderer.ts:1158-1180`
//!   * Clipboard: `src/renderer/index.html:215-219`, `src/renderer/renderer.ts:1182-1258`,
//!     `src/main/systemControl.ts:53-60`
//!   * Timer: `src/renderer/index.html:330-339`, `src/renderer/renderer.ts:1321-1325,1402-1416`
//!   * Reminders: `src/renderer/index.html:340-357`, `src/renderer/panels.ts:227-307,874-894`
//!   * Water: `src/renderer/index.html:358-377`, `src/renderer/panels.ts:309-374,841-894`,
//!     defaults `src/main/store.ts:46-63`
//!
//! This module is a pure, fixture-backed content/behavior model. Nothing here
//! opens a URL, writes the clipboard, synthesizes a keystroke, reads a desktop
//! file, sends a notification or plays audio. Those capabilities are reported
//! as intents and honest outcomes only. `AppState` owns the mutable state;
//! egui receives immutable snapshots and emits `UtilityIntent` values.

use serde::Deserialize;

// ---------------------------------------------------------------------------
// Exact working-tree strings
// ---------------------------------------------------------------------------

/// Default sites from `src/main/store.ts:36-40`.
pub const DEFAULT_SITES: [(&str, &str); 3] = [
    ("YT Music", "https://music.youtube.com"),
    ("YouTube", "https://www.youtube.com"),
    ("Spotify", "https://open.spotify.com"),
];
pub const WEB_ADD_SITE: &str = "+ Add a site";
pub const WEB_NAME_LABEL: &str = "Nama";
pub const WEB_NAME_PLACEHOLDER: &str = "YT Music";
pub const WEB_URL_LABEL: &str = "URL";
pub const WEB_URL_PLACEHOLDER: &str = "https://contoh.com";
pub const WEB_SAVE_LABEL: &str = "Simpan";
/// The native build records an open-external intent only; there is no embedded
/// browser and no network request (honest capability note, ADR-0006).
pub const WEB_NATIVE_NOTE: &str =
    "native: ShellExecute-style open intent only; no embedded browser, no network request";

pub const SHELF_DROP: &str = "Drop files here";
pub const SHELF_EMPTY: &str = "Shelf kosong. Seret file ke area di atas.";
pub const SHELF_NATIVE_NOTE: &str =
    "native: fixture-backed shelf only; no desktop file is read or written";

pub const CLIP_CLEAR: &str = "Clear";
pub const CLIP_HINT: &str =
    "Teks yang Anda salin masuk ke sini. Salin untuk memakai lagi, Tempel untuk mengetik ke aplikasi lain.";
pub const CLIP_EMPTY: &str =
    "Belum ada riwayat. Hanya teks yang direkam. Salin teks apa pun untuk memulai.";
pub const CLIP_COPY: &str = "Salin";
pub const CLIP_PASTE: &str = "Tempel";
pub const CLIP_OK_COPY: &str = "Tersalin";
pub const CLIP_OK_PASTE: &str = "Ditempel";
pub const CLIP_FAIL: &str = "Gagal";
pub const CLIP_NATIVE_NOTE: &str =
    "native: text-only fixture history; no real clipboard write and no auto-paste keystroke";

pub const TIMER_CHIPS: [&str; 3] = ["1 min", "5 min", "10 min"];
pub const TIMER_STOP: &str = "Stop";
pub const TIMER_IDLE: &str = "Nothing running yet";

pub const EYE_TITLE: &str = "Eye break reminder";
pub const EYE_SUB: &str = "Istirahatkan mata secara berkala";
pub const EYE_CHIPS: [&str; 4] = ["20 min", "30 min", "45 min", "60 min"];
pub const EYE_ALARM: &str = "Alarm menyala";
pub const EYE_TRY: &str = "Try now";
pub const EYE_OFF_TEXT: &str = "Pengingat mata nonaktif. Pilih interval untuk mengaktifkan.";
pub const EYE_NOTIFY_TITLE: &str = "Istirahatkan mata";
pub const EYE_NOTIFY_BODY: &str = "Lihat titik jauh selama 20 detik.";
pub const EYE_BEEP_HZ: u32 = 740;
pub const REMINDER_NATIVE_NOTE: &str =
    "native: notification and beep are intents/outcomes only; no OS notification and no WebAudio playback";

pub const WATER_TITLE: &str = "Water reminder";
pub const WATER_SUB: &str = "Minum teratur sepanjang hari";
pub const WATER_ADD: &str = "+140 ml";
pub const WATER_STEP: i64 = 140;
pub const WATER_TEST: &str = "Test";
pub const WATER_SOUND: &str = "Bunyi";
pub const WATER_ACTIVATE: &str = "Aktifkan";
pub const WATER_DEACTIVATE: &str = "Matikan";
pub const WATER_STEPPERS: [&str; 4] = ["Goal", "Start", "Until", "Every"];
pub const WATER_NOTIFY_TITLE: &str = "Waktunya minum";
pub const WATER_NOTIFY_BODY: &str = "Minum segelas air, ya.";
pub const WATER_BEEP_HZ: u32 = 740;
pub const BADGE_ON: &str = "Aktif";
pub const BADGE_OFF: &str = "Mati";
pub const TOGGLE_ON: &str = "On";
pub const TOGGLE_OFF: &str = "Off";

// ---------------------------------------------------------------------------
// Fixture inputs (all pure; injected by AppState, never read from the OS)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SiteFixture {
    pub name: String,
    pub url: String,
}

impl Default for SiteFixture {
    fn default() -> Self {
        Self { name: WEB_NAME_PLACEHOLDER.to_string(), url: String::new() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShelfItemFixture {
    pub id: String,
    pub name: String,
    /// Bytes, matching working-tree `item.size`.
    pub size: u64,
    /// Minutes before the fixture "now"; replaced by `relTime()` copy.
    pub at_age_min: i64,
}

impl Default for ShelfItemFixture {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), size: 0, at_age_min: 0 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ClipItemFixture {
    pub id: String,
    pub text: String,
    pub at_age_min: i64,
}

impl Default for ClipItemFixture {
    fn default() -> Self {
        Self { id: String::new(), text: String::new(), at_age_min: 0 }
    }
}

fn default_sites() -> Vec<SiteFixture> {
    DEFAULT_SITES
        .iter()
        .map(|(name, url)| SiteFixture { name: name.to_string(), url: url.to_string() })
        .collect()
}

const MAX_SHELF: usize = 24;
const MAX_CLIPS: usize = 24;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct UtilityFixture {
    #[serde(default = "default_sites")]
    pub sites: Vec<SiteFixture>,
    #[serde(default)]
    pub shelf: Vec<ShelfItemFixture>,
    #[serde(default)]
    pub clips: Vec<ClipItemFixture>,
    /// Deterministic Timer countdown in seconds; 0 means nothing running.
    #[serde(default)]
    pub timer_remaining_sec: u64,
    #[serde(default)]
    pub eye_min: u32,
    #[serde(default = "default_true")]
    pub eye_sound: bool,
    #[serde(default)]
    pub eye_remaining_sec: u64,
    #[serde(default)]
    pub water_ml: i64,
    #[serde(default = "default_goal")]
    pub water_goal_ml: i64,
    #[serde(default = "default_start")]
    pub water_start_hour: i64,
    #[serde(default = "default_end")]
    pub water_end_hour: i64,
    #[serde(default = "default_every")]
    pub water_every_min: i64,
    #[serde(default)]
    pub water_enabled: bool,
    #[serde(default = "default_true")]
    pub water_sound: bool,
    #[serde(default)]
    pub water_day: String,
}

fn default_goal() -> i64 { 2000 }
fn default_start() -> i64 { 8 }
fn default_end() -> i64 { 22 }
fn default_every() -> i64 { 60 }
fn default_true() -> bool { true }

impl Default for UtilityFixture {
    fn default() -> Self {
        Self {
            sites: default_sites(),
            shelf: Vec::new(),
            clips: Vec::new(),
            timer_remaining_sec: 0,
            eye_min: 0,
            eye_sound: true,
            eye_remaining_sec: 0,
            water_ml: 0,
            water_goal_ml: default_goal(),
            water_start_hour: default_start(),
            water_end_hour: default_end(),
            water_every_min: default_every(),
            water_enabled: false,
            water_sound: true,
            water_day: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic interaction vocabulary
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UtilityIntent {
    /// Record an open-external intent for an http/https URL. No browser, no
    /// network request: only the decision and the ShellExecute-style intent.
    WebOpen(String),
    /// Add a fixture site from `name|url`. Invalid schemes are rejected.
    WebAddSite(String, String),
    ShelfAdd(String, u64, i64),
    ShelfRemove(String),
    ShelfClear,
    /// Fixture text capture. No OS clipboard is polled or written.
    ClipAdd(String),
    ClipClear,
    ClipCopy(String),
    ClipPaste(String),
    TimerStart(u64),
    TimerTick(u64),
    TimerPause,
    TimerResume,
    TimerReset,
    EyeSetMin(u32),
    EyeTick(u64),
    EyeToggle,
    EyeTry,
    WaterAdd,
    WaterSetEnabled(bool),
    WaterSetSound(bool),
    WaterStep(String),
    WaterTest,
    /// Re-evaluate the fixture day; resets `waterMl` when the day changed.
    WaterTickDay(String),
}

impl UtilityIntent {
    pub fn parse(value: &str) -> Option<Self> {
        let arg = |prefix: &str| -> Option<&str> {
            value.strip_prefix(prefix).and_then(|r| r.strip_suffix(')'))
        };
        match value {
            "ShelfClear" => return Some(Self::ShelfClear),
            "ClipClear" => return Some(Self::ClipClear),
            "TimerPause" => return Some(Self::TimerPause),
            "TimerResume" => return Some(Self::TimerResume),
            "TimerReset" | "TimerStop" => return Some(Self::TimerReset),
            "EyeToggle" => return Some(Self::EyeToggle),
            "EyeTry" => return Some(Self::EyeTry),
            "WaterAdd" => return Some(Self::WaterAdd),
            "WaterTest" => return Some(Self::WaterTest),
            _ => {}
        }
        if let Some(rest) = arg("WebOpen(") {
            return Some(Self::WebOpen(rest.to_string()));
        }
        if let Some(rest) = arg("WebAddSite(") {
            let mut it = rest.splitn(2, '|');
            return Some(Self::WebAddSite(
                it.next().unwrap_or_default().to_string(),
                it.next().unwrap_or_default().to_string(),
            ));
        }
        if let Some(rest) = arg("ShelfAdd(") {
            let parts: Vec<&str> = rest.split('|').collect();
            return Some(Self::ShelfAdd(
                parts.first().copied().unwrap_or_default().to_string(),
                parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0),
                parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0),
            ));
        }
        if let Some(rest) = arg("ShelfRemove(") {
            return Some(Self::ShelfRemove(rest.to_string()));
        }
        for prefix in ["ClipAdd(", "ClipCopy(", "ClipPaste("] {
            if let Some(rest) = arg(prefix) {
                let text = rest.to_string();
                return Some(match prefix {
                    "ClipAdd(" => Self::ClipAdd(text),
                    "ClipCopy(" => Self::ClipCopy(text),
                    _ => Self::ClipPaste(text),
                });
            }
        }
        for prefix in ["TimerStart(", "TimerTick("] {
            if let Some(rest) = arg(prefix) {
                let n = rest.parse::<u64>().ok()?;
                return Some(if prefix == "TimerStart(" { Self::TimerStart(n) } else { Self::TimerTick(n) });
            }
        }
        for prefix in ["EyeSetMin(", "EyeTick("] {
            if let Some(rest) = arg(prefix) {
                let n = rest.parse::<u64>().ok()? as u32;
                return Some(if prefix == "EyeSetMin(" { Self::EyeSetMin(n) } else { Self::EyeTick(n as u64) });
            }
        }
        match value {
            "WaterSetEnabled(true)" => return Some(Self::WaterSetEnabled(true)),
            "WaterSetEnabled(false)" => return Some(Self::WaterSetEnabled(false)),
            "WaterSetSound(true)" => return Some(Self::WaterSetSound(true)),
            "WaterSetSound(false)" => return Some(Self::WaterSetSound(false)),
            _ => {}
        }
        if let Some(rest) = arg("WaterStep(") {
            return Some(Self::WaterStep(rest.to_string()));
        }
        if let Some(rest) = arg("WaterTickDay(") {
            return Some(Self::WaterTickDay(rest.to_string()));
        }
        None
    }

    pub fn label(&self) -> String {
        match self {
            Self::WebOpen(url) => format!("WebOpen({url})"),
            Self::WebAddSite(name, url) => format!("WebAddSite({name}|{url})"),
            Self::ShelfAdd(name, size, age) => format!("ShelfAdd({name}|{size}|{age})"),
            Self::ShelfRemove(id) => format!("ShelfRemove({id})"),
            Self::ShelfClear => "ShelfClear".to_string(),
            Self::ClipAdd(text) => format!("ClipAdd({text})"),
            Self::ClipClear => "ClipClear".to_string(),
            Self::ClipCopy(id) => format!("ClipCopy({id})"),
            Self::ClipPaste(id) => format!("ClipPaste({id})"),
            Self::TimerStart(min) => format!("TimerStart({min})"),
            Self::TimerTick(sec) => format!("TimerTick({sec})"),
            Self::TimerPause => "TimerPause".to_string(),
            Self::TimerResume => "TimerResume".to_string(),
            Self::TimerReset => "TimerReset".to_string(),
            Self::EyeSetMin(min) => format!("EyeSetMin({min})"),
            Self::EyeTick(sec) => format!("EyeTick({sec})"),
            Self::EyeToggle => "EyeToggle".to_string(),
            Self::EyeTry => "EyeTry".to_string(),
            Self::WaterAdd => "WaterAdd".to_string(),
            Self::WaterSetEnabled(on) => format!("WaterSetEnabled({on})"),
            Self::WaterSetSound(on) => format!("WaterSetSound({on})"),
            Self::WaterStep(key) => format!("WaterStep({key})"),
            Self::WaterTest => "WaterTest".to_string(),
            Self::WaterTickDay(day) => format!("WaterTickDay({day})"),
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers, made public so Golden Matrix tests assert the same functions
// the runtime uses.
// ---------------------------------------------------------------------------

/// Working-tree `site.url.replace(/^https?:\/\//, '')`.
pub fn display_url(url: &str) -> String {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url)
        .to_string()
}

/// `shell.openExternal` is gated to http/https in `src/main/main.ts:762-764`.
pub fn allowed_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Working-tree `relTime()` (`src/renderer/renderer.ts:1045-1051`) over a
/// fixture age in minutes. No `Date.now()` is read.
pub fn rel_time(age_min: i64) -> String {
    let mins = age_min.max(0);
    if mins < 1 {
        "now".to_string()
    } else if mins < 60 {
        format!("{mins}m")
    } else {
        let hours = (mins as f64 / 60.0).round() as i64;
        if hours < 24 { format!("{hours}h") } else { format!("{}d", (hours as f64 / 24.0).round() as i64) }
    }
}

/// Working-tree `site.size` copy: `(size / 1024).toFixed(1) KB`.
pub fn size_text(size: u64) -> String {
    format!("{:.1} KB", size as f64 / 1024.0)
}

/// Working-tree Timer copy: `Math.floor(left/60):String(left%60).padStart(2,'0') tersisa`.
pub fn timer_text(remaining_sec: u64) -> String {
    if remaining_sec == 0 {
        TIMER_IDLE.to_string()
    } else {
        format!("{}:{:02} tersisa", remaining_sec / 60, remaining_sec % 60)
    }
}

/// Working-tree eye countdown copy (minutes are whole because the fixture
/// remaining is a whole number of seconds).
pub fn eye_text(on: bool, remaining_sec: u64) -> String {
    if !on {
        return EYE_OFF_TEXT.to_string();
    }
    format!(
        "Pengingat berikutnya dalam {}:{:02} · lihat jauh 20 detik.",
        remaining_sec / 60,
        remaining_sec % 60
    )
}

/// Working-tree `{ml} dari {goal/1000}L` and the `pad(hour).00` stepper values.
pub fn water_now(ml: i64, goal_ml: i64) -> String {
    format!("{ml} dari {}L", goal_ml / 1000)
}

pub fn pad2(value: i64) -> String {
    format!("{value:02}")
}

/// Working-tree water schedule: `slots` and `per` exactly as panels.ts:334-337.
pub fn water_schedule(goal_ml: i64, start: i64, end: i64, every: i64) -> String {
    let slots = (((end - start) * 60) as f64 / every as f64).round().max(1.0) as i64;
    let per = ((goal_ml as f64 / slots as f64 / 10.0).round() * 10.0).max(10.0) as i64;
    format!(
        "{slots} kali sehari, sekitar {per} ml · {}.00–{}.00",
        pad2(start),
        pad2(end)
    )
}

// ---------------------------------------------------------------------------
// Immutable panel content views
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebPanelContent {
    /// Display name and scheme-stripped URL, in working-tree order.
    pub sites: Vec<(String, String)>,
    /// Full fixture URL behind each site button, used only for open intents.
    pub site_urls: Vec<String>,
    pub add_site: String,
    pub name_label: String,
    pub name_placeholder: String,
    pub url_label: String,
    pub url_placeholder: String,
    pub save_label: String,
    pub native_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfRow {
    pub id: String,
    pub name: String,
    pub size: String,
    pub time: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfPanelContent {
    pub drop_label: String,
    pub empty_text: String,
    pub rows: Vec<ShelfRow>,
    pub native_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipRow {
    pub id: String,
    pub text: String,
    pub time: String,
    pub copy_label: String,
    pub paste_label: String,
    pub feedback: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardPanelContent {
    pub count_text: String,
    pub clear_label: String,
    pub hint: String,
    pub empty_text: String,
    pub rows: Vec<ClipRow>,
    pub native_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimerPanelContent {
    pub chips: Vec<String>,
    pub stop_label: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemindersPanelContent {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterPanelContent {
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
    pub enabled: bool,
    pub toggle_label: String,
}

/// Immutable view of all six panels plus the ordered fingerprint the Golden
/// Matrix compares. Renderers only read this value.
#[derive(Clone, Debug)]
pub struct UtilitySnapshot {
    pub lines: Vec<String>,
    pub web: WebPanelContent,
    pub shelf: ShelfPanelContent,
    pub clipboard: ClipboardPanelContent,
    pub timer: TimerPanelContent,
    pub reminders: RemindersPanelContent,
    pub water: WaterPanelContent,
    pub web_open_outcome: String,
    pub clip_feedback: String,
    pub eye_last: String,
    pub water_last: String,
    pub auto_pastes: u32,
}

impl UtilitySnapshot {
    pub fn summary(&self) -> String {
        format!(
            "web={} shelf={} clips={} timer='{}' eye={} water={} auto_pastes={}",
            self.web.sites.len(),
            self.shelf.rows.len(),
            self.clipboard.rows.len(),
            self.timer.text,
            self.reminders.badge,
            self.water.now_text,
            self.auto_pastes
        )
    }
}

// ---------------------------------------------------------------------------
// Canonical state: AppState is the only mutator (ADR-0005)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct UtilityContentState {
    sites: Vec<SiteFixture>,
    shelf: Vec<ShelfItemFixture>,
    clips: Vec<ClipItemFixture>,
    timer_remaining_sec: u64,
    timer_paused: bool,
    eye_min: u32,
    last_eye_min: u32,
    eye_sound: bool,
    eye_remaining_sec: u64,
    water_ml: i64,
    water_goal_ml: i64,
    water_start_hour: i64,
    water_end_hour: i64,
    water_every_min: i64,
    water_enabled: bool,
    water_sound: bool,
    water_day: String,
    clip_feedback: String,
    clip_feedback_id: String,
    web_open_outcome: String,
    eye_last: String,
    water_last: String,
    auto_pastes: u32,
    actions: Vec<String>,
}

impl Default for UtilityContentState {
    fn default() -> Self {
        Self::from_fixture(&UtilityFixture::default())
    }
}

impl UtilityContentState {
    pub fn from_fixture(fixture: &UtilityFixture) -> Self {
        let last_eye_min = if fixture.eye_min > 0 { fixture.eye_min } else { 30 };
        Self {
            sites: fixture.sites.clone(),
            shelf: fixture.shelf.clone(),
            clips: fixture.clips.clone(),
            timer_remaining_sec: fixture.timer_remaining_sec,
            timer_paused: false,
            eye_min: fixture.eye_min,
            last_eye_min,
            eye_sound: fixture.eye_sound,
            eye_remaining_sec: fixture.eye_remaining_sec,
            water_ml: fixture.water_ml,
            water_goal_ml: fixture.water_goal_ml,
            water_start_hour: fixture.water_start_hour,
            water_end_hour: fixture.water_end_hour,
            water_every_min: fixture.water_every_min,
            water_enabled: fixture.water_enabled,
            water_sound: fixture.water_sound,
            water_day: fixture.water_day.clone(),
            clip_feedback: String::new(),
            clip_feedback_id: String::new(),
            web_open_outcome: String::new(),
            eye_last: String::new(),
            water_last: String::new(),
            auto_pastes: 0,
            actions: Vec::new(),
        }
    }

    pub fn load_fixture(&mut self, fixture: &UtilityFixture) {
        *self = Self::from_fixture(fixture);
    }

    fn record(&mut self, line: String) {
        self.actions.push(line);
    }

    /// The only mutation path for utility panels. Fixture adapters never call
    /// this directly; `AppState::apply` routes egui/shell intents here.
    pub fn apply(&mut self, intent: UtilityIntent) {
        match intent {
            UtilityIntent::WebOpen(url) => {
                let scheme = if let Some(s) = url.split_once("://") { s.0 } else { "-" };
                let allowed = allowed_url(&url);
                self.web_open_outcome = if allowed {
                    "intent-only".to_string()
                } else {
                    "rejected: scheme is not http/https".to_string()
                };
                self.record(format!(
                    "web-open|url={url}|scheme={scheme}|allowed={allowed}|via=ShellExecute-style-intent|embedded_browser=false"
                ));
            }
            UtilityIntent::WebAddSite(name, url) => {
                if !allowed_url(&url) {
                    self.record(format!("web-add|name={name}|url={url}|allowed=false"));
                    return;
                }
                self.sites.push(SiteFixture { name, url: url.clone() });
                if self.sites.len() > MAX_CLIPS {
                    self.sites.remove(0);
                }
                self.record(format!("web-add|name={}|url={}|allowed=true", self.sites.last().unwrap().name, url));
            }
            UtilityIntent::ShelfAdd(name, size, age) => {
                if self.shelf.len() >= MAX_SHELF {
                    self.shelf.remove(0);
                }
                let id = format!("fixture-{}", self.shelf.len() + 1);
                self.shelf.push(ShelfItemFixture {
                    id: id.clone(),
                    name,
                    size,
                    at_age_min: age,
                });
                self.record(format!("shelf-add|id={id}|count={}|fixture_only=true", self.shelf.len()));
            }
            UtilityIntent::ShelfRemove(id) => {
                let before = self.shelf.len();
                self.shelf.retain(|i| i.id != id);
                self.record(format!("shelf-remove|id={id}|removed={}|count={}", before - self.shelf.len(), self.shelf.len()));
            }
            UtilityIntent::ShelfClear => {
                let removed = self.shelf.len();
                self.shelf.clear();
                self.record(format!("shelf-clear|removed={removed}|count=0"));
            }
            UtilityIntent::ClipAdd(text) => {
                if self.clips.len() >= MAX_CLIPS {
                    self.clips.remove(0);
                }
                let id = format!("clip-{}", self.clips.len() + 1);
                self.clips.push(ClipItemFixture { id: id.clone(), text, at_age_min: 0 });
                self.record(format!("clip-add|id={id}|count={}|text_only=true", self.clips.len()));
            }
            UtilityIntent::ClipClear => {
                let removed = self.clips.len();
                self.clips.clear();
                self.clip_feedback.clear();
                self.clip_feedback_id.clear();
                self.record(format!("clip-clear|removed={removed}|count=0"));
            }
            UtilityIntent::ClipCopy(id) => {
                let ok = self.clips.iter().any(|c| c.id == id);
                self.clip_feedback = if ok { CLIP_OK_COPY.to_string() } else { CLIP_FAIL.to_string() };
                self.clip_feedback_id = id.clone();
                self.record(format!(
                    "clip-copy|id={id}|feedback={}|real_clipboard_write=false",
                    self.clip_feedback
                ));
            }
            UtilityIntent::ClipPaste(id) => {
                let ok = self.clips.iter().any(|c| c.id == id);
                self.clip_feedback = if ok { CLIP_OK_PASTE.to_string() } else { CLIP_FAIL.to_string() };
                self.clip_feedback_id = id.clone();
                // No keybd_event is synthesized: auto_pastes stays zero in
                // every gate and no real keystroke reaches another app.
                self.record(format!(
                    "clip-paste|id={id}|feedback={}|auto_pastes=0|real_keystroke=false",
                    self.clip_feedback
                ));
            }
            UtilityIntent::TimerStart(min) => {
                self.timer_remaining_sec = min * 60;
                self.timer_paused = false;
                self.record(format!("timer-start|minutes={min}|remaining={}", self.timer_remaining_sec));
            }
            UtilityIntent::TimerTick(sec) => {
                self.timer_remaining_sec = self.timer_remaining_sec.saturating_sub(sec);
                self.record(format!("timer-tick|remaining={}|paused={}", self.timer_remaining_sec, self.timer_paused));
            }
            UtilityIntent::TimerPause => {
                self.timer_paused = true;
                self.record(format!("timer-pause|remaining={}", self.timer_remaining_sec));
            }
            UtilityIntent::TimerResume => {
                self.timer_paused = false;
                self.record(format!("timer-resume|remaining={}", self.timer_remaining_sec));
            }
            UtilityIntent::TimerReset => {
                self.timer_remaining_sec = 0;
                self.timer_paused = false;
                self.record(format!("timer-reset|text={TIMER_IDLE}"));
            }
            UtilityIntent::EyeSetMin(min) => {
                self.eye_min = min;
                if min > 0 {
                    self.last_eye_min = min;
                    self.eye_remaining_sec = min as u64 * 60;
                } else {
                    self.eye_remaining_sec = 0;
                }
                self.record(format!("eye-set|min={min}|badge={}|remaining={}", if min > 0 { BADGE_ON } else { BADGE_OFF }, self.eye_remaining_sec));
            }
            UtilityIntent::EyeTick(sec) => {
                if self.eye_min > 0 {
                    self.eye_remaining_sec = self.eye_remaining_sec.saturating_sub(sec);
                }
                self.record(format!("eye-tick|remaining={}|min={}", self.eye_remaining_sec, self.eye_min));
            }
            UtilityIntent::EyeToggle => {
                let next = if self.eye_min > 0 { 0 } else { self.last_eye_min };
                self.apply(UtilityIntent::EyeSetMin(next));
            }
            UtilityIntent::EyeTry => {
                let beep_hz = if self.eye_sound { EYE_BEEP_HZ } else { 0 };
                self.eye_last = format!(
                    "notify={EYE_NOTIFY_TITLE}|body={EYE_NOTIFY_BODY}|beep_hz={beep_hz}|native={REMINDER_NATIVE_NOTE}"
                );
            }
            UtilityIntent::WaterAdd => {
                self.water_ml += WATER_STEP;
                self.record(format!("water-add|ml={}|total={}|day={}", WATER_STEP, self.water_ml, self.water_day));
            }
            UtilityIntent::WaterSetEnabled(on) => {
                self.water_enabled = on;
                self.record(format!("water-enabled|on={on}|badge={}", if on { BADGE_ON } else { BADGE_OFF }));
            }
            UtilityIntent::WaterSetSound(on) => {
                self.water_sound = on;
                self.record(format!("water-sound|on={on}"));
            }
            UtilityIntent::WaterStep(key) => {
                match key.as_str() {
                    "goal-" => self.water_goal_ml = (self.water_goal_ml - 250).max(500),
                    "goal+" => self.water_goal_ml = (self.water_goal_ml + 250).min(5000),
                    "start-" => self.water_start_hour = (self.water_start_hour - 1).max(0),
                    "start+" => self.water_start_hour = (self.water_start_hour + 1).min(self.water_end_hour - 1),
                    "end-" => self.water_end_hour = (self.water_end_hour - 1).max(self.water_start_hour + 1),
                    "end+" => self.water_end_hour = (self.water_end_hour + 1).min(23),
                    "every-" => self.water_every_min = (self.water_every_min - 15).max(15),
                    "every+" => self.water_every_min = (self.water_every_min + 15).min(180),
                    _ => {}
                }
                self.record(format!(
                    "water-step|key={key}|goal={}|start={}|end={}|every={}",
                    self.water_goal_ml, self.water_start_hour, self.water_end_hour, self.water_every_min
                ));
            }
            UtilityIntent::WaterTest => {
                self.water_last = format!(
                    "notify={WATER_NOTIFY_TITLE}|body={WATER_NOTIFY_BODY}|beep_hz={WATER_BEEP_HZ}|native={REMINDER_NATIVE_NOTE}"
                );
            }
            UtilityIntent::WaterTickDay(day) => {
                // Working tree: `waterDay !== todayKey() && waterMl > 0`.
                let reset = day != self.water_day && self.water_ml > 0;
                if reset {
                    self.water_ml = 0;
                }
                self.water_day = day.clone();
                self.record(format!("water-day|day={day}|reset={reset}|ml={}", self.water_ml));
            }
        }
    }

    pub fn snapshot(&self) -> UtilitySnapshot {
        let web = WebPanelContent {
            sites: self
                .sites
                .iter()
                .map(|s| (s.name.clone(), display_url(&s.url)))
                .collect(),
            site_urls: self.sites.iter().map(|s| s.url.clone()).collect(),
            add_site: WEB_ADD_SITE.to_string(),
            name_label: WEB_NAME_LABEL.to_string(),
            name_placeholder: WEB_NAME_PLACEHOLDER.to_string(),
            url_label: WEB_URL_LABEL.to_string(),
            url_placeholder: WEB_URL_PLACEHOLDER.to_string(),
            save_label: WEB_SAVE_LABEL.to_string(),
            native_note: WEB_NATIVE_NOTE.to_string(),
        };
        let shelf = ShelfPanelContent {
            drop_label: SHELF_DROP.to_string(),
            empty_text: SHELF_EMPTY.to_string(),
            rows: self
                .shelf
                .iter()
                .map(|i| ShelfRow {
                    id: i.id.clone(),
                    name: i.name.clone(),
                    size: size_text(i.size),
                    time: rel_time(i.at_age_min),
                })
                .collect(),
            native_note: SHELF_NATIVE_NOTE.to_string(),
        };
        let clipboard = ClipboardPanelContent {
            count_text: format!("{} item", self.clips.len()),
            clear_label: CLIP_CLEAR.to_string(),
            hint: CLIP_HINT.to_string(),
            empty_text: CLIP_EMPTY.to_string(),
            rows: self
                .clips
                .iter()
                .map(|c| ClipRow {
                    id: c.id.clone(),
                    // Working-tree copy collapses whitespace and slices to 120.
                    text: c.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect(),
                    time: rel_time(c.at_age_min),
                    copy_label: CLIP_COPY.to_string(),
                    paste_label: CLIP_PASTE.to_string(),
                    feedback: if c.id == self.clip_feedback_id { self.clip_feedback.clone() } else { String::new() },
                })
                .collect(),
            native_note: CLIP_NATIVE_NOTE.to_string(),
        };
        let timer = TimerPanelContent {
            chips: TIMER_CHIPS.iter().map(|s| s.to_string()).collect(),
            stop_label: TIMER_STOP.to_string(),
            text: timer_text(self.timer_remaining_sec),
        };
        let eye_on = self.eye_min > 0;
        let reminders = RemindersPanelContent {
            title: EYE_TITLE.to_string(),
            sub: EYE_SUB.to_string(),
            badge: if eye_on { BADGE_ON } else { BADGE_OFF }.to_string(),
            toggle: if eye_on { TOGGLE_ON } else { TOGGLE_OFF }.to_string(),
            chips: EYE_CHIPS.iter().map(|s| s.to_string()).collect(),
            active_min: self.eye_min,
            alarm_label: EYE_ALARM.to_string(),
            try_label: EYE_TRY.to_string(),
            text: eye_text(eye_on, self.eye_remaining_sec),
            native_note: REMINDER_NATIVE_NOTE.to_string(),
        };
        let water = WaterPanelContent {
            title: WATER_TITLE.to_string(),
            sub: WATER_SUB.to_string(),
            badge: if self.water_enabled { BADGE_ON } else { BADGE_OFF }.to_string(),
            now_text: water_now(self.water_ml, self.water_goal_ml),
            add_label: WATER_ADD.to_string(),
            schedule: water_schedule(
                self.water_goal_ml,
                self.water_start_hour,
                self.water_end_hour,
                self.water_every_min,
            ),
            stepper_labels: WATER_STEPPERS.iter().map(|s| s.to_string()).collect(),
            goal_text: format!("{}L", self.water_goal_ml / 1000),
            start_text: format!("{}.00", pad2(self.water_start_hour)),
            end_text: format!("{}.00", pad2(self.water_end_hour)),
            every_text: format!("{} mnt", self.water_every_min),
            test_label: WATER_TEST.to_string(),
            sound_label: WATER_SOUND.to_string(),
            sound_on: self.water_sound,
            enabled: self.water_enabled,
            toggle_label: if self.water_enabled { WATER_DEACTIVATE } else { WATER_ACTIVATE }.to_string(),
        };

        let first_site = self.sites.first().map(|s| s.name.clone()).unwrap_or_default();
        let first_shelf = self.shelf.first().map(|s| s.name.clone()).unwrap_or_default();
        let mut lines = vec![
            format!(
                "web|sites={}|first={}|url={}|add={}|native={}",
                self.sites.len(),
                first_site,
                self.sites.first().map(|s| display_url(&s.url)).unwrap_or_default(),
                WEB_ADD_SITE,
                WEB_NATIVE_NOTE
            ),
            format!(
                "shelf|items={}|first={}|empty={}|native={}",
                self.shelf.len(), first_shelf, SHELF_EMPTY, SHELF_NATIVE_NOTE
            ),
            format!(
                "clipboard|items={}|count={}|hint={}|feedback={}|auto_pastes={}|native={}",
                self.clips.len(), clipboard.count_text, CLIP_HINT, self.clip_feedback, self.auto_pastes, CLIP_NATIVE_NOTE
            ),
            format!(
                "timer|text={}|paused={}|chips={}|stop={}",
                timer.text, self.timer_paused, TIMER_CHIPS.join("/"), TIMER_STOP
            ),
            format!(
                "reminders|title={}|badge={}|toggle={}|min={}|text={}|alarm={}|try={}|native={}",
                EYE_TITLE, reminders.badge, reminders.toggle, self.eye_min, reminders.text,
                EYE_ALARM, EYE_TRY, REMINDER_NATIVE_NOTE
            ),
            format!(
                "water|title={}|badge={}|now={}|add={}|schedule={}|toggle={}|sound={}|day={}",
                WATER_TITLE, water.badge, water.now_text, WATER_ADD, water.schedule,
                water.toggle_label, self.water_sound, self.water_day
            ),
        ];
        if !self.web_open_outcome.is_empty() {
            lines.push(format!("web-open-outcome|{}", self.web_open_outcome));
        }
        if !self.eye_last.is_empty() {
            lines.push(format!("eye-alarm|{}", self.eye_last));
        }
        if !self.water_last.is_empty() {
            lines.push(format!("water-alarm|{}", self.water_last));
        }
        lines.extend(self.actions.iter().cloned());
        UtilitySnapshot {
            lines,
            web,
            shelf,
            clipboard,
            timer,
            reminders,
            water,
            web_open_outcome: self.web_open_outcome.clone(),
            clip_feedback: self.clip_feedback.clone(),
            eye_last: self.eye_last.clone(),
            water_last: self.water_last.clone(),
            auto_pastes: self.auto_pastes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> UtilityFixture {
        UtilityFixture::default()
    }

    #[test]
    fn exact_working_tree_default_strings() {
        let s = UtilityContentState::from_fixture(&fixture()).snapshot();
        assert_eq!(s.web.sites, vec![
            ("YT Music".to_string(), "music.youtube.com".to_string()),
            ("YouTube".to_string(), "www.youtube.com".to_string()),
            ("Spotify".to_string(), "open.spotify.com".to_string()),
        ]);
        assert_eq!(s.web.add_site, "+ Add a site");
        assert_eq!(s.web.save_label, "Simpan");
        assert_eq!(s.shelf.drop_label, "Drop files here");
        assert_eq!(s.shelf.empty_text, "Shelf kosong. Seret file ke area di atas.");
        assert_eq!(s.clipboard.count_text, "0 item");
        assert_eq!(s.clipboard.clear_label, "Clear");
        assert_eq!(s.clipboard.empty_text, CLIP_EMPTY);
        assert_eq!(s.timer.text, "Nothing running yet");
        assert_eq!(s.timer.chips, vec!["1 min", "5 min", "10 min"]);
        assert_eq!(s.reminders.title, "Eye break reminder");
        assert_eq!(s.reminders.sub, "Istirahatkan mata secara berkala");
        assert_eq!(s.reminders.badge, "Mati");
        assert_eq!(s.reminders.toggle, "Off");
        assert_eq!(s.reminders.text, EYE_OFF_TEXT);
        assert_eq!(s.water.title, "Water reminder");
        assert_eq!(s.water.now_text, "0 dari 2L");
        assert_eq!(s.water.schedule, "14 kali sehari, sekitar 140 ml · 08.00–22.00");
        assert_eq!(s.water.toggle_label, "Aktifkan");
        assert_eq!(s.auto_pastes, 0);
    }

    #[test]
    fn web_open_is_intent_only_and_rejects_non_http() {
        let mut s = UtilityContentState::from_fixture(&fixture());
        s.apply(UtilityIntent::WebOpen("https://www.youtube.com".into()));
        assert_eq!(s.snapshot().web_open_outcome, "intent-only");
        assert!(s.snapshot().lines.iter().any(|l| l.contains("embedded_browser=false")));
        s.apply(UtilityIntent::WebOpen("file:///C:/secret".into()));
        assert!(s.snapshot().web_open_outcome.contains("rejected"));
    }

    #[test]
    fn shelf_clipboard_and_timer_transitions_are_fixture_backed() {
        let mut s = UtilityContentState::from_fixture(&fixture());
        s.apply(UtilityIntent::ShelfAdd("catatan.txt".into(), 1536, 3));
        assert_eq!(s.snapshot().shelf.rows[0].size, "1.5 KB");
        assert_eq!(s.snapshot().shelf.rows[0].time, "3m");
        s.apply(UtilityIntent::ShelfClear);
        assert!(s.snapshot().shelf.rows.is_empty());

        s.apply(UtilityIntent::ClipAdd("Halo dunia".into()));
        assert_eq!(s.snapshot().clipboard.count_text, "1 item");
        s.apply(UtilityIntent::ClipCopy("clip-1".into()));
        assert_eq!(s.snapshot().clip_feedback, "Tersalin");
        s.apply(UtilityIntent::ClipPaste("clip-1".into()));
        assert_eq!(s.snapshot().clip_feedback, "Ditempel");
        assert_eq!(s.snapshot().auto_pastes, 0);
        s.apply(UtilityIntent::ClipClear);
        assert_eq!(s.snapshot().clipboard.count_text, "0 item");

        s.apply(UtilityIntent::TimerStart(1));
        assert_eq!(s.snapshot().timer.text, "1:00 tersisa");
        s.apply(UtilityIntent::TimerPause);
        s.apply(UtilityIntent::TimerTick(30));
        assert_eq!(s.snapshot().timer.text, "0:30 tersisa");
        s.apply(UtilityIntent::TimerReset);
        assert_eq!(s.snapshot().timer.text, "Nothing running yet");
    }

    #[test]
    fn reminders_and_water_transitions_match_working_tree() {
        let mut s = UtilityContentState::from_fixture(&fixture());
        s.apply(UtilityIntent::EyeSetMin(30));
        let v = s.snapshot();
        assert_eq!(v.reminders.badge, "Aktif");
        assert_eq!(v.reminders.toggle, "On");
        assert_eq!(v.reminders.text, "Pengingat berikutnya dalam 30:00 · lihat jauh 20 detik.");
        s.apply(UtilityIntent::EyeTick(70));
        assert_eq!(s.snapshot().reminders.text, "Pengingat berikutnya dalam 28:50 · lihat jauh 20 detik.");
        s.apply(UtilityIntent::EyeTry);
        assert!(s.snapshot().eye_last.contains("Istirahatkan mata"));
        assert!(s.snapshot().eye_last.contains(&format!("beep_hz={}", EYE_BEEP_HZ)));
        let mut silent = UtilityContentState::from_fixture(&UtilityFixture {
            eye_sound: false,
            ..fixture()
        });
        silent.apply(UtilityIntent::EyeTry);
        assert!(silent.snapshot().eye_last.contains("beep_hz=0"));
        s.apply(UtilityIntent::EyeToggle);
        assert_eq!(s.snapshot().reminders.badge, "Mati");

        s.apply(UtilityIntent::WaterAdd);
        assert_eq!(s.snapshot().water.now_text, "140 dari 2L");
        s.apply(UtilityIntent::WaterSetEnabled(true));
        assert_eq!(s.snapshot().water.toggle_label, "Matikan");
        s.apply(UtilityIntent::WaterStep("goal+".into()));
        assert_eq!(s.snapshot().water.goal_text, "2L"); // 2250 / 1000 integer
        s.apply(UtilityIntent::WaterTest);
        assert!(s.snapshot().water_last.contains("Waktunya minum"));
        s.apply(UtilityIntent::WaterTickDay("2026-11-22".into()));
        assert_eq!(s.snapshot().water.now_text, "0 dari 2L");
    }

    #[test]
    fn intent_round_trip_covers_every_control() {
        let tokens = [
            "WebOpen(https://a.test)", "WebAddSite(A|https://a.test)",
            "ShelfAdd(a.txt|1024|2)", "ShelfRemove(fixture-1)", "ShelfClear",
            "ClipAdd(teks)", "ClipClear", "ClipCopy(clip-1)", "ClipPaste(clip-1)",
            "TimerStart(5)", "TimerTick(10)", "TimerPause", "TimerResume", "TimerReset",
            "EyeSetMin(45)", "EyeTick(5)", "EyeToggle", "EyeTry",
            "WaterAdd", "WaterSetEnabled(true)", "WaterSetSound(false)",
            "WaterStep(every+)", "WaterTest", "WaterTickDay(2026-11-22)",
        ];
        for token in tokens {
            let parsed = UtilityIntent::parse(token).unwrap_or_else(|| panic!("{token} must parse"));
            assert_eq!(parsed.label(), token, "label must be deterministic for {token}");
        }
        assert_eq!(UtilityIntent::parse("nonsense"), None);
    }

    #[test]
    fn pure_string_helpers_are_exact() {
        assert_eq!(display_url("https://music.youtube.com"), "music.youtube.com");
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(rel_time(0), "now");
        assert_eq!(rel_time(3), "3m");
        assert_eq!(rel_time(120), "2h");
        assert_eq!(rel_time(2880), "2d");
        assert_eq!(timer_text(65), "1:05 tersisa");
        assert_eq!(water_schedule(2000, 8, 22, 60), "14 kali sehari, sekitar 140 ml · 08.00–22.00");
    }
}
