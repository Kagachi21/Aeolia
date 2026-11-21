//! Pill content fidelity for the native runtime (issue #16).
//!
//! This module reproduces the *content and behavior* of the working-tree
//! Pill (`src/renderer/renderer.ts`, `src/main/{power,media,extras,micMute,
//! camToggle,captureSessions}.ts`) from pure inputs and fixture-backed
//! adapters. It never reads the OS, the clock, the network or a real
//! microphone/camera: every state value arrives through `AppState` from a
//! deterministic fixture, so the Golden Matrix and `--self-test` stay
//! repeatable (ADR-0004/ADR-0005).
//!
//! Content parity, not pixel parity (ADR-0002/ADR-0004): exact user-visible
//! strings and exact state outcomes are asserted; no screenshot is compared.
//! The Pill stays non-click-through and egui stays skipped (ADR-0007).

use crate::settings::CoreSettings;
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Battery — src/renderer/renderer.ts:806-821, src/main/power.ts
// ---------------------------------------------------------------------------

/// Fixture-backed adapter input for `window.island.onRobotState`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatteryInput {
    /// 255 / >100 means "no battery" (SYSTEM_POWER_STATUS BatteryLifePercent).
    pub percent: i64,
    pub charging: bool,
}

impl Default for BatteryInput {
    fn default() -> Self {
        Self { percent: 255, charging: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatteryView {
    /// `AC` when percent > 100, otherwise `<percent>%`.
    pub text: String,
    /// `ok | low | full`, from the same branch as `root.dataset.battery`.
    pub expression: &'static str,
}

/// Exact working-tree wording and expression, computed from fixture input.
pub fn battery_view(input: BatteryInput) -> BatteryView {
    let text = if input.percent > 100 {
        "AC".to_string()
    } else {
        format!("{}%", input.percent)
    };
    // renderer.ts:813-818 — charging rescues a low (<10%) battery to "ok".
    let expression = if input.percent > 100 {
        "ok"
    } else if input.percent < 10 {
        if input.charging { "ok" } else { "low" }
    } else if input.percent >= 95 {
        "full"
    } else {
        "ok"
    };
    BatteryView { text, expression }
}

// ---------------------------------------------------------------------------
// Companion (cat/robot) — src/renderer/renderer.ts:101-154,684-771
// ---------------------------------------------------------------------------

/// Seven palette entries, mirroring `EYE_PALETTE` in renderer.ts:101.
pub const EYE_PALETTE: [&str; 7] = [
    "#46e0dc", "#6ea8ff", "#b48cff", "#ff8fc7", "#e9c46a", "#ff9c6b", "#ffffff",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompanionInput {
    pub idle: bool,
    /// Pointer dx applied only when `robotEyeMovement == "cursor"`.
    pub eye_dx: i32,
}

impl Default for CompanionInput {
    fn default() -> Self {
        Self { idle: true, eye_dx: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompanionView {
    /// Greeting is armed on every launch when `catGreeting` is on. The saved
    /// `greetingSeen` flag is written but never suppresses it (renderer.ts:738-748).
    pub greeting: bool,
    /// `center` during the 1.5 s greeting, `right` once settled.
    pub cat_pos: &'static str,
    /// `left | right | none`; `catIdleCenter` is deliberately ignored.
    pub cat_rail: &'static str,
    pub accessory: String,
    /// Index into `EYE_PALETTE`, or -1 for an unknown colour.
    pub eye_palette_index: i32,
    pub eye_movement: String,
    pub eye_dx: i32,
    pub idle: bool,
    /// `robotIdleOnly && !idle` (renderer.ts:807).
    pub hidden: bool,
    pub battery_expressions: bool,
    pub battery_expression: &'static str,
    pub holds_items: bool,
    pub greeting_ms: i64,
}

pub fn companion_view(
    input: CompanionInput,
    core: &CoreSettings,
    greeting_active: bool,
    battery_expression: &'static str,
    cat_shown: bool,
    cat_rail: &'static str,
) -> CompanionView {
    CompanionView {
        greeting: greeting_active,
        cat_pos: if greeting_active { "center" } else { "right" },
        cat_rail: if !cat_shown { "none" } else { cat_rail },
        accessory: core.robotAccessory.clone(),
        eye_palette_index: EYE_PALETTE
            .iter()
            .position(|c| *c == core.robotEyeColor)
            .map_or(-1, |i| i as i32),
        eye_movement: core.robotEyeMovement.clone(),
        eye_dx: if core.robotEyeMovement == "cursor" { input.eye_dx } else { 0 },
        idle: input.idle,
        hidden: core.robotIdleOnly && !input.idle,
        battery_expressions: core.robotBatteryExpressions,
        battery_expression,
        holds_items: core.robotHoldsItems,
        greeting_ms: 1500,
    }
}

// ---------------------------------------------------------------------------
// Media marquee — src/renderer/renderer.ts:314-332, src/main/media.ts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct MediaInput {
    pub title: String,
    pub playing: bool,
    /// Fixture-supplied `mediaTrack.scrollWidth` before duplication.
    pub track_width: i64,
    /// Fixture-supplied `mediaText.clientWidth`.
    pub viewport_width: i64,
    /// Fixture-supplied `mediaTrack.scrollWidth` after duplication.
    pub duplicated_width: i64,
}

impl Default for MediaInput {
    fn default() -> Self {
        Self {
            title: String::new(),
            playing: false,
            track_width: 0,
            viewport_width: 0,
            duplicated_width: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaView {
    pub playing: bool,
    pub base_title: String,
    /// What `#mediaTrack` actually paints: plain title, or the doubled unit.
    pub track_text: String,
    /// Duplicated only when `scrollWidth > clientWidth + 1` (renderer.ts:325).
    pub duplicated: bool,
    /// `short | medium | long`, from `half > 420 / half > 190`.
    pub speed: &'static str,
    pub scroll: bool,
    pub fallback_title: String,
    pub fallback_sub: String,
    /// Always false in the native build: no SMTC adapter exists (honest gap).
    pub smtc_available: bool,
    pub source_note: &'static str,
}

pub fn media_view(input: &MediaInput) -> MediaView {
    let fallback = MediaView {
        playing: false,
        base_title: String::new(),
        track_text: String::new(),
        duplicated: false,
        speed: "short",
        scroll: false,
        fallback_title: "Tidak ada lagu".to_string(),
        fallback_sub: "Putar musik di pemutar mana pun".to_string(),
        smtc_available: false,
        source_note: "SMTC not available in native build; media is window-title fixture only",
    };
    if !input.playing || input.title.is_empty() {
        return fallback;
    }
    // renderer.ts:325: duplicate only on real overflow, never speculatively.
    let duplicated = input.track_width > input.viewport_width + 1;
    let (track_text, speed, scroll) = if duplicated {
        let unit = format!("{}   ·   ", input.title);
        let text = format!("{}{}", unit, unit);
        let half = input.duplicated_width / 2;
        let speed = if half > 420 { "long" } else if half > 190 { "medium" } else { "short" };
        (text, speed, true)
    } else {
        (input.title.clone(), "short", false)
    };
    MediaView {
        playing: true,
        base_title: input.title.clone(),
        track_text,
        duplicated,
        speed,
        scroll,
        ..fallback
    }
}

// ---------------------------------------------------------------------------
// Mic / Cam capsules — renderer.ts:364-504, micMute.ts, camToggle.ts
// ---------------------------------------------------------------------------

pub const MIC_LABEL: &str = "Mic";
pub const MIC_TITLE_TO_MUTE: &str = "Bisukan mikrofon";
pub const MIC_TITLE_TO_UNMUTE: &str = "Buka bisukan mikrofon";
pub const MIC_FAIL_HINT: &str = "Mikrofon tidak bisa dikontrol · cek izin aplikasi";
pub const MIC_COM_HINT: &str = "Core Audio menolak akses ke mikrofon (COM error)";
pub const MIC_UNKNOWN_HINT: &str = "State mikrofon tidak bisa dibaca";
pub const CAM_LABEL: &str = "Cam";
pub const CAM_TITLE: &str = "Kamera meeting";
pub const CAM_FALLBACK_HINT: &str = "Kamera dikontrol di aplikasi rapat (best effort)";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MicPhase {
    Off,
    /// 1.4 s joining animation on the rising meeting edge.
    Joining,
    On,
}

impl MicPhase {
    pub fn label(self) -> &'static str {
        match self {
            MicPhase::Off => "off",
            MicPhase::Joining => "joining",
            MicPhase::On => "on",
        }
    }
}

/// Adapter-style mic input. `None` is the honest "Core Audio refused" value,
/// injected exactly like `setMuteExecutor` in micMute.ts; it is never painted
/// as a definite mute state (renderer.ts:388-393).
#[derive(Clone, Debug, PartialEq)]
pub struct MicInput {
    pub muted: Option<bool>,
    pub error_hint: Option<String>,
}

impl Default for MicInput {
    fn default() -> Self {
        Self { muted: Some(false), error_hint: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MicView {
    pub label: &'static str,
    pub visible: bool,
    pub phase: &'static str,
    pub muted: Option<bool>,
    pub muted_dataset: &'static str,
    pub aria_pressed: &'static str,
    pub title: String,
    pub hint: String,
    pub join_ms: i64,
    pub poll_ms: i64,
}

pub fn mic_view(input: &MicInput, phase: MicPhase, visible: bool) -> MicView {
    let (muted_dataset, aria_pressed) = match input.muted {
        Some(true) => ("true", "true"),
        Some(false) => ("false", "false"),
        None => ("unknown", "mixed"),
    };
    let hint = match input.muted {
        None => input.error_hint.clone().unwrap_or_else(|| MIC_UNKNOWN_HINT.to_string()),
        Some(_) => String::new(),
    };
    // renderer.ts:439-441 — the title flips on the NEW state after a toggle.
    let title = match input.muted {
        None => MIC_FAIL_HINT.to_string(),
        Some(true) => MIC_TITLE_TO_UNMUTE.to_string(),
        Some(false) => MIC_TITLE_TO_MUTE.to_string(),
    };
    MicView {
        label: MIC_LABEL,
        visible,
        phase: phase.label(),
        muted: input.muted,
        muted_dataset,
        aria_pressed,
        title,
        hint,
        join_ms: 1400,
        poll_ms: 6000,
    }
}

/// Adapter-style camera input. The decision code follows camToggle.ts, but
/// the Native build has NO camera state source, so `cam_view` always reports
/// `unverified` and `enabled = null` — it never claims a verified camera.
#[derive(Clone, Debug, PartialEq)]
pub struct CamInput {
    pub app: String,
    /// `unverified-shortcut | need-focus | no-shortcut | unknown-app`.
    pub code: &'static str,
    pub hint: String,
}

impl Default for CamInput {
    fn default() -> Self {
        Self {
            app: String::new(),
            code: "unknown-app",
            hint: CAM_FALLBACK_HINT.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CamView {
    pub label: &'static str,
    pub title: &'static str,
    /// Always `unverified` in the native build (no real state source).
    pub state: &'static str,
    pub verified: bool,
    /// Always `None`: camera state was not read from Windows.
    pub enabled: Option<bool>,
    pub code: &'static str,
    pub hint: String,
    pub source_note: &'static str,
}

pub fn cam_view(input: &CamInput) -> CamView {
    CamView {
        label: CAM_LABEL,
        title: CAM_TITLE,
        state: "unverified",
        verified: false,
        enabled: None,
        code: input.code,
        hint: if input.hint.is_empty() { CAM_FALLBACK_HINT.to_string() } else { input.hint.clone() },
        source_note: "Camera state not available in native build; shortcut/privacy adapters are fixtures",
    }
}

// ---------------------------------------------------------------------------
// Meeting detection + chat grace — src/main/extras.ts:24-150
// ---------------------------------------------------------------------------

pub const CHAT_CAPTURE_GRACE_MS: i64 = 15_000;

#[derive(Clone, Debug, PartialEq)]
pub struct WindowTitleFixture {
    pub process: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeetingInput {
    pub titles: Vec<WindowTitleFixture>,
    pub captures: Vec<String>,
    pub foreground_process: String,
    pub foreground_title: String,
    pub previous_app: String,
    pub grace_until_ms: i64,
    pub now_ms: i64,
    pub corroborated: bool,
}

impl Default for MeetingInput {
    fn default() -> Self {
        Self {
            titles: Vec::new(),
            captures: Vec::new(),
            foreground_process: String::new(),
            foreground_title: String::new(),
            previous_app: String::new(),
            grace_until_ms: 0,
            now_ms: 0,
            corroborated: false,
        }
    }
}

const MEETING_APP_MARKERS: [&str; 10] = [
    "zoom", "msteams", "teams", "skype", "webex", "google meet", "meet.google",
    "facetime", "jitsi", "bluejeans",
];
const CALL_PHRASES: [&str; 12] = [
    "voice call", "video call", "voice chat", "video chat", "incoming call",
    "outgoing call", "ringing", "in call", "panggilan", "voice connected",
    "huddle", "meet.google",
];
const CAPTURE_MEETING_PROCESSES: [&str; 8] = [
    "zoom", "msteams", "teams", "skype", "webex", "jitsi", "bluejeans", "facetime",
];
const CHAT_CAPTURE_PROCESSES: [&str; 4] = ["discord", "slack", "whatsapp", "telegram"];
const BROWSER_PROCESSES: [&str; 5] = ["chrome", "msedge", "firefox", "opera", "brave"];
const SYSTEM_AUDIO_PROCESSES: [&str; 24] = [
    "audiodg", "svchost", "dllhost", "runtimebroker", "shellexperiencehost",
    "searchhost", "startmenuexperiencehost", "systemsettings", "explorer", "dwm",
    "csrss", "winlogon", "conhost", "fontdrvhost", "powershell", "pwsh", "cmd",
    "system", "securityhealthservice", "backgroundtaskhost", "aeolia",
    "aeolia island", "aeoliaisland", "electron",
];

fn norm(value: &str) -> String {
    value.to_lowercase().replace('-', " ")
}

fn basename(value: &str) -> String {
    value.trim().to_lowercase().trim_end_matches(".exe").to_string()
}

/// Pure equivalent of `matchesCall` in extras.ts:50.
pub fn matches_call(label: &str) -> bool {
    let text = norm(label);
    MEETING_APP_MARKERS.iter().any(|m| text.contains(m))
        || CALL_PHRASES.iter().any(|p| text.contains(p))
}

fn ignored(label: &str, ignore_apps: &[String]) -> bool {
    let low = label.to_lowercase();
    ignore_apps.iter().any(|e| !e.trim().is_empty() && low.contains(&e.trim().to_lowercase()))
}

/// Pure equivalent of `selectMeetingApp` in extras.ts:75-109.
pub fn select_meeting_app(
    input: &MeetingInput,
    meeting_auto: bool,
    ignore_apps: &[String],
) -> String {
    if !meeting_auto {
        return String::new();
    }
    for w in &input.titles {
        let label = format!("{} {}", w.process, w.title);
        if matches_call(&label) && !ignored(&w.process, ignore_apps) && !ignored(&w.title, ignore_apps) {
            let p = basename(&w.process);
            return if p.is_empty() { w.title.chars().take(30).collect() } else { p };
        }
    }
    let fg_process = basename(&input.foreground_process);
    let fg_title = norm(&input.foreground_title);
    for raw in &input.captures {
        let name = basename(raw);
        if name.is_empty() || SYSTEM_AUDIO_PROCESSES.contains(&name.as_str()) {
            continue;
        }
        if BROWSER_PROCESSES.contains(&name.as_str()) {
            continue;
        }
        let conferencing = CAPTURE_MEETING_PROCESSES.contains(&name.as_str());
        let chat = CHAT_CAPTURE_PROCESSES.contains(&name.as_str());
        if !conferencing && !chat {
            continue;
        }
        if chat && fg_process != name && !matches_call(&fg_title) {
            // A background Discord/Slack capture is not proof of a call.
            continue;
        }
        if ignored(&name, ignore_apps) {
            continue;
        }
        return name;
    }
    String::new()
}

/// Pure equivalent of `meetingWithChatGrace` in extras.ts:129-146.
pub fn meeting_with_chat_grace(
    found: &str,
    captures: &[String],
    previous_app: &str,
    grace_until: i64,
    now: i64,
    corroborated: bool,
) -> (String, i64) {
    let chat: Vec<String> = captures.iter().map(|c| basename(c))
        .filter(|n| CHAT_CAPTURE_PROCESSES.contains(&n.as_str()))
        .collect();
    let until = if !chat.is_empty() && corroborated { now + CHAT_CAPTURE_GRACE_MS } else { grace_until };
    if !found.is_empty() {
        return (found.to_string(), until);
    }
    let previous = basename(previous_app);
    if !previous.is_empty() && now < until && chat.contains(&previous) {
        return (previous_app.to_string(), until);
    }
    (String::new(), until)
}

// ---------------------------------------------------------------------------
// Token order and the immutable Pill view
// ---------------------------------------------------------------------------

pub const BAR_TOKENS: [&str; 5] = ["clock", "cat", "battery", "media", "mic"];

#[derive(Clone, Debug, PartialEq)]
pub struct PillSnapshot {
    pub island_content: String,
    pub bar_order: Vec<String>,
    /// Visible tokens in the SAVED bar-order rank (hidden tokens keep rank).
    pub tokens: Vec<String>,
    pub clock_shown: bool,
    pub cat_shown: bool,
    pub battery_shown: bool,
    pub media_shown: bool,
    pub mic_shown: bool,
    pub battery: BatteryView,
    pub companion: CompanionView,
    pub media: MediaView,
    pub mic: MicView,
    pub cam: CamView,
    pub meeting_app: String,
    pub meeting_active: bool,
    pub state_note: &'static str,
}

impl PillSnapshot {
    /// Compact, printable state used by --self-test and the Golden Matrix
    /// `pill_sequence` assertion. It is content evidence, not a pixel gate.
    pub fn marks(&self) -> String {
        format!(
            "cat={}|mic={}|meeting={}|battery={}|tokens={}",
            self.companion.cat_pos,
            self.mic.phase,
            self.meeting_app,
            self.battery.text,
            self.tokens.join(","),
        )
    }

    pub fn content_line(&self) -> String {
        let meeting = if self.meeting_app.is_empty() { "-" } else { &self.meeting_app };
        format!(
            "content={} bar=[{}] tokens=[{}] battery={}/{} greeting={} cat={}/{} mic={}/{} cam={} media={}/{} meeting={}",
            self.island_content,
            self.bar_order.join(">"),
            self.tokens.join(">"),
            self.battery.text,
            self.battery.expression,
            self.companion.greeting,
            self.companion.cat_pos,
            self.companion.cat_rail,
            self.mic.phase,
            self.mic.muted_dataset,
            self.cam.state,
            self.media.speed,
            if self.media.duplicated { "dup" } else { "plain" },
            meeting,
        )
    }
}

/// Mutable, fixture-backed Pill state. It is owned by the canonical AppState;
/// every mutation goes through `AppState::apply` (ADR-0005).
#[derive(Clone, Debug)]
pub struct PillContentState {
    pub battery: BatteryInput,
    pub companion: CompanionInput,
    pub media: MediaInput,
    pub mic: MicInput,
    pub cam: CamInput,
    pub meeting: MeetingInput,
    pub greeting_active: bool,
    pub mic_phase: MicPhase,
}

impl Default for PillContentState {
    fn default() -> Self {
        Self::fixture()
    }
}

impl PillContentState {
    /// Deterministic starting point: greeting armed as on a fresh launch,
    /// no meeting, mic capsule off (the working-tree default).
    pub fn fixture() -> Self {
        Self {
            battery: BatteryInput::default(),
            companion: CompanionInput::default(),
            media: MediaInput::default(),
            mic: MicInput::default(),
            cam: CamInput::default(),
            meeting: MeetingInput::default(),
            greeting_active: true,
            mic_phase: MicPhase::Off,
        }
    }

    /// Greeting is armed on EVERY launch; `greetingSeen` is deliberately not
    /// consulted (renderer.ts:742-748).
    pub fn arm_greeting(&mut self, core: &CoreSettings) {
        self.greeting_active = core.catGreeting;
    }

    pub fn end_greeting(&mut self) {
        self.greeting_active = false;
    }

    pub fn mic_join_end(&mut self) {
        if self.mic_phase == MicPhase::Joining {
            self.mic_phase = MicPhase::On;
        }
    }

    /// Adapter read: `mic.state` already holds the result injected by the
    /// fixture (mirrors `micMuteState()`), so a poll is an honest no-op here.
    pub fn mic_poll(&mut self) {}

    /// Adapter toggle: read then flip; an unknown read stays unknown.
    pub fn mic_toggle(&mut self) {
        self.mic.muted = self.mic.muted.map(|m| !m);
    }

    pub fn meeting_app(&self, core: &CoreSettings) -> String {
        let found = select_meeting_app(
            &self.meeting,
            core.meetingAuto,
            &core.meetingIgnoreApps,
        );
        meeting_with_chat_grace(
            &found,
            &self.meeting.captures,
            &self.meeting.previous_app,
            self.meeting.grace_until_ms,
            self.meeting.now_ms,
            self.meeting.corroborated,
        ).0
    }

    /// Rising edge arms the 1.4 s `joining` look; falling edge hides the
    /// capsule. The real mute state is only read through `mic.muted`.
    pub fn meeting_edge(&mut self, core: &CoreSettings) {
        let active = !self.meeting_app(core).is_empty();
        if active && self.mic_phase == MicPhase::Off {
            self.mic_phase = MicPhase::Joining;
            self.meeting.previous_app = self.meeting_app(core);
        } else if !active {
            self.mic_phase = MicPhase::Off;
        }
    }

    /// A deterministic meeting poll: re-evaluate the fixture and store the
    /// grace outcome for the next tick.
    pub fn meeting_tick(&mut self, core: &CoreSettings) {
        let found = select_meeting_app(
            &self.meeting,
            core.meetingAuto,
            &core.meetingIgnoreApps,
        );
        let (app, until) = meeting_with_chat_grace(
            &found,
            &self.meeting.captures,
            &self.meeting.previous_app,
            self.meeting.grace_until_ms,
            self.meeting.now_ms,
            self.meeting.corroborated,
        );
        self.meeting.previous_app = app.clone();
        self.meeting.grace_until_ms = until;
        self.meeting_edge(core);
    }

    /// Build the immutable Pill view. `pill_visible` is false while Expanded
    /// so the mic/cam capsules disappear exactly as `updateMeetingMic` does.
    pub fn snapshot(&self, core: &CoreSettings, pill_visible: bool) -> PillSnapshot {
        let battery = battery_view(self.battery);
        let media = media_view(&self.media);
        let meeting_app = self.meeting_app(core);
        let meeting_active = !meeting_app.is_empty();

        let shown = |t: &str| -> bool {
            match t {
                "clock" => core.islandContent != "robot-only",
                // renderer.ts:119 — cat hidden in clock-battery mode;
                // renderer.ts:807 — robotIdleOnly hides it while not idle.
                "cat" => core.islandContent != "clock-battery"
                    && !(core.robotIdleOnly && !self.companion.idle),
                "battery" => core.islandContent == "clock-battery" && !media.playing,
                "media" => media.playing,
                "mic" => self.mic_phase != MicPhase::Off,
                _ => false,
            }
        };
        // Rank follows the SAVED permutation, hidden tokens keep their rank.
        let ordered: Vec<String> = {
            let mut out: Vec<String> = Vec::new();
            let defaults: Vec<String> = BAR_TOKENS.iter().map(|s| s.to_string()).collect();
            for token in core.barOrder.iter().chain(defaults.iter()) {
                if shown(token) && !out.contains(token) {
                    out.push(token.clone());
                }
            }
            out
        };
        let cat_shown = shown("cat");
        let cat_first = ordered.first().map(String::as_str) == Some("cat");
        // renderer.ts:146 — media takes the left rail; otherwise the cat sits
        // left only when it is the first visible item. catIdleCenter is ignored.
        let cat_rail = if !cat_shown {
            "none"
        } else if media.playing {
            "left"
        } else if cat_first {
            "left"
        } else {
            "right"
        };

        let companion = companion_view(
            self.companion,
            core,
            self.greeting_active,
            battery.expression,
            cat_shown,
            cat_rail,
        );
        let mic_visible = meeting_active
            && core.meetingMicButton
            && pill_visible
            && self.mic_phase != MicPhase::Off;
        let mic = mic_view(&self.mic, self.mic_phase, mic_visible);
        let cam = cam_view(&self.cam);

        PillSnapshot {
            island_content: core.islandContent.clone(),
            bar_order: core.barOrder.clone(),
            clock_shown: shown("clock"),
            cat_shown,
            battery_shown: shown("battery"),
            media_shown: shown("media"),
            mic_shown: mic_visible,
            tokens: ordered,
            battery,
            companion,
            media,
            mic,
            cam,
            meeting_app,
            meeting_active,
            state_note: "Pill content is fixture-backed; OS integrations remain honest stubs",
        }
    }
}

// ---------------------------------------------------------------------------
// Fixture adapters — deterministic inputs for the Golden Matrix and self-test
// ---------------------------------------------------------------------------

/// All Pill content inputs, deserialized from the Golden Matrix fixture.
/// Every field defaults to the honest `PillContentState::fixture()` value, so
/// adding this block is backward compatible: the 27 original rows are unchanged.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct PillFixture {
    pub battery: BatteryFixture,
    pub companion: CompanionFixture,
    pub media: MediaFixture,
    pub mic: MicFixture,
    pub cam: CamFixture,
    pub meeting: MeetingFixture,
}

impl Default for PillFixture {
    fn default() -> Self {
        Self {
            battery: BatteryFixture::default(),
            companion: CompanionFixture::default(),
            media: MediaFixture::default(),
            mic: MicFixture::default(),
            cam: CamFixture::default(),
            meeting: MeetingFixture::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct BatteryFixture {
    /// 255 / >100 is Windows' "no battery" sentinel.
    pub percent: i64,
    pub charging: bool,
}

impl Default for BatteryFixture {
    fn default() -> Self {
        Self { percent: 255, charging: true }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct CompanionFixture {
    pub idle: bool,
    pub eye_dx: i32,
}

impl Default for CompanionFixture {
    fn default() -> Self {
        Self { idle: true, eye_dx: 0 }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MediaFixture {
    pub title: String,
    pub playing: bool,
    pub track_width: i64,
    pub viewport_width: i64,
    pub duplicated_width: i64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct MicFixture {
    /// Missing -> `Some(false)` (working-tree default); explicit JSON `null`
    /// -> `None` (honest "Core Audio refused" / unverified state).
    pub muted: Option<bool>,
    pub error_hint: Option<String>,
}

impl Default for MicFixture {
    fn default() -> Self {
        Self { muted: Some(false), error_hint: None }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CamFixture {
    pub app: String,
    /// `unverified-shortcut | need-focus | no-shortcut | unknown-app`.
    pub code: String,
    pub hint: String,
}

/// `CamInput.code` is `&'static str`; map a fixture string onto the four
/// working-tree decision codes so no untrusted string becomes a 'static value.
fn cam_code(code: &str) -> &'static str {
    match code {
        "unverified-shortcut" => "unverified-shortcut",
        "need-focus" => "need-focus",
        "no-shortcut" => "no-shortcut",
        _ => "unknown-app",
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MeetingTitleFixture {
    pub process: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MeetingFixture {
    pub titles: Vec<MeetingTitleFixture>,
    pub captures: Vec<String>,
    pub foreground_process: String,
    pub foreground_title: String,
    pub previous_app: String,
    pub grace_until_ms: i64,
    pub now_ms: i64,
    pub corroborated: bool,
}

impl PillContentState {
    /// Inject fixture inputs, then re-arm the greeting and re-evaluate the
    /// meeting rising edge against the new signals (a fresh-launch equivalent).
    /// Called ONLY by `AppState`, keeping ADR-0005's single-mutator rule.
    pub fn apply_fixture(&mut self, fixture: &PillFixture, core: &CoreSettings) {
        self.battery = BatteryInput {
            percent: fixture.battery.percent,
            charging: fixture.battery.charging,
        };
        self.companion = CompanionInput {
            idle: fixture.companion.idle,
            eye_dx: fixture.companion.eye_dx,
        };
        self.media = MediaInput {
            title: fixture.media.title.clone(),
            playing: fixture.media.playing,
            track_width: fixture.media.track_width,
            viewport_width: fixture.media.viewport_width,
            duplicated_width: fixture.media.duplicated_width,
        };
        self.mic = MicInput {
            muted: fixture.mic.muted,
            error_hint: fixture.mic.error_hint.clone(),
        };
        self.cam = CamInput {
            app: fixture.cam.app.clone(),
            code: cam_code(&fixture.cam.code),
            hint: fixture.cam.hint.clone(),
        };
        self.meeting = MeetingInput {
            titles: fixture.meeting.titles.iter()
                .map(|t| WindowTitleFixture { process: t.process.clone(), title: t.title.clone() })
                .collect(),
            captures: fixture.meeting.captures.clone(),
            foreground_process: fixture.meeting.foreground_process.clone(),
            foreground_title: fixture.meeting.foreground_title.clone(),
            previous_app: fixture.meeting.previous_app.clone(),
            grace_until_ms: fixture.meeting.grace_until_ms,
            now_ms: fixture.meeting.now_ms,
            corroborated: fixture.meeting.corroborated,
        };
        self.arm_greeting(core);
        self.meeting_edge(core);
    }
}

// ---------------------------------------------------------------------------
// Deterministic unit proofs (no OS, no wall-clock)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> CoreSettings {
        CoreSettings::default().clamped()
    }

    #[test]
    fn battery_text_and_expression_follow_working_tree_exactly() {
        assert_eq!(battery_view(BatteryInput { percent: 255, charging: true }).text, "AC");
        assert_eq!(battery_view(BatteryInput { percent: 255, charging: true }).expression, "ok");
        assert_eq!(battery_view(BatteryInput { percent: 8, charging: false }).text, "8%");
        assert_eq!(battery_view(BatteryInput { percent: 8, charging: false }).expression, "low");
        assert_eq!(battery_view(BatteryInput { percent: 8, charging: true }).expression, "ok");
        assert_eq!(battery_view(BatteryInput { percent: 96, charging: false }).expression, "full");
        assert_eq!(battery_view(BatteryInput { percent: 47, charging: false }).expression, "ok");
        assert_eq!(battery_view(BatteryInput { percent: 100, charging: false }).text, "100%");
    }

    #[test]
    fn greeting_is_armed_each_launch_and_ignores_greeting_seen_and_cat_idle_center() {
        let c = core();
        let mut pill = PillContentState::fixture();
        pill.arm_greeting(&c);
        let snap = pill.snapshot(&c, true);
        assert!(snap.companion.greeting);
        assert_eq!(snap.companion.cat_pos, "center");
        assert_eq!(snap.companion.greeting_ms, 1500);
        pill.end_greeting();
        let settled = pill.snapshot(&c, true);
        assert!(!settled.companion.greeting);
        assert_eq!(settled.companion.cat_pos, "right");
        // A second launch re-arms the greeting.
        pill.arm_greeting(&c);
        assert!(pill.snapshot(&c, true).companion.greeting);
    }

    #[test]
    fn companion_accessory_eye_movement_and_hidden_follow_settings() {
        let mut c = core();
        c.robotAccessory = "headphones".to_string();
        c.robotEyeMovement = "cursor".to_string();
        c.robotEyeColor = "#b48cff".to_string();
        let mut pill = PillContentState::fixture();
        pill.companion.idle = false;
        pill.companion.eye_dx = 12;
        let v = pill.snapshot(&c, true).companion;
        assert_eq!(v.accessory, "headphones");
        assert_eq!(v.eye_movement, "cursor");
        assert_eq!(v.eye_palette_index, 2);
        assert_eq!(v.eye_dx, 12);
        assert!(!v.hidden);
        c.robotIdleOnly = true;
        assert!(pill.snapshot(&c, true).companion.hidden);
    }

    #[test]
    fn media_deduplicates_only_on_overflow_and_never_fabricates_smtc() {
        let mut pill = PillContentState::fixture();
        pill.media = MediaInput {
            title: "Lagu Panjang - Artis".to_string(),
            playing: true,
            track_width: 500,
            viewport_width: 120,
            duplicated_width: 1000,
        };
        let v = pill.snapshot(&core(), true).media;
        assert!(v.duplicated);
        assert_eq!(v.speed, "long");
        assert_eq!(v.track_text, "Lagu Panjang - Artis   ·   Lagu Panjang - Artis   ·   ");
        assert!(!v.smtc_available);
        pill.media.track_width = 100;
        pill.media.duplicated_width = 200;
        let short = pill.snapshot(&core(), true).media;
        assert!(!short.duplicated);
        assert_eq!(short.track_text, "Lagu Panjang - Artis");
        pill.media.playing = false;
        let idle = pill.snapshot(&core(), true).media;
        assert_eq!(idle.track_text, "");
        assert_eq!(idle.fallback_title, "Tidak ada lagu");
        assert_eq!(idle.fallback_sub, "Putar musik di pemutar mana pun");
    }

    #[test]
    fn island_content_modes_and_bar_order_select_visible_tokens() {
        let mut c = core();
        let pill = PillContentState::fixture();
        c.islandContent = "clock-battery".to_string();
        let v = pill.snapshot(&c, true);
        assert_eq!(v.tokens, vec!["clock", "battery"]);
        assert_eq!(v.companion.cat_rail, "none");

        c.islandContent = "clock-robot".to_string();
        let v = pill.snapshot(&c, true);
        assert_eq!(v.tokens, vec!["clock", "cat"]);
        assert_eq!(v.companion.cat_rail, "right");

        c.islandContent = "robot-only".to_string();
        let v = pill.snapshot(&c, true);
        assert_eq!(v.tokens, vec!["cat"]);

        c.islandContent = "clock-robot".to_string();
        c.barOrder = vec!["cat".into(), "clock".into(), "battery".into(), "media".into(), "mic".into()];
        let v = pill.snapshot(&c, true);
        assert_eq!(v.tokens, vec!["cat", "clock"]);
        assert_eq!(v.companion.cat_rail, "left");
    }

    #[test]
    fn mic_and_cam_capsules_reflect_adapter_state_honestly() {
        let c = core();
        let mut pill = PillContentState::fixture();
        pill.meeting.titles = vec![WindowTitleFixture {
            process: "zoom".into(), title: "Zoom Meeting".into(),
        }];
        pill.meeting_edge(&c);
        let rising = pill.snapshot(&c, true);
        assert!(rising.meeting_active);
        assert_eq!(rising.mic.phase, "joining");
        assert!(rising.mic.visible);
        assert_eq!(rising.mic.title, MIC_TITLE_TO_MUTE);

        pill.mic_join_end();
        pill.mic.muted = Some(true);
        let muted = pill.snapshot(&c, true).mic;
        assert_eq!(muted.phase, "on");
        assert_eq!(muted.title, MIC_TITLE_TO_UNMUTE);
        assert_eq!(muted.muted_dataset, "true");
        assert_eq!(muted.aria_pressed, "true");

        pill.mic.muted = None;
        pill.mic.error_hint = Some(MIC_COM_HINT.to_string());
        let unknown = pill.snapshot(&c, true).mic;
        assert_eq!(unknown.muted_dataset, "unknown");
        assert_eq!(unknown.aria_pressed, "mixed");
        assert_eq!(unknown.hint, MIC_COM_HINT);

        let cam = pill.snapshot(&c, true).cam;
        assert_eq!(cam.state, "unverified");
        assert!(!cam.verified);
        assert_eq!(cam.enabled, None);

        assert!(!pill.snapshot(&c, false).mic.visible);
        pill.meeting.titles.clear();
        pill.meeting_edge(&c);
        assert_eq!(pill.snapshot(&c, true).mic.phase, "off");
    }

    #[test]
    fn meeting_detection_ignores_bare_meeting_words_and_chat_without_call_title() {
        let bare = MeetingInput {
            titles: vec![WindowTitleFixture { process: "chrome".into(), title: "rapat mingguan".into() }],
            ..MeetingInput::default()
        };
        assert!(select_meeting_app(&bare, true, &[]).is_empty());
        let explicit = MeetingInput {
            titles: vec![WindowTitleFixture { process: "chrome".into(), title: "Google Meet - Voice call".into() }],
            ..MeetingInput::default()
        };
        assert_eq!(select_meeting_app(&explicit, true, &[]), "chrome");
        let bg_chat = MeetingInput {
            captures: vec!["discord".into()],
            foreground_process: "explorer".into(),
            ..MeetingInput::default()
        };
        assert!(select_meeting_app(&bg_chat, true, &[]).is_empty());
    }

    #[test]
    fn chat_grace_holds_within_15s_and_expires_after() {
        let captures = vec!["discord".to_string()];
        // A corroborated chat capture REFRESHES the window from `now`
        // (extras.ts:135-136): the returned deadline is now + 15 s.
        let held = meeting_with_chat_grace("", &captures, "discord", 20_000, 10_000, true);
        assert_eq!(held.0, "discord");
        assert_eq!(held.1, 10_000 + CHAT_CAPTURE_GRACE_MS);
        // Once corroboration stops, the previously stored deadline governs:
        // within it the previous app is still held...
        let within = meeting_with_chat_grace("", &captures, "discord", 25_000, 10_000, false);
        assert_eq!(within.0, "discord");
        // ...and after it the meeting state is honestly dropped.
        let expired = meeting_with_chat_grace("", &captures, "discord", 20_000, 25_000, false);
        assert_eq!(expired.0, "");
        // No corroboration and no stored deadline never holds.
        let no_corroboration = meeting_with_chat_grace("", &captures, "discord", 0, 10_000, false);
        assert_eq!(no_corroboration.0, "");
    }
}
