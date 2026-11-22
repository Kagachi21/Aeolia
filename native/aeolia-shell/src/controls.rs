//! Controls panel and OS capability adapters (issue #21, ADR-0002/0004/0005).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * Controls tab: `src/renderer/index.html:154`
//!   * Control Centre strings/sliders/tiles/strip/hint:
//!     `src/renderer/index.html:398-455`
//!   * Slider/mute/brightness/volume wiring:
//!     `src/renderer/renderer.ts:823-865`
//!   * CPU/RAM strip and Clear RAM button states:
//!     `src/renderer/renderer.ts:1418-1456`
//!   * Hotkey registration and defaults:
//!     `src/main/main.ts:198-216`, `src/main/settings.ts:151-152,198`
//!   * Keys page labels/hints: `src/settings/settings.ts:956-960,1032,1047`
//!   * Media/volume keys and DDC/CI: `src/main/keys.ts`,
//!     `src/main/systemControl.ts`
//!   * Clean RAM / stats: `src/main/ramClean.ts`
//!
//! This module is a pure, fixture-backed content/behavior model. The gates
//! (--matrix / --self-test) never synthesize a keystroke, query a real monitor,
//! trim a real working set, claim a hotkey registration, or fabricate an OS
//! permission. The real Win32 adapter seam at the bottom of this file is used
//! only by the interactive Windows shell; it reports success or an honest
//! failure and never supplies canonical state. `AppState` owns all mutation.

use serde::Deserialize;
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Exact working-tree strings
// ---------------------------------------------------------------------------

pub const TAB_LABEL: &str = "Controls";
pub const BRIGHTNESS_LABEL: &str = "Brightness";
pub const VOLUME_LABEL: &str = "Volume";
/// The HTML ships value="50" for both wells before the real query resolves.
pub const DEFAULT_SLIDER_VALUE: i32 = 50;
/// `systemControl.ts:38` - each media volume press moves 2 %.
pub const VOLUME_STEP_PERCENT: i32 = 2;

/// (visible label, `data-settings` URI). The Mute tile is a toggle with no URI.
pub const TILES: [(&str, &str); 5] = [
    ("Wi-Fi", "ms-settings:network-wifi"),
    ("Bluetooth", "ms-settings:bluetooth"),
    ("Night light", "ms-settings:nightlight"),
    ("Focus", "ms-settings:quiethours"),
    ("Mute", ""),
];

pub const CPU_LABEL: &str = "CPU";
pub const RAM_LABEL: &str = "RAM";
pub const CLEAN_RAM_LABEL: &str = "Clear RAM";
pub const CLEANING_LABEL: &str = "Cleaning...";
pub const STAT_PLACEHOLDER: &str = "-";
pub const PANEL_HINT: &str =
    "Brightness lewat DDC/CI monitor. Volume memakai langkah tombol media, jadi posisinya perkiraan.";

// Keys page (`src/settings/settings.ts:956-960,1032,1047`).
pub const KEYS_SECTION: &str = "Global shortcuts";
pub const HOTKEY_OPEN_LABEL: &str = "Open or close the island";
pub const HOTKEY_OPEN_HINT: &str = "Contoh: Ctrl+Alt+N";
pub const HOTKEY_PLAY_LABEL: &str = "Play / pause";
pub const HOTKEY_PLAY_HINT: &str = "Contoh: Ctrl+Alt+P";
pub const CAPTURE_ROW_LABEL: &str = "Ctrl+Shift+S";
pub const CAPTURE_ROW_HINT: &str = "Matikan bila pintasan ini dipakai aplikasi lain.";
pub const CAPTURE_ROW_DEFAULT: &str = "Aktif";
pub const KEYS_NOTE: &str = "Tekan Enter setelah mengetik. Hotkey didaftarkan ulang otomatis.";
pub const SYSTEM_NOTE: &str =
    "Kontrol sistem nyata: brightness lewat DDC/CI, volume dan mute lewat tombol media, CPU/RAM lewat Win32, Clear RAM lewat EmptyWorkingSet.";

/// Honest native-build capability note. Never a user-visible working-tree
/// string; it is recorded beside the exact strings so a probe can tell fixture
/// evidence from a real OS call.
pub const NATIVE_NOTE: &str =
    "native: fixture adapters in gates; real Win32 seam (RegisterHotKey/keybd_event/DDC-CI/EmptyWorkingSet) only in the interactive shell";

// ---------------------------------------------------------------------------
// Fixture inputs (all pure; injected by AppState, never read from the OS)
// ---------------------------------------------------------------------------

fn default_open_combo() -> String { HOTKEY_OPEN_HINT.rsplit_once(' ').map_or("Ctrl+Alt+N".into(), |(_, v)| v.into()) }
fn default_play_combo() -> String { HOTKEY_PLAY_HINT.rsplit_once(' ').map_or("Ctrl+Alt+P".into(), |(_, v)| v.into()) }
fn default_capture_combo() -> String { CAPTURE_ROW_LABEL.to_string() }
fn default_registered() -> String { "registered".to_string() }
fn default_cpu() -> i32 { -1 }

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HotkeyBindingFixture {
    #[serde(default = "default_registered")]
    /// "registered" | "conflict" | "off" - an honest adapter result.
    pub registration: String,
}

impl Default for HotkeyBindingFixture {
    fn default() -> Self {
        Self { registration: default_registered() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BrightnessFixture {
    /// DDC/CI support is never assumed: an absent fixture is unsupported.
    pub supported: bool,
    pub current: i32,
    pub min: i32,
    pub max: i32,
}

impl Default for BrightnessFixture {
    fn default() -> Self {
        Self { supported: false, current: 0, min: 0, max: 100 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CleanRamFixture {
    /// When false the adapter failed and no freed-byte claim is made.
    pub ok: bool,
    pub freed_mb: i64,
    pub trimmed: i64,
    pub denied: i64,
}

impl Default for CleanRamFixture {
    fn default() -> Self {
        Self { ok: false, freed_mb: 0, trimmed: 0, denied: 0 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ControlsFixture {
    pub open_combo: String,
    pub play_combo: String,
    pub capture_combo: String,
    pub open_binding: HotkeyBindingFixture,
    pub play_binding: HotkeyBindingFixture,
    pub capture_binding: HotkeyBindingFixture,
    pub brightness: BrightnessFixture,
    pub volume_estimate: i32,
    pub cpu_percent: i32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub clean_ram: CleanRamFixture,
}

impl Default for ControlsFixture {
    fn default() -> Self {
        Self {
            open_combo: default_open_combo(),
            play_combo: default_play_combo(),
            capture_combo: default_capture_combo(),
            open_binding: HotkeyBindingFixture::default(),
            play_binding: HotkeyBindingFixture::default(),
            capture_binding: HotkeyBindingFixture::default(),
            brightness: BrightnessFixture::default(),
            volume_estimate: DEFAULT_SLIDER_VALUE,
            cpu_percent: default_cpu(),
            ram_used_mb: 0,
            ram_total_mb: 0,
            clean_ram: CleanRamFixture::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic interaction vocabulary
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyKey {
    Open,
    PlayPause,
    Capture,
}

impl HotkeyKey {
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "open" => Some(Self::Open),
            "play_pause" | "play-pause" => Some(Self::PlayPause),
            "capture" => Some(Self::Capture),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::PlayPause => "play_pause",
            Self::Capture => "capture",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlsIntent {
    /// A registered global accelerator fired. Conflicts/off stay honest.
    HotkeyFire(HotkeyKey),
    VolumeUp(u32),
    VolumeDown(u32),
    Mute,
    BrightnessRead,
    BrightnessSet(i32),
    CleanRam,
    /// ms-settings:* tile: intent only, no ShellExecute in the gates.
    SettingsTile(String),
    /// Refresh the CPU/RAM strip from the fixture adapter.
    StatsRefresh,
}

impl ControlsIntent {
    pub fn parse(value: &str) -> Option<Self> {
        let arg = |prefix: &str| -> Option<&str> {
            value.strip_prefix(prefix).and_then(|r| r.strip_suffix(')'))
        };
        match value {
            "Mute" => return Some(Self::Mute),
            "BrightnessRead" => return Some(Self::BrightnessRead),
            "CleanRam" => return Some(Self::CleanRam),
            "StatsRefresh" => return Some(Self::StatsRefresh),
            _ => {}
        }
        if let Some(rest) = arg("HotkeyFire(") {
            return HotkeyKey::parse(rest).map(Self::HotkeyFire);
        }
        if let Some(rest) = arg("VolumeUp(") {
            return rest.parse::<u32>().ok().map(Self::VolumeUp);
        }
        if let Some(rest) = arg("VolumeDown(") {
            return rest.parse::<u32>().ok().map(Self::VolumeDown);
        }
        if let Some(rest) = arg("BrightnessSet(") {
            return rest.parse::<i32>().ok().map(Self::BrightnessSet);
        }
        if let Some(rest) = arg("SettingsTile(") {
            return Some(Self::SettingsTile(rest.to_string()));
        }
        None
    }

    pub fn label(&self) -> String {
        match self {
            Self::HotkeyFire(key) => format!("HotkeyFire({})", key.token()),
            Self::VolumeUp(steps) => format!("VolumeUp({steps})"),
            Self::VolumeDown(steps) => format!("VolumeDown({steps})"),
            Self::Mute => "Mute".to_string(),
            Self::BrightnessRead => "BrightnessRead".to_string(),
            Self::BrightnessSet(value) => format!("BrightnessSet({value})"),
            Self::CleanRam => "CleanRam".to_string(),
            Self::SettingsTile(uri) => format!("SettingsTile({uri})"),
            Self::StatsRefresh => "StatsRefresh".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers, shared by the runtime, the Golden Matrix and the self-test
// ---------------------------------------------------------------------------

/// Parse a working-tree accelerator into (MOD_* mask, virtual key). A `None`
/// result is an honest "unsupported combo" - no default is invented.
pub fn hotkey_to_win32(combo: &str) -> Option<(u32, u32)> {
    const VK_MAP: [(&str, u32); 30] = [
        ("ctrl", 0x11), ("alt", 0x12), ("shift", 0x10), ("win", 0x5b),
        ("a", 0x41), ("b", 0x42), ("c", 0x43), ("d", 0x44), ("e", 0x45),
        ("f", 0x46), ("g", 0x47), ("h", 0x48), ("i", 0x49), ("j", 0x4a),
        ("k", 0x4b), ("l", 0x4c), ("m", 0x4d), ("n", 0x4e), ("o", 0x4f),
        ("p", 0x50), ("q", 0x51), ("r", 0x52), ("s", 0x53), ("t", 0x54),
        ("u", 0x55), ("v", 0x56), ("w", 0x57), ("x", 0x58), ("y", 0x59),
        ("z", 0x5a),
    ];
    const MOD_ALT: u32 = 0x1;
    const MOD_CONTROL: u32 = 0x2;
    const MOD_SHIFT: u32 = 0x4;
    const MOD_WIN: u32 = 0x8;

    let lowered = combo.to_ascii_lowercase();
    let parts: Vec<&str> = lowered.split('+').filter(|p| !p.is_empty()).collect();
    let key = *parts.last()?;
    let vk = VK_MAP.iter().find(|(name, _)| *name == key).map(|(_, vk)| *vk)?;
    let mut mods = 0u32;
    for part in &parts[..parts.len() - 1] {
        let flag = match *part {
            "ctrl" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "win" => MOD_WIN,
            _ => return None,
        };
        mods |= flag;
    }
    Some((mods, vk))
}

/// Working-tree `ramLabel()` from `renderer.ts:1423-1431`.
pub fn ram_label(used_mb: u64, total_mb: u64) -> String {
    if total_mb == 0 {
        return STAT_PLACEHOLDER.to_string();
    }
    if total_mb >= 1024 {
        format!("{:.1}/{} GB", used_mb as f64 / 1024.0, (total_mb as f64 / 1024.0).round() as u64)
    } else {
        format!("{used_mb}/{total_mb} MB")
    }
}

pub fn cpu_text(percent: i32) -> String {
    if percent < 0 {
        STAT_PLACEHOLDER.to_string()
    } else {
        format!("{percent}%")
    }
}

/// The Clean RAM button text after an attempt. A failed adapter reverts to the
/// exact working-tree default; no freed-byte claim is fabricated on failure.
pub fn clean_button_text(ok: bool, freed_mb: i64) -> String {
    if ok { format!("{freed_mb} MB freed") } else { CLEAN_RAM_LABEL.to_string() }
}

/// Working-tree `volumeStep()` is relative: `steps * 2 %` (`systemControl.ts`).
pub fn volume_after(estimate: i32, direction_up: bool, steps: u32) -> i32 {
    let delta = (steps as i32) * VOLUME_STEP_PERCENT * if direction_up { 1 } else { -1 };
    (estimate + delta).clamp(0, 100)
}

/// Working-tree `brightnessRange()` normalises the raw DDC/CI range to 0-100.
pub fn brightness_percent(current: i32, min: i32, max: i32) -> i32 {
    let span = (max - min).max(1);
    (((current - min) as f64 / span as f64) * 100.0).round() as i32
}

// ---------------------------------------------------------------------------
// Immutable panel content views
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlsSnapshot {
    /// Exact, ordered fingerprint the Golden Matrix compares.
    pub lines: Vec<String>,
    pub tab_label: String,
    pub brightness_label: String,
    pub brightness_value: String,
    pub brightness_supported: bool,
    pub brightness_disabled: bool,
    pub volume_label: String,
    pub volume_value: String,
    pub tiles: Vec<(String, String)>,
    pub mute_label: String,
    pub cpu_text: String,
    pub ram_text: String,
    pub clean_ram_label: String,
    pub hint: String,
    pub hotkey_open: String,
    pub hotkey_play: String,
    pub hotkey_capture: String,
    pub hotkey_results: BTreeMap<String, String>,
    pub media_last: String,
    pub clean_last: String,
    pub stats_last: String,
    pub open_external_intents: Vec<String>,
}

impl ControlsSnapshot {
    pub fn summary(&self) -> String {
        format!(
            "brightness={}/{} volume={} cpu={} ram={} clean='{}' hotkeys={}",
            if self.brightness_supported { "on" } else { "unsupported" },
            self.brightness_value,
            self.volume_value,
            self.cpu_text,
            self.ram_text,
            self.clean_ram_label,
            self.hotkey_results.len()
        )
    }
}

// ---------------------------------------------------------------------------
// Canonical state: AppState is the only mutator (ADR-0005)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ControlsState {
    fixture: ControlsFixture,
    hotkey_results: BTreeMap<String, String>,
    brightness_supported: bool,
    brightness_current: i32,
    brightness_min: i32,
    brightness_max: i32,
    brightness_display: i32,
    brightness_set_result: String,
    volume_estimate: i32,
    media_last: String,
    clean_ok: bool,
    clean_freed_mb: i64,
    clean_trimmed: i64,
    clean_denied: i64,
    clean_label: String,
    clean_last: String,
    cpu_percent: i32,
    ram_used_mb: u64,
    ram_total_mb: u64,
    stats_last: String,
    open_external_intents: Vec<String>,
    actions: Vec<String>,
}

impl Default for ControlsState {
    fn default() -> Self {
        Self::from_fixture(&ControlsFixture::default())
    }
}

impl ControlsState {
    pub fn from_fixture(fixture: &ControlsFixture) -> Self {
        let brightness_display = if fixture.brightness.supported {
            fixture.brightness.current
        } else {
            DEFAULT_SLIDER_VALUE
        };
        let clean_label = clean_button_text(fixture.clean_ram.ok, fixture.clean_ram.freed_mb);
        Self {
            fixture: fixture.clone(),
            hotkey_results: BTreeMap::new(),
            brightness_supported: fixture.brightness.supported,
            brightness_current: fixture.brightness.current,
            brightness_min: fixture.brightness.min,
            brightness_max: fixture.brightness.max,
            brightness_display,
            brightness_set_result: String::new(),
            volume_estimate: fixture.volume_estimate,
            media_last: String::new(),
            clean_ok: fixture.clean_ram.ok,
            clean_freed_mb: fixture.clean_ram.freed_mb,
            clean_trimmed: fixture.clean_ram.trimmed,
            clean_denied: fixture.clean_ram.denied,
            clean_label,
            clean_last: String::new(),
            cpu_percent: fixture.cpu_percent,
            ram_used_mb: fixture.ram_used_mb,
            ram_total_mb: fixture.ram_total_mb,
            stats_last: String::new(),
            open_external_intents: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn load_fixture(&mut self, fixture: &ControlsFixture) {
        *self = Self::from_fixture(fixture);
    }

    fn record(&mut self, line: String) {
        self.actions.push(line);
    }

    fn binding(&self, key: HotkeyKey) -> (&str, &str) {
        match key {
            HotkeyKey::Open => (&self.fixture.open_combo, &self.fixture.open_binding.registration),
            HotkeyKey::PlayPause => (&self.fixture.play_combo, &self.fixture.play_binding.registration),
            HotkeyKey::Capture => (&self.fixture.capture_combo, &self.fixture.capture_binding.registration),
        }
    }

    /// The only mutation path for the Controls panel. Fixture adapters never
    /// call this directly; `AppState::apply` routes egui/shell intents here.
    pub fn apply(&mut self, intent: ControlsIntent) {
        match intent {
            ControlsIntent::HotkeyFire(key) => {
                let (combo, registration) = {
                    let (combo, registration) = self.binding(key);
                    (combo.to_string(), registration.to_string())
                };
                let (mods, vk) = hotkey_to_win32(&combo)
                    .map(|(m, v)| (format!("0x{m:x}"), format!("0x{v:x}")))
                    .unwrap_or(("-".to_string(), "-".to_string()));
                let result = match registration.as_str() {
                    "registered" => "fired".to_string(),
                    "conflict" => "unregistered: combo already taken".to_string(),
                    "off" => "unregistered: disabled in settings".to_string(),
                    other => format!("unregistered: {other}"),
                };
                self.hotkey_results.insert(key.token().to_string(), result.clone());
                let line = format!(
                    "hotkey-fire|key={}|combo={}|mods={}|vk={}|registration={}|result={}",
                    key.token(), combo, mods, vk, registration, result
                );
                self.record(line);
            }
            ControlsIntent::VolumeUp(steps) => {
                let before = self.volume_estimate;
                self.volume_estimate = volume_after(before, true, steps);
                self.media_last = format!(
                    "media|action=volume-up|steps={steps}|vk=0xaf|before={before}|after={}|real_keystroke=false",
                    self.volume_estimate
                );
                self.record(self.media_last.clone());
            }
            ControlsIntent::VolumeDown(steps) => {
                let before = self.volume_estimate;
                self.volume_estimate = volume_after(before, false, steps);
                self.media_last = format!(
                    "media|action=volume-down|steps={steps}|vk=0xae|before={before}|after={}|real_keystroke=false",
                    self.volume_estimate
                );
                self.record(self.media_last.clone());
            }
            ControlsIntent::Mute => {
                self.media_last =
                    "media|action=mute|vk=0xad|real_keystroke=false|volume_unchanged=true".to_string();
                self.record(self.media_last.clone());
            }
            ControlsIntent::BrightnessRead => {
                let percent = if self.brightness_supported {
                    brightness_percent(self.brightness_current, self.brightness_min, self.brightness_max)
                } else {
                    DEFAULT_SLIDER_VALUE
                };
                self.brightness_display = percent;
                self.record(format!(
                    "brightness-read|supported={}|raw={}|min={}|max={}|display={}|disabled={}",
                    self.brightness_supported, self.brightness_current, self.brightness_min,
                    self.brightness_max, percent, !self.brightness_supported
                ));
            }
            ControlsIntent::BrightnessSet(percent) => {
                if !self.brightness_supported {
                    self.brightness_set_result = "unsupported: monitor has no DDC/CI".to_string();
                } else {
                    let clamped = percent.clamp(0, 100);
                    self.brightness_display = clamped;
                    // The real adapter writes the raw DDC/CI value; the fixture
                    // reports the resulting percent, never an invented raw level.
                    self.brightness_set_result = format!("set|percent={clamped}|ok=true");
                }
                self.record(format!(
                    "brightness-set|{}|display={}",
                    self.brightness_set_result, self.brightness_display
                ));
            }
            ControlsIntent::CleanRam => {
                // Working tree: button -> "Cleaning...", then the adapter result;
                // an IPC failure reverts to "Clear RAM" with no byte claim.
                let result = if self.clean_ok {
                    format!(
                        "clean-ram|outcome=success|freed_mb={}|trimmed={}|denied={}|label={}",
                        self.clean_freed_mb, self.clean_trimmed, self.clean_denied, self.clean_label
                    )
                } else {
                    format!(
                        "clean-ram|outcome=failed|freed_mb=0|trimmed={}|denied={}|label={}",
                        self.clean_trimmed, self.clean_denied, CLEAN_RAM_LABEL
                    )
                };
                self.clean_last = result.clone();
                self.record(result);
            }
            ControlsIntent::SettingsTile(uri) => {
                let allowed = uri.starts_with("ms-settings:");
                self.open_external_intents.push(if allowed {
                    format!("intent-only|uri={uri}|shell_execute=false")
                } else {
                    format!("rejected|uri={uri}|not an ms-settings URI")
                });
                self.record(format!(
                    "settings-tile|uri={uri}|allowed={allowed}|shell_execute=false"
                ));
            }
            ControlsIntent::StatsRefresh => {
                self.stats_last = format!(
                    "stats|cpu={}|ram={}|source=fixture",
                    cpu_text(self.cpu_percent),
                    ram_label(self.ram_used_mb, self.ram_total_mb)
                );
                self.record(self.stats_last.clone());
            }
        }
    }

    pub fn snapshot(&self) -> ControlsSnapshot {
        let tiles: Vec<(String, String)> = TILES
            .iter()
            .map(|(label, uri)| (label.to_string(), uri.to_string()))
            .collect();
        let brightness_value = self.brightness_display.to_string();
        let volume_value = self.volume_estimate.to_string();
        let mut lines = vec![
            format!(
                "controls-panel|tab={TAB_LABEL}|brightness={brightness_value}|volume={volume_value}|hint={PANEL_HINT}"
            ),
            format!(
                "controls-tiles|Wi-Fi=ms-settings:network-wifi|Bluetooth=ms-settings:bluetooth|Night light=ms-settings:nightlight|Focus=ms-settings:quiethours|Mute=toggle"
            ),
            format!(
                "controls-strip|CPU={}|RAM={}|action={CLEAN_RAM_LABEL}",
                cpu_text(self.cpu_percent),
                ram_label(self.ram_used_mb, self.ram_total_mb)
            ),
            format!(
                "controls-brightness|supported={}|current={}|min={}|max={}|disabled={}|value={brightness_value}",
                self.brightness_supported, self.brightness_current, self.brightness_min,
                self.brightness_max, !self.brightness_supported
            ),
            format!(
                "controls-volume|estimate={}|step_percent={}|value={volume_value}",
                self.volume_estimate, VOLUME_STEP_PERCENT
            ),
        ];
        for (key, combo, registration) in [
            (HotkeyKey::Open, self.fixture.open_combo.as_str(), self.fixture.open_binding.registration.as_str()),
            (HotkeyKey::PlayPause, self.fixture.play_combo.as_str(), self.fixture.play_binding.registration.as_str()),
            (HotkeyKey::Capture, self.fixture.capture_combo.as_str(), self.fixture.capture_binding.registration.as_str()),
        ] {
            let (mods, vk) = hotkey_to_win32(combo)
                .map(|(m, v)| (format!("0x{m:x}"), format!("0x{v:x}")))
                .unwrap_or(("-".to_string(), "-".to_string()));
            let result = self
                .hotkey_results
                .get(key.token())
                .map(String::as_str)
                .unwrap_or("-");
            lines.push(format!(
                "controls-hotkey|key={}|combo={}|mods={}|vk={}|registration={}|result={}",
                key.token(), combo, mods, vk, registration, result
            ));
        }
        lines.push(format!(
            "controls-clean-ram|ok={}|freed_mb={}|trimmed={}|denied={}|label={}",
            self.clean_ok, self.clean_freed_mb, self.clean_trimmed, self.clean_denied, self.clean_label
        ));
        lines.push(format!(
            "controls-keys|section={KEYS_SECTION}|open={HOTKEY_OPEN_LABEL}|open_hint={HOTKEY_OPEN_HINT}|play={HOTKEY_PLAY_LABEL}|play_hint={HOTKEY_PLAY_HINT}|capture={CAPTURE_ROW_LABEL}|capture_hint={CAPTURE_ROW_HINT}|note={KEYS_NOTE}"
        ));
        lines.push(format!("controls-native|note={NATIVE_NOTE}"));
        lines.extend(self.open_external_intents.iter().cloned());
        lines.extend(self.actions.iter().cloned());
        ControlsSnapshot {
            lines,
            tab_label: TAB_LABEL.to_string(),
            brightness_label: BRIGHTNESS_LABEL.to_string(),
            brightness_value,
            brightness_supported: self.brightness_supported,
            brightness_disabled: !self.brightness_supported,
            volume_label: VOLUME_LABEL.to_string(),
            volume_value,
            tiles,
            mute_label: "Mute".to_string(),
            cpu_text: cpu_text(self.cpu_percent),
            ram_text: ram_label(self.ram_used_mb, self.ram_total_mb),
            clean_ram_label: self.clean_label.clone(),
            hint: PANEL_HINT.to_string(),
            hotkey_open: self.fixture.open_combo.clone(),
            hotkey_play: self.fixture.play_combo.clone(),
            hotkey_capture: self.fixture.capture_combo.clone(),
            hotkey_results: self.hotkey_results.clone(),
            media_last: self.media_last.clone(),
            clean_last: self.clean_last.clone(),
            stats_last: self.stats_last.clone(),
            open_external_intents: self.open_external_intents.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Real Win32 adapter seam (interactive shell only; never used by the gates)
// ---------------------------------------------------------------------------
//
// These functions are the honest capability boundary described in ADR-0005.
// They call Win32 directly and report failures; they never write AppState.
// The deterministic gates above inject fixture results instead, so no test
// can accidentally depend on an OS permission, a real monitor or a real
// process list.

#[allow(dead_code)]
mod win32 {
    #[derive(Clone, Copy)]
    #[repr(C)]
    pub struct PhysicalMonitor {
        pub handle: isize,
        pub description: [u16; 128],
    }

    #[repr(C)]
    pub struct MemoryStatusEx {
        pub dw_length: u32,
        pub dw_memory_load: u32,
        pub ull_total_phys: u64,
        pub ull_avail_phys: u64,
        pub ull_total_page_file: u64,
        pub ull_avail_page_file: u64,
        pub ull_total_virtual: u64,
        pub ull_avail_virtual: u64,
        pub ull_avail_extended_virtual: u64,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        pub fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        pub fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
        pub fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        pub fn GetDesktopWindow() -> isize;
    }

    #[link(name = "dxva2")]
    extern "system" {
        pub fn GetNumberOfPhysicalMonitorsFromHMONITOR(h_monitor: isize, count: *mut u32) -> i32;
        pub fn GetPhysicalMonitorsFromHMONITOR(
            h_monitor: isize,
            size: u32,
            array: *mut PhysicalMonitor,
        ) -> i32;
        pub fn GetMonitorBrightness(
            h_monitor: isize,
            min: *mut u32,
            current: *mut u32,
            max: *mut u32,
        ) -> i32;
        pub fn SetMonitorBrightness(h_monitor: isize, value: u32) -> i32;
        pub fn DestroyPhysicalMonitors(size: u32, array: *mut PhysicalMonitor) -> i32;
    }

    #[repr(C)]
    pub struct ProcessMemoryCountersEx {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_page_file_usage: usize,
        pub quota_page_file_usage: usize,
        pub private_usage: usize,
    }

    #[link(name = "psapi")]
    extern "system" {
        pub fn EnumProcesses(pids: *mut u32, cb: u32, needed: *mut u32) -> i32;
        pub fn EmptyWorkingSet(h_process: isize) -> i32;
        pub fn GetProcessMemoryInfo(
            h_process: isize,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn CloseHandle(handle: isize) -> i32;
        pub fn GetCurrentProcess() -> isize;
    }
}

/// Real `RegisterHotKey` seam. `false` is an honest failure (conflict,
/// reserved combo, or wrong thread with no message loop).
#[allow(dead_code)]
pub fn register_global_hotkey(hwnd: isize, id: i32, combo: &str) -> bool {
    let Some((mods, vk)) = hotkey_to_win32(combo) else { return false };
    // MOD_NOREPEAT (0x4) is a flag in the modifiers mask on modern Windows.
    unsafe { win32::RegisterHotKey(hwnd, id, mods | 0x4, vk) != 0 }
}

#[allow(dead_code)]
pub fn unregister_global_hotkey(hwnd: isize, id: i32) {
    unsafe { win32::UnregisterHotKey(hwnd, id) };
}

/// Real media-key seam. `steps` is bounded exactly like `volumeStep()`.
#[allow(dead_code)]
pub fn send_media_key(vk: u8, steps: u32) {
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    unsafe {
        for _ in 0..steps.min(50) {
            win32::keybd_event(vk, 0, 0, 0);
            win32::keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

pub const VK_VOLUME_UP: u8 = 0xaf;
pub const VK_VOLUME_DOWN: u8 = 0xae;
pub const VK_VOLUME_MUTE: u8 = 0xad;

/// Real DDC/CI brightness query. `None` means the monitor does not support
/// DDC/CI (or the call failed); no brightness value is invented.
#[allow(dead_code)]
pub fn brightness_range_win32() -> Option<(i32, i32, i32)> {
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    unsafe {
        let h_monitor = win32::MonitorFromWindow(win32::GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY);
        if h_monitor == 0 {
            return None;
        }
        let mut count = 0u32;
        if win32::GetNumberOfPhysicalMonitorsFromHMONITOR(h_monitor, &mut count) == 0 || count == 0 {
            return None;
        }
        let mut monitors = vec![
            win32::PhysicalMonitor { handle: 0, description: [0; 128] };
            count as usize
        ];
        if win32::GetPhysicalMonitorsFromHMONITOR(h_monitor, count, monitors.as_mut_ptr()) == 0 {
            return None;
        }
        let handle = monitors[0].handle;
        let mut min = 0u32;
        let mut current = 0u32;
        let mut max = 0u32;
        let ok = win32::GetMonitorBrightness(handle, &mut min, &mut current, &mut max) != 0;
        win32::DestroyPhysicalMonitors(count, monitors.as_mut_ptr());
        if ok {
            Some((min as i32, current as i32, max as i32))
        } else {
            None
        }
    }
}

/// Real DDC/CI brightness write. Returns false honestly when unsupported.
#[allow(dead_code)]
pub fn set_brightness_win32(percent: i32) -> bool {
    let Some((min, current, max)) = brightness_range_win32() else {
        return false;
    };
    let _ = current;
    let span = (max - min).max(1);
    let raw = min + ((percent.clamp(0, 100) as f64 / 100.0) * span as f64).round() as i32;
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    unsafe {
        let h_monitor = win32::MonitorFromWindow(win32::GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY);
        if h_monitor == 0 {
            return false;
        }
        let mut count = 0u32;
        if win32::GetNumberOfPhysicalMonitorsFromHMONITOR(h_monitor, &mut count) == 0 || count == 0 {
            return false;
        }
        let mut monitors = vec![
            win32::PhysicalMonitor { handle: 0, description: [0; 128] };
            count as usize
        ];
        if win32::GetPhysicalMonitorsFromHMONITOR(h_monitor, count, monitors.as_mut_ptr()) == 0 {
            return false;
        }
        let ok = win32::SetMonitorBrightness(monitors[0].handle, raw as u32) != 0;
        win32::DestroyPhysicalMonitors(count, monitors.as_mut_ptr());
        ok
    }
}

/// Real memory readout. `(0, 0)` is honest "unavailable", never a fake total.
#[allow(dead_code)]
pub fn memory_status_win32() -> (u64, u64) {
    unsafe {
        let mut status = win32::MemoryStatusEx {
            dw_length: std::mem::size_of::<win32::MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        if win32::GlobalMemoryStatusEx(&mut status) == 0 {
            return (0, 0);
        }
        let total = (status.ull_total_phys / 1_048_576) as u64;
        let used = ((status.ull_total_phys.saturating_sub(status.ull_avail_phys)) / 1_048_576) as u64;
        (used, total)
    }
}

/// Real Clean RAM seam: trims every accessible working set, ours excluded.
/// `freed_mb` is `max(0, before - after)` - never a fabricated claim.
#[allow(dead_code)]
pub fn clean_ram_win32() -> (bool, i64, i64, i64) {
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    let (before_used, before_total) = memory_status_win32();
    unsafe {
        let mut pids = vec![0u32; 4096];
        let mut needed = 0u32;
        if win32::EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed) == 0 {
            return (false, 0, 0, 0);
        }
        let count = ((needed / 4) as usize).min(pids.len());
        let mut trimmed = 0i64;
        let mut denied = 0i64;
        for pid in pids.iter().take(count) {
            let pid = *pid;
            if pid == 0 || pid <= 4 {
                continue;
            }
            let handle = win32::OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION, 0, pid);
            if handle == 0 {
                denied += 1;
                continue;
            }
            if win32::EmptyWorkingSet(handle) != 0 {
                trimmed += 1;
            } else {
                denied += 1;
            }
            win32::CloseHandle(handle);
        }
        let (after_used, after_total) = memory_status_win32();
        let _ = (before_total, after_total);
        let freed = if after_used < before_used {
            (before_used - after_used) as i64
        } else {
            0
        };
        (true, freed, trimmed, denied)
    }
}

/// Read-only working-set size of THIS process in MiB. `0` is honest
/// "unavailable", never an invented measurement.
#[allow(dead_code)]
pub fn process_working_set_win32() -> u64 {
    unsafe {
        let mut counters = win32::ProcessMemoryCountersEx {
            cb: std::mem::size_of::<win32::ProcessMemoryCountersEx>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_page_file_usage: 0,
            quota_page_file_usage: 0,
            private_usage: 0,
        };
        let ok = win32::GetProcessMemoryInfo(
            win32::GetCurrentProcess(),
            &mut counters,
            counters.cb,
        ) != 0;
        if ok { (counters.working_set_size / 1_048_576) as u64 } else { 0 }
    }
}

/// Bounded, self-only Clean RAM probe for `--diagnose-os` (issue #27).
///
/// Unlike `clean_ram_win32`, this trims ONLY the diagnostic process via
/// `EmptyWorkingSet(GetCurrentProcess())`. It is explicit, reversible (Windows
/// pages trimmed pages back in on demand) and touches no other process. The
/// returned tuple is `(api_succeeded, before_mib, after_mib)`; no freed-byte
/// claim is inferred from a system-wide reading.
#[allow(dead_code)]
pub fn clean_ram_self_probe() -> (bool, u64, u64) {
    let before = process_working_set_win32();
    unsafe {
        let ok = win32::EmptyWorkingSet(win32::GetCurrentProcess()) != 0;
        (ok, before, process_working_set_win32())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_working_tree_default_strings() {
        let s = ControlsState::default().snapshot();
        assert_eq!(s.tab_label, "Controls");
        assert_eq!(s.brightness_label, "Brightness");
        assert_eq!(s.brightness_value, "50");
        assert_eq!(s.volume_label, "Volume");
        assert_eq!(s.volume_value, "50");
        assert_eq!(
            s.tiles,
            vec![
                ("Wi-Fi".to_string(), "ms-settings:network-wifi".to_string()),
                ("Bluetooth".to_string(), "ms-settings:bluetooth".to_string()),
                ("Night light".to_string(), "ms-settings:nightlight".to_string()),
                ("Focus".to_string(), "ms-settings:quiethours".to_string()),
                ("Mute".to_string(), String::new()),
            ]
        );
        assert_eq!(s.cpu_text, "-");
        assert_eq!(s.ram_text, "-");
        assert_eq!(s.clean_ram_label, "Clear RAM");
        assert_eq!(
            s.hint,
            "Brightness lewat DDC/CI monitor. Volume memakai langkah tombol media, jadi posisinya perkiraan."
        );
        assert!(s.brightness_disabled, "brightness must stay honestly unsupported by default");
        assert!(s.lines.iter().any(|l| l.contains("Contoh: Ctrl+Alt+N")));
        assert!(s.lines.iter().any(|l| l.contains("Tekan Enter setelah mengetik")));
    }

    #[test]
    fn hotkey_mapping_is_exact_and_unsupported_is_honest() {
        assert_eq!(hotkey_to_win32("Ctrl+Alt+N"), Some((0x3, 0x4e)));
        assert_eq!(hotkey_to_win32("Ctrl+Alt+P"), Some((0x3, 0x50)));
        assert_eq!(hotkey_to_win32("Ctrl+Shift+S"), Some((0x6, 0x53)));
        assert_eq!(hotkey_to_win32("ctrl+shift+m"), Some((0x6, 0x4d)));
        assert_eq!(hotkey_to_win32("Ctrl+F13"), None);
    }

    #[test]
    fn hotkey_fires_only_when_registered() {
        let mut s = ControlsState::default();
        s.apply(ControlsIntent::HotkeyFire(HotkeyKey::Open));
        assert_eq!(s.snapshot().hotkey_results["open"], "fired");
        let fixture = ControlsFixture {
            open_binding: HotkeyBindingFixture { registration: "conflict".into() },
            ..ControlsFixture::default()
        };
        let mut conflicted = ControlsState::from_fixture(&fixture);
        conflicted.apply(ControlsIntent::HotkeyFire(HotkeyKey::Open));
        assert!(conflicted.snapshot().hotkey_results["open"].contains("already taken"));
    }

    #[test]
    fn media_keys_use_relative_steps_and_mute_never_fakes_a_value() {
        let mut s = ControlsState::default();
        s.apply(ControlsIntent::VolumeUp(2));
        assert_eq!(s.snapshot().volume_value, "54");
        s.apply(ControlsIntent::VolumeDown(1));
        assert_eq!(s.snapshot().volume_value, "52");
        s.apply(ControlsIntent::Mute);
        assert_eq!(s.snapshot().volume_value, "52");
        assert!(s.snapshot().media_last.contains("vk=0xad"));
        assert!(s.snapshot().lines.iter().all(|l| !l.contains("real_keystroke=true")));
    }

    #[test]
    fn brightness_unsupported_never_invents_a_value() {
        let mut s = ControlsState::default();
        s.apply(ControlsIntent::BrightnessSet(80));
        assert_eq!(s.snapshot().brightness_value, "50");
        assert!(s.snapshot().lines.iter().any(|l| l.contains("unsupported: monitor has no DDC/CI")));

        let fixture = ControlsFixture {
            brightness: BrightnessFixture { supported: true, current: 60, min: 0, max: 100 },
            ..ControlsFixture::default()
        };
        let mut supported = ControlsState::from_fixture(&fixture);
        supported.apply(ControlsIntent::BrightnessRead);
        assert_eq!(supported.snapshot().brightness_value, "60");
        assert!(!supported.snapshot().brightness_disabled);
        supported.apply(ControlsIntent::BrightnessSet(80));
        assert_eq!(supported.snapshot().brightness_value, "80");
    }

    #[test]
    fn clean_ram_reports_actual_bytes_or_reverts_honestly() {
        let fixture = ControlsFixture {
            clean_ram: CleanRamFixture { ok: true, freed_mb: 42, trimmed: 5, denied: 2 },
            ..ControlsFixture::default()
        };
        let mut s = ControlsState::from_fixture(&fixture);
        s.apply(ControlsIntent::CleanRam);
        assert_eq!(s.snapshot().clean_ram_label, "42 MB freed");
        assert!(s.snapshot().clean_last.contains("freed_mb=42"));

        let mut failed = ControlsState::default();
        failed.apply(ControlsIntent::CleanRam);
        assert_eq!(failed.snapshot().clean_ram_label, "Clear RAM");
        assert!(failed.snapshot().clean_last.contains("outcome=failed|freed_mb=0"));
    }

    #[test]
    fn stats_and_settings_tiles_are_intent_only() {
        let fixture = ControlsFixture {
            cpu_percent: 42,
            ram_used_mb: 8397,
            ram_total_mb: 16384,
            ..ControlsFixture::default()
        };
        let mut s = ControlsState::from_fixture(&fixture);
        s.apply(ControlsIntent::StatsRefresh);
        assert_eq!(s.snapshot().cpu_text, "42%");
        assert_eq!(s.snapshot().ram_text, "8.2/16 GB");
        s.apply(ControlsIntent::SettingsTile("ms-settings:bluetooth".into()));
        assert!(s.snapshot().open_external_intents[0].contains("shell_execute=false"));
        s.apply(ControlsIntent::SettingsTile("file:///C:/secret".into()));
        assert!(s.snapshot().open_external_intents[1].contains("rejected"));
    }

    #[test]
    fn intent_round_trip_covers_every_control() {
        let tokens = [
            "HotkeyFire(open)", "HotkeyFire(play_pause)", "HotkeyFire(capture)",
            "VolumeUp(2)", "VolumeDown(4)", "Mute", "BrightnessRead",
            "BrightnessSet(80)", "CleanRam", "SettingsTile(ms-settings:network-wifi)",
            "StatsRefresh",
        ];
        for token in tokens {
            let parsed = ControlsIntent::parse(token).unwrap_or_else(|| panic!("{token} must parse"));
            assert_eq!(parsed.label(), token, "label must be deterministic for {token}");
        }
        assert_eq!(ControlsIntent::parse("nonsense"), None);
    }

    #[test]
    fn pure_string_helpers_are_exact() {
        assert_eq!(ram_label(0, 0), "-");
        assert_eq!(ram_label(512, 2048), "0.5/2 GB");
        assert_eq!(ram_label(600, 1000), "600/1000 MB");
        assert_eq!(cpu_text(-1), "-");
        assert_eq!(cpu_text(37), "37%");
        assert_eq!(clean_button_text(true, 0), "0 MB freed");
        assert_eq!(clean_button_text(false, 999), "Clear RAM");
        assert_eq!(volume_after(99, true, 4), 100);
        assert_eq!(volume_after(1, false, 4), 0);
        assert_eq!(brightness_percent(50, 0, 100), 50);
    }
}
