//! Canonical `AppState` for the native runtime (issues #11/#12/#13, ADR-0005).
//!
//! One process owns one `AppState`. It is the only module that mutates island
//! state, settings, geometry inputs and the clock. Renderers receive an
//! immutable `FrameSnapshot` and never own canonical state; the render host
//! holds only GPU resources plus its own immutable size. In Expanded Mode the
//! egui UI reports interaction intents back here; it never writes state.

use crate::capture::{CaptureContentState, CaptureEnv, CaptureFixture, CaptureIntent, CaptureSnapshot};
use crate::clock::{self, ClockSnapshot};
use crate::controls::{ControlsFixture, ControlsIntent, ControlsSnapshot, ControlsState};
use crate::extras::{ExtrasFixture, ExtrasIntent, ExtrasSnapshot, ExtrasState};
use crate::geometry::{
    logical_to_physical, GeometrySettings, LogicalRect, MonitorRect, PhysicalRect,
};
use crate::media::{MediaContentState, MediaFixture, MediaIntent, MediaSnapshot};
use crate::notifications::{NotificationFixture, NotificationState, NoticeIntent};
use crate::panels::{self, PanelId, TodayContent};
use crate::pill_content::{PillContentState, PillFixture, PillSnapshot};
use crate::settings::{self, CoreSettings, SettingIntent, SettingsPage, SettingsSnapshot};
use crate::utility::{UtilityContentState, UtilityFixture, UtilityIntent, UtilitySnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandMode {
    Pill,
    Expanded,
}

impl IslandMode {
    pub fn label(self) -> &'static str {
        match self {
            IslandMode::Pill => "Pill",
            IslandMode::Expanded => "Expanded Mode",
        }
    }

    /// Working-tree contract (`src/main/main.ts:356-368`,
    /// `src-tauri/src/events.rs:100-106`, ADR-0007): click-through is gated on
    /// the `mini` state only, so Pill and Expanded receive mouse events and the
    /// Pill body is the click-to-open target. Mini/notch behavior is out of
    /// scope, so no implemented mode is click-through.
    pub fn click_through(self) -> bool {
        false
    }

    /// egui is mounted ONLY in Expanded Mode (ADR-0005). Pill does not feed it
    /// input or draw it, regardless of click-through.
    pub fn egui_input(self) -> bool {
        matches!(self, IslandMode::Expanded)
    }
}

/// How Expanded Mode was opened. The hotkey variant is a clearly marked stub
/// for a later OS-integration ticket; click and hover timer are real Win32
/// paths wired in `shell.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenSource {
    Click,
    HoverTimer,
    HotkeyStub,
}

impl OpenSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::HoverTimer => "hover-timer",
            Self::HotkeyStub => "hotkey-stub",
        }
    }
}

/// Deterministic Pill content transitions (issue #16). Every value comes from
/// a fixture-backed adapter owned by AppState; no intent claims real OS state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PillIntent {
    /// Fresh launch: re-arm the greeting on every launch. `greetingSeen` is
    /// deliberately never consulted (working-tree renderer.ts:742-748).
    Launch,
    /// End the 1.5 s greeting window; the cat settles on the right rail.
    GreetingEnd,
    /// The 1.4 s `joining` capsule animation elapsed -> `on`.
    MicJoinEnd,
    /// A 6 s Core-Audio poll read the injected adapter state.
    MicPoll,
    /// Toggle the mic through the fixture adapter (read, flip, return new).
    MicToggle,
    /// Press the camera capsule. The native build records the decision but
    /// cannot verify camera state, so it stays `unverified`.
    CamToggle,
    /// Re-evaluate meeting detection and chat grace from the fixture signals.
    MeetingTick,
}

impl PillIntent {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "Launch" => Some(Self::Launch),
            "GreetingEnd" => Some(Self::GreetingEnd),
            "MicJoinEnd" => Some(Self::MicJoinEnd),
            "MicPoll" => Some(Self::MicPoll),
            "MicToggle" => Some(Self::MicToggle),
            "CamToggle" => Some(Self::CamToggle),
            "MeetingTick" => Some(Self::MeetingTick),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Launch => "Launch",
            Self::GreetingEnd => "GreetingEnd",
            Self::MicJoinEnd => "MicJoinEnd",
            Self::MicPoll => "MicPoll",
            Self::MicToggle => "MicToggle",
            Self::CamToggle => "CamToggle",
            Self::MeetingTick => "MeetingTick",
        }
    }
}

/// The only interaction vocabulary the canonical state accepts. egui and the
/// Win32 shell report intents; `AppState::apply` is the sole mutator.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Open(OpenSource),
    Close,
    SelectTab(PanelId),
    /// Pill content transition (issue #16).
    Pill(PillIntent),
    /// Settings is a pure view: it emits these intents and never writes
    /// canonical state. `AppState::apply` is the only mutator (ADR-0005).
    Setting(SettingIntent),
    /// Notification banner/queue/open/reply/hint transition (issue #17).
    Notice(NoticeIntent),
    /// Media / lyrics / colors / adhan transition (issue #18).
    Media(MediaIntent),
    /// Utility panels A transition (issue #19). Web/Shelf/Clipboard/Timer/
    /// Reminders/Water only report intents; this is the sole mutation path.
    Utility(UtilityIntent),
    /// Capture pipeline transition (issue #20). Full/area/window/record/
    /// folder/glass only report intents; this is the sole mutation path.
    Capture(CaptureIntent),
    /// Controls panel and OS capability transition (issue #21). Hotkeys,
    /// media keys, DDC/CI brightness, Clean RAM and stats only report
    /// intents/results; this is the sole mutation path.
    Controls(ControlsIntent),
    /// External extras transition (issue #22). Weather/iCal refresh ticks,
    /// Downloads observations and resume offers only report recorded
    /// request/parse results; this is the sole mutation path.
    Extras(ExtrasIntent),
}

impl Intent {
    /// Parse the deterministic intents used by `--self-test` and the Golden
    /// Matrix fixture. Kept deliberately small and machine-readable.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "Open" | "Open(click)" => Some(Self::Open(OpenSource::Click)),
            "Open(hover)" => Some(Self::Open(OpenSource::HoverTimer)),
            "Open(hotkey)" => Some(Self::Open(OpenSource::HotkeyStub)),
            "Close" | "Escape" => Some(Self::Close),
            _ => value
                .strip_prefix("SelectTab(")
                .and_then(|rest| rest.strip_suffix(')'))
                .map(|token| Self::SelectTab(PanelId::parse(token)))
                .or_else(|| PillIntent::parse(value).map(Self::Pill))
                .or_else(|| SettingIntent::parse(value).map(Self::Setting))
                .or_else(|| NoticeIntent::parse(value).map(Self::Notice))
                .or_else(|| MediaIntent::parse(value).map(Self::Media))
                .or_else(|| UtilityIntent::parse(value).map(Self::Utility))
                .or_else(|| CaptureIntent::parse(value).map(Self::Capture))
                .or_else(|| ControlsIntent::parse(value).map(Self::Controls))
                .or_else(|| ExtrasIntent::parse(value).map(Self::Extras)),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Open(source) => format!("Open({})", source.label()),
            Self::Close => "Close".to_string(),
            Self::SelectTab(id) => format!("SelectTab({})", id.token()),
            Self::Pill(intent) => intent.token().to_string(),
            Self::Setting(intent) => intent.label(),
            Self::Notice(intent) => intent.label(),
            Self::Media(intent) => intent.label(),
            Self::Utility(intent) => intent.label(),
            Self::Capture(intent) => intent.label(),
            Self::Controls(intent) => intent.label(),
            Self::Extras(intent) => intent.label(),
        }
    }
}

/// Minimal Win32 → egui input events. The shell queues them; the render host
/// converts them to `egui::Event`s only while Expanded Mode is active.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent {
    PointerMoved { x: f32, y: f32 },
    PointerButton { pressed: bool, x: f32, y: f32 },
    KeyEscape,
}

/// Immutable Expanded Mode view handed to the egui renderer and probes.
#[derive(Clone, Debug)]
pub struct ExpandedSnapshot {
    pub active_tab: PanelId,
    pub persisted_last_tab: PanelId,
    pub open_source: OpenSource,
    pub visible_tabs: Vec<PanelId>,
    pub today: TodayContent,
    /// Exact Music panel strings from the same fixture-backed media state the
    /// Pill marquee consumes (issue #18). No live media session is claimed.
    pub music: crate::media::MusicPanelContent,
    /// Exact Sholat panel strings from the deterministic prayer fixture.
    pub sholat: crate::media::SholatPanelContent,
    pub active_status: &'static str,
    pub active_stub: String,
    pub measured_content_height: i64,
}

/// Where the clock reading comes from. Live mode is the production path;
/// fixed fixtures make the self-test and Golden Matrix deterministic.
#[derive(Clone, Debug)]
pub enum ClockSource {
    Live,
    Fixed(Vec<ClockSnapshot>),
}

/// Immutable notification view handed to the render host and probes
/// (issue #17). `lines` is the exact, ordered fingerprint the Golden Matrix
/// compares; the typed fields are convenience views for the self-test.
#[derive(Clone, Debug)]
pub struct NotificationSnapshot {
    pub lines: Vec<String>,
    pub banner_active: bool,
    pub banner_title: String,
    pub banner_body: String,
    pub banner_tone: String,
    pub banner_remaining_ms: u64,
    pub banner_shown: Vec<String>,
    pub banner_context: String,
    pub banner_mini_awake: bool,
    pub hint_visible: bool,
    pub hint_text: String,
    pub hint_remaining_ms: u64,
    pub hint_dismissals: usize,
    pub service_visible: bool,
    pub service_tone: String,
    pub service_text: String,
    pub notice_count_text: String,
    pub notice_titles: Vec<String>,
    pub launch_target: String,
    pub launch_via: String,
    pub launch_focused: bool,
    pub launch_code: String,
    pub reply_hint: String,
    pub toast_emitted: usize,
    pub toast_polls: usize,
    pub held_during_meeting: bool,
    /// Pill width while the banner is active (`BANNER_EXTRA` widened).
    pub widened_pill_width: u32,
}

impl NotificationSnapshot {
    /// Compact one-line state for `FrameSnapshot::state_line()`.
    pub fn summary(&self) -> String {
        format!(
            "banner={}/{} hint={} service={} notices={} focused={} held={}",
            if self.banner_active { "on" } else { "off" },
            if self.banner_title.is_empty() { "-" } else { &self.banner_title },
            if self.hint_visible { "on" } else { "off" },
            if self.service_visible { "on" } else { "off" },
            self.notice_count_text.trim_end_matches(" notices"),
            self.launch_focused,
            self.held_during_meeting
        )
    }
}

/// Immutable per-frame view handed to the render host and probes.
#[derive(Clone, Debug)]
pub struct FrameSnapshot {
    pub frame: u32,
    pub mode: IslandMode,
    #[allow(dead_code)]
    pub clock: ClockSnapshot,
    pub clock_text: String,
    pub date_text: String,
    pub monitor: MonitorRect,
    pub dpi_scale: f64,
    pub logical_rect: LogicalRect,
    pub physical_rect: PhysicalRect,
    /// `None` in Pill: egui has nothing to draw and receives no input.
    pub expanded: Option<ExpandedSnapshot>,
    /// Immutable Settings view. `open` is false on ordinary island frames.
    pub settings: SettingsSnapshot,
    /// Immutable Pill content view (issue #16). Present on every frame; the
    /// renderer never owns or mutates it.
    pub pill: PillSnapshot,
    /// Immutable notification view (issue #17). Present on every frame; the
    /// renderer never owns or mutates it.
    pub notifications: NotificationSnapshot,
    /// Immutable media/lyrics/colors/adhan view (issue #18). Present on every
    /// frame; adapters supply fixture results only, never canonical state.
    pub media: MediaSnapshot,
    /// Immutable utility panels A view (issue #19). Present on every frame;
    /// Web/Shelf/Clipboard/Timer/Reminders/Water never own canonical state.
    pub utility: UtilitySnapshot,
    /// Immutable capture pipeline view (issue #20). Present on every frame;
    /// no adapter ever fabricates a screenshot, permission or video encoder.
    pub capture: CaptureSnapshot,
    /// Immutable Controls panel view (issue #21). Present on every frame;
    /// adapters supply fixture results only and never fabricate brightness
    /// support, a hotkey registration, media keystrokes or freed bytes.
    pub controls: Box<ControlsSnapshot>,
    /// Immutable external extras view (issue #22). Present on every frame;
    /// adapters supply recorded weather/iCal/download/resume results only and
    /// never fabricate a live response, a real file, an OS notice or a device
    /// lock event.
    pub extras: Box<ExtrasSnapshot>,
}

impl FrameSnapshot {
    pub fn state_line(&self) -> String {
        let base = format!(
            "frame={:<2} mode={:<13} click_through={:<5} egui_input={:<5} egui_render={} \
             settings={} page={} clock={} date={} pill={} notice={} media={}/{} adhan={} utility={} capture={} controls={} extras={}",
            self.frame,
            self.mode.label(),
            self.mode.click_through(),
            self.mode.egui_input(),
            if self.mode.egui_input() { "MOUNTED" } else { "SKIPPED" },
            if self.settings.open { "OPEN" } else { "closed" },
            self.settings.active_page.token(),
            self.clock_text,
            self.date_text,
            self.pill.content_line(),
            self.notifications.summary(),
            if self.media.media_playing { "playing" } else { "idle" },
            if self.media.media_title.is_empty() { "-" } else { &self.media.media_title },
            self.media.adhan_outcome,
            self.utility.summary(),
            self.capture.summary(),
            self.controls.summary(),
            self.extras.summary(),
        );
        match &self.expanded {
            Some(e) => format!(
                "{} tab={} last_tab={} open={} status={} height={}",
                base,
                e.active_tab.token(),
                e.persisted_last_tab.token(),
                e.open_source.label(),
                e.active_status,
                e.measured_content_height,
            ),
            None => base,
        }
    }

    pub fn geometry_line(&self) -> String {
        format!(
            "logical=({},{}) {}x{} dpi={:.2} physical=({},{}) {}x{} monitor=({},{}) {}x{}",
            self.logical_rect.x,
            self.logical_rect.y,
            self.logical_rect.width,
            self.logical_rect.height,
            self.dpi_scale,
            self.physical_rect.x,
            self.physical_rect.y,
            self.physical_rect.width,
            self.physical_rect.height,
            self.monitor.x,
            self.monitor.y,
            self.monitor.width,
            self.monitor.height,
        )
    }
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub mode: IslandMode,
    pub frame: u32,
    /// Canonical persisted settings. The Settings surface never writes this;
    /// only `AppState::apply` does. Geometry inputs are derived from it.
    pub core: CoreSettings,
    /// Settings surface route. Opens from Expanded Mode via a deterministic
    /// intent; never a separate process or web runtime.
    pub settings_open: bool,
    pub settings_page: SettingsPage,
    pub monitor: MonitorRect,
    pub dpi_scale: f64,
    pub clock: ClockSnapshot,
    clock_source: ClockSource,
    /// Current panel in Expanded Mode. Persists across close/open so it can
    /// be restored, mirroring the working-tree `lastTab` contract.
    pub active_tab: PanelId,
    pub persisted_last_tab: PanelId,
    pub last_open_source: OpenSource,
    /// Fixture-backed task count. No live task data is fabricated.
    pub task_count: usize,
    /// Fixture-backed Pill content: battery, companion, media, mic/cam,
    /// meeting and token order. AppState is its only mutator (ADR-0005).
    pub pill: PillContentState,
    /// Fixture-backed notification content: banner queue, toast adapter,
    /// focus intents, hint strip and service bar (issue #17). AppState is its
    /// only mutator, so no renderer can fabricate an OS permission or focus.
    pub notifications: NotificationState,
    /// Working-tree default `prayerCity` (`src/main/settings.ts`), used by the
    /// Today city caption. No live weather data is read.
    pub city: &'static str,
    /// Fixture-backed media / lyrics / colors / adhan state (issue #18). One
    /// canonical owner; adapters only supply fixture events and results.
    pub media: MediaContentState,
    /// Fixture-backed utility panels A state (issue #19). AppState is its only
    /// mutator; no OS clipboard/file/network/notification capability is used.
    pub utility: UtilityContentState,
    /// Fixture/live-backed capture state (issue #20). AppState is its only
    /// mutator; adapters supply pixels or honest failures, never fabricated
    /// permissions, screenshots or video.
    pub capture: CaptureContentState,
    /// Fixture-backed Controls panel state (issue #21). AppState is its only
    /// mutator; OS adapters supply results/intents, never canonical state.
    pub controls: Box<ControlsState>,
    /// Fixture-backed external extras state (issue #22). AppState is its only
    /// mutator; response/filenames/durations are recorded adapter results.
    pub extras: ExtrasState,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: IslandMode::Pill,
            frame: 0,
            core: CoreSettings::default().clamped(),
            settings_open: false,
            settings_page: SettingsPage::General,
            monitor: MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            dpi_scale: 1.0,
            clock: clock::now(),
            clock_source: ClockSource::Live,
            active_tab: PanelId::Web,
            persisted_last_tab: PanelId::Web,
            last_open_source: OpenSource::Click,
            task_count: 0,
            pill: PillContentState::fixture(),
            notifications: NotificationState::default(),
            city: "Jakarta",
            media: MediaContentState::default(),
            utility: UtilityContentState::default(),
            capture: CaptureContentState::default(),
            controls: Box::new(ControlsState::default()),
            extras: ExtrasState::default(),
        }
    }
}

impl AppState {
    /// Build a deterministic state for the self-test / Golden Matrix probe.
    pub fn with_fixture(
        settings: GeometrySettings,
        monitor: MonitorRect,
        dpi_scale: f64,
        fixtures: Vec<ClockSnapshot>,
    ) -> Self {
        let clock = fixtures.first().copied().unwrap_or_else(clock::now);
        let core = CoreSettings::from_geometry(settings).clamped();
        // A fresh fixture starts like a fresh launch: greeting armed, meeting
        // edge evaluated against the fixture signals.
        let mut pill = PillContentState::fixture();
        pill.arm_greeting(&core);
        pill.meeting_edge(&core);
        Self {
            mode: IslandMode::Pill,
            frame: 0,
            core,
            settings_open: false,
            settings_page: SettingsPage::General,
            monitor,
            dpi_scale,
            clock,
            clock_source: ClockSource::Fixed(fixtures),
            pill,
            ..Self::default()
        }
    }

    /// The only place that mutates canonical island state.
    pub fn advance(&mut self) {
        self.frame += 1;
        self.clock = match &self.clock_source {
            ClockSource::Live => clock::now(),
            ClockSource::Fixed(fixtures) if fixtures.is_empty() => clock::now(),
            ClockSource::Fixed(fixtures) => {
                fixtures[(self.frame as usize - 1) % fixtures.len()]
            }
        };
    }

    /// Apply one interaction intent. This is the deterministic state-transition
    /// hook the self-test, Golden Matrix, egui UI and Win32 shell all use.
    pub fn apply(&mut self, intent: Intent) {
        match intent {
            Intent::Open(source) => {
                self.mode = IslandMode::Expanded;
                self.last_open_source = source;
                // Restore lastTab on open (`src/renderer/renderer.ts:1349`).
                self.active_tab = self.persisted_last_tab;
            }
            Intent::Close => {
                self.mode = IslandMode::Pill;
                // active_tab and persisted_last_tab deliberately survive close.
            }
            Intent::SelectTab(id) => {
                if self.mode == IslandMode::Expanded {
                    self.active_tab = id;
                    // Only real tabs are persisted; pinned grid/Settings are
                    // not (`activate()`: `TABS.includes(target)`). The Settings
                    // tile routes to OpenSettings instead (see below).
                    if !id.is_pinned() {
                        self.persisted_last_tab = id;
                    }
                }
            }
            Intent::Pill(intent) => match intent {
                PillIntent::Launch => self.pill.arm_greeting(&self.core),
                PillIntent::GreetingEnd => self.pill.end_greeting(),
                PillIntent::MicJoinEnd => self.pill.mic_join_end(),
                PillIntent::MicPoll => self.pill.mic_poll(),
                PillIntent::MicToggle => self.pill.mic_toggle(),
                // No camera state source in the native build: a press records
                // the fixture decision but never claims `verified`.
                PillIntent::CamToggle => {}
                PillIntent::MeetingTick => self.pill.meeting_tick(&self.core),
            },
            Intent::Notice(intent) => self.notifications.apply(intent),
            Intent::Media(intent) => self.media.apply(intent, &self.core),
            Intent::Utility(intent) => self.utility.apply(intent),
            Intent::Capture(intent) => {
                let env = CaptureEnv {
                    core: &self.core,
                    monitor: self.monitor,
                    dpi: self.dpi_scale,
                    clock: self.clock,
                };
                self.capture.apply(intent, &env);
            }
            Intent::Controls(intent) => self.controls.apply(intent),
            Intent::Extras(intent) => self.extras.apply(intent),
            Intent::Setting(intent) => match intent {
                SettingIntent::OpenSettings => {
                    // Working-tree gear opens Settings from the Expanded card.
                    // A deterministic direct route also opens the card, so egui
                    // stays mounted and Pill/egui gating (ADR-0007) is intact.
                    self.mode = IslandMode::Expanded;
                    self.settings_open = true;
                    self.settings_page = SettingsPage::General;
                }
                SettingIntent::CloseSettings => {
                    self.settings_open = false;
                }
                SettingIntent::SelectPage(page) => {
                    if self.settings_open {
                        self.settings_page = page;
                    }
                }
                edit => {
                    // The ONLY mutation path for canonical settings. Geometry
                    // keys re-apply immediately through `geometry()`; every
                    // other key updates canonical state honestly (#15).
                    edit.apply_to(&mut self.core);
                }
            },
        }
    }

    /// Immutable geometry inputs derived from canonical settings. Both Pill
    /// and Expanded bounds read this, so a setting edit re-applies bounds on
    /// the very next frame without restarting.
    pub fn geometry(&self) -> GeometrySettings {
        self.core.to_geometry()
    }

    /// Inject deterministic Pill content inputs (Golden Matrix / self-test).
    /// `AppState` remains the sole mutator of canonical Pill state (ADR-0005).
    pub fn load_pill_fixture(&mut self, fixture: &PillFixture) {
        self.pill.apply_fixture(fixture, &self.core);
    }

    /// Inject deterministic notification inputs (Golden Matrix / self-test).
    /// Adapters supply fixture events/results only; canonical state stays here.
    pub fn load_notification_fixture(&mut self, fixture: &NotificationFixture) {
        self.notifications.load_fixture(fixture);
    }

    /// Inject deterministic media/lyrics/colors/adhan inputs (issue #18).
    /// Fixture adapters supply results only; AppState owns canonical state.
    pub fn load_media_fixture(&mut self, fixture: &MediaFixture) {
        self.media.load_fixture(fixture);
    }

    /// Inject deterministic Web/Shelf/Clipboard/Timer/Reminders/Water inputs
    /// (issue #19). Adapters supply fixture results only; no real OS state.
    pub fn load_utility_fixture(&mut self, fixture: &UtilityFixture) {
        self.utility.load_fixture(fixture);
    }

    /// Exact utility fingerprint the Golden Matrix asserts.
    pub fn utility_fingerprint(&self) -> Vec<String> {
        self.snapshot().utility.lines
    }

    /// Inject deterministic capture adapter inputs (issue #20). Adapters
    /// supply results only; AppState remains the sole mutator (ADR-0005).
    pub fn load_capture_fixture(&mut self, fixture: &CaptureFixture) {
        self.capture.load_fixture(fixture);
    }

    /// Exact capture fingerprint the Golden Matrix asserts.
    pub fn capture_fingerprint(&self) -> Vec<String> {
        self.snapshot().capture.lines
    }

    /// Inject deterministic Controls panel / OS adapter results (issue #21).
    /// Adapters only supply fixture results; AppState remains the sole mutator.
    pub fn load_controls_fixture(&mut self, fixture: &ControlsFixture) {
        self.controls.load_fixture(fixture);
    }

    /// Exact Controls fingerprint the Golden Matrix asserts.
    pub fn controls_fingerprint(&self) -> Vec<String> {
        self.snapshot().controls.lines
    }

    /// Inject deterministic external-extras adapter results (issue #22).
    /// Adapters only supply recorded request/parse results; AppState remains
    /// the sole mutator (ADR-0005). No live network, file or device event.
    pub fn load_extras_fixture(&mut self, fixture: &ExtrasFixture) {
        self.extras.load_fixture(fixture);
    }

    /// Exact external-extras fingerprint the Golden Matrix asserts.
    pub fn extras_fingerprint(&self) -> Vec<String> {
        self.extras_snapshot().lines
    }

    /// Full immutable extras view, derived from recorded adapter results plus
    /// canonical settings and the deterministic fixture clock.
    pub fn extras_snapshot(&self) -> ExtrasSnapshot {
        self.extras.snapshot(&self.core, &self.clock)
    }

    /// Exact media fingerprint the Golden Matrix asserts.
    pub fn media_fingerprint(&self) -> Vec<String> {
        self.snapshot().media.lines
    }

    /// Replace canonical settings from persistence. Used at startup/load only.
    pub fn replace_core(&mut self, core: CoreSettings) {
        self.core = core.clamped();
    }

    /// Full immutable notification fingerprint, including the `BANNER_EXTRA`
    /// geometry line. This is the exact value the Golden Matrix asserts.
    pub fn notification_fingerprint(&self) -> Vec<String> {
        self.notification_snapshot().lines
    }

    fn notification_snapshot(&self) -> NotificationSnapshot {
        let n = &self.notifications;
        let banner = &n.banner;
        let active = banner.active.as_ref();
        let hint = &n.hint;
        let service = &n.service;
        let geometry = self.geometry();
        let base = crate::geometry::pill_bounds(&geometry, self.monitor);
        let wide = crate::geometry::pill_bounds_with_banner(
            &geometry,
            self.monitor,
            banner.active.is_some(),
        );
        let mut lines = n.fingerprint();
        lines.push(format!(
            "geometry|pill={}x{}|banner_width={}x{}|extra={}",
            base.width,
            base.height,
            wide.width,
            wide.height,
            crate::geometry::BANNER_EXTRA
        ));
        let (launch_target, launch_via, launch_focused, launch_code) = match n.last_open.as_ref() {
            Some(r) => (
                r.target.clone(),
                r.via.label().to_string(),
                r.focused,
                r.code.to_string(),
            ),
            None => (String::new(), "none".to_string(), false, "none".to_string()),
        };
        NotificationSnapshot {
            lines,
            banner_active: active.is_some(),
            banner_title: active.map(|i| i.title.clone()).unwrap_or_default(),
            banner_body: active.map(|i| i.body.clone()).unwrap_or_default(),
            banner_tone: active.map(|i| i.tone.to_string()).unwrap_or_default(),
            banner_remaining_ms: banner.remaining_ms,
            banner_shown: banner.shown.clone(),
            banner_context: banner.context.to_string(),
            banner_mini_awake: banner.mini_awake,
            hint_visible: hint.visible,
            hint_text: hint.text.clone(),
            hint_remaining_ms: hint.remaining_ms,
            hint_dismissals: hint.dismissals,
            service_visible: service.visible,
            service_tone: service.tone.to_string(),
            service_text: service.text.clone(),
            notice_count_text: n.count_text(),
            notice_titles: n.notices.iter().map(|notice| notice.title.clone()).collect(),
            launch_target,
            launch_via,
            launch_focused,
            launch_code,
            reply_hint: n.last_reply.as_ref().map(|r| r.hint.clone()).unwrap_or_default(),
            toast_emitted: n.adapter.emitted,
            toast_polls: n.adapter.poll_count,
            held_during_meeting: n.held_during_meeting,
            widened_pill_width: wide.width,
        }
    }

    /// Build the immutable Settings view for the renderer / probes.
    pub fn settings_snapshot(&self) -> SettingsSnapshot {
        settings::build_snapshot(self.settings_open, self.settings_page, &self.core, self.monitor)
    }

    /// Current logical rectangle: measured Expanded card or Pill.
    pub fn logical_rect(&self) -> LogicalRect {
        match self.mode {
            IslandMode::Pill => crate::geometry::pill_bounds(&self.geometry(), self.monitor),
            IslandMode::Expanded => {
                let content_height = if self.settings_open {
                    settings::SETTINGS_MEASURED_CONTENT_HEIGHT
                } else {
                    self.active_tab.measured_content_height()
                };
                crate::geometry::expanded_bounds(&self.geometry(), self.monitor, content_height)
            }
        }
    }

    /// Produce an immutable snapshot. Renderers get only this value.
    pub fn snapshot(&self) -> FrameSnapshot {
        let logical_rect = self.logical_rect();
        let physical_rect = logical_to_physical(logical_rect, self.dpi_scale);
        // Prayer times come from the deterministic fixture clock, never the
        // wall clock, so the Sholat panel stays repeatable (ADR-0004).
        let mut media_state = self.media.clone();
        media_state.set_snapshot_clock(self.clock);
        let media = media_state.snapshot(&self.core);
        // External extras (issue #22) are derived from recorded results plus
        // canonical settings; they feed the Today weather/agenda lines.
        let extras = self.extras_snapshot();
        // Pill media marquee consumes the SAME detected media state as the
        // Music panel. Older Pill rows supply no media fixture, so their
        // existing `pill.media` values remain the untouched oracle.
        let mut pill_state = self.pill.clone();
        if let Some(detected) = media_state.detected_title() {
            pill_state.media.title = detected.title.clone();
            pill_state.media.playing = detected.playing;
        }
        let expanded = if self.mode.egui_input() {
            let active = self.active_tab;
            Some(ExpandedSnapshot {
                active_tab: active,
                persisted_last_tab: self.persisted_last_tab,
                open_source: self.last_open_source,
                visible_tabs: panels::DEFAULT_VISIBLE_TABS.to_vec(),
                today: {
                    let mut today = panels::build_today(&self.clock, self.city, self.task_count);
                    today.weather = extras.weather_text.clone();
                    today.next_event = extras.next_event_text.clone();
                    today
                },
                music: media.music.clone(),
                sholat: media.sholat.clone(),
                active_status: active.native_status(),
                active_stub: panels::stub_text(active),
                measured_content_height: active.measured_content_height(),
            })
        } else {
            None
        };
        FrameSnapshot {
            frame: self.frame,
            mode: self.mode,
            clock: self.clock,
            clock_text: clock::format_clock(&self.clock),
            date_text: clock::format_date(&self.clock),
            monitor: self.monitor,
            dpi_scale: self.dpi_scale,
            logical_rect,
            physical_rect,
            expanded,
            settings: self.settings_snapshot(),
            pill: pill_state.snapshot(&self.core, self.mode == IslandMode::Pill),
            notifications: self.notification_snapshot(),
            media,
            utility: self.utility.snapshot(),
            capture: self.capture.snapshot(),
            controls: Box::new(self.controls.snapshot()),
            extras: Box::new(extras),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ClockSnapshot {
        ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }
    }

    fn state() -> AppState {
        AppState::with_fixture(
            GeometrySettings::default(),
            MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            1.0,
            vec![fixture()],
        )
    }

    #[test]
    fn mode_contract_pill_and_expanded_are_not_click_through_and_only_expanded_uses_egui() {
        assert!(!IslandMode::Pill.click_through());
        assert!(!IslandMode::Expanded.click_through());
        assert!(!IslandMode::Pill.egui_input());
        assert!(IslandMode::Expanded.egui_input());
    }

    #[test]
    fn initial_state_is_pill_without_click_through_or_egui_input() {
        let state = state();
        assert_eq!(state.mode, IslandMode::Pill);
        assert!(!state.mode.click_through());
        assert!(!state.mode.egui_input());
        assert_eq!(state.snapshot().clock_text, "09:41");
        assert_eq!(state.snapshot().date_text, "21 Nov");
        assert!(state.snapshot().expanded.is_none());
    }

    #[test]
    fn advance_cycles_fixed_fixtures_and_recomputes_geometry() {
        let second = ClockSnapshot { hour: 23, minute: 59, ..fixture() };
        let mut state = AppState::with_fixture(
            GeometrySettings::default(),
            MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            1.0,
            vec![fixture(), second],
        );
        state.advance();
        assert_eq!(state.frame, 1);
        assert_eq!(state.snapshot().clock_text, "09:41");
        state.advance();
        assert_eq!(state.snapshot().clock_text, "23:59");
        let snap = state.snapshot();
        assert_eq!(snap.logical_rect.width, 150);
        assert_eq!(snap.logical_rect.height, 36);
    }

    #[test]
    fn open_close_tab_switch_and_last_tab_restore() {
        let mut state = state();
        state.apply(Intent::Open(OpenSource::Click));
        assert_eq!(state.mode, IslandMode::Expanded);
        assert_eq!(state.active_tab, PanelId::Web); // default lastTab
        assert_eq!(state.last_open_source, OpenSource::Click);

        state.apply(Intent::SelectTab(PanelId::Today));
        assert_eq!(state.persisted_last_tab, PanelId::Today);
        state.apply(Intent::SelectTab(PanelId::Panels));
        assert_eq!(state.active_tab, PanelId::Panels);
        assert_eq!(state.persisted_last_tab, PanelId::Today); // pinned not persisted

        state.apply(Intent::Close);
        assert_eq!(state.mode, IslandMode::Pill);
        assert!(state.snapshot().expanded.is_none());

        state.apply(Intent::Open(OpenSource::HoverTimer));
        assert_eq!(state.active_tab, PanelId::Today); // restored
        assert_eq!(state.last_open_source, OpenSource::HoverTimer);
    }

    #[test]
    fn expanded_snapshot_is_immutable_and_content_measured() {
        let mut state = state();
        state.apply(Intent::Open(OpenSource::Click));
        state.apply(Intent::SelectTab(PanelId::Today));
        let snap = state.snapshot();
        let e = snap.expanded.as_ref().expect("expanded snapshot");
        assert_eq!(e.active_tab, PanelId::Today);
        assert_eq!(e.active_status, "IMPLEMENTED");
        assert_eq!(e.measured_content_height, 204);
        assert_eq!(e.today.cal_date, "Sab, 21 November 2026");
        assert_eq!(snap.logical_rect.width, 360);
        assert_eq!(snap.logical_rect.height, 242);
    }

    #[test]
    fn intent_parser_covers_all_deterministic_transitions() {
        assert_eq!(Intent::parse("Open"), Some(Intent::Open(OpenSource::Click)));
        assert_eq!(Intent::parse("Open(hover)"), Some(Intent::Open(OpenSource::HoverTimer)));
        assert_eq!(Intent::parse("Open(hotkey)"), Some(Intent::Open(OpenSource::HotkeyStub)));
        assert_eq!(Intent::parse("Close"), Some(Intent::Close));
        assert_eq!(Intent::parse("Escape"), Some(Intent::Close));
        assert_eq!(
            Intent::parse("SelectTab(today)"),
            Some(Intent::SelectTab(PanelId::Today))
        );
        assert_eq!(
            Intent::parse("OpenSettings"),
            Some(Intent::Setting(SettingIntent::OpenSettings))
        );
        assert_eq!(
            Intent::parse("SetCardWidth(520)"),
            Some(Intent::Setting(SettingIntent::SetCardWidth(520)))
        );
        assert_eq!(Intent::parse("nonsense"), None);
    }

    #[test]
    fn settings_route_is_deterministic_and_reapplies_geometry() {
        let mut state = state();
        assert!(!state.snapshot().settings.open);
        state.apply(Intent::Setting(SettingIntent::OpenSettings));
        assert!(state.settings_open);
        assert_eq!(state.settings_page, SettingsPage::General);
        assert!(state.snapshot().expanded.is_some()); // egui only in Expanded
        assert_eq!(state.snapshot().settings.active_page, SettingsPage::General);

        state.apply(Intent::Setting(SettingIntent::SelectPage(SettingsPage::Appearance)));
        assert_eq!(state.snapshot().settings.active_page, SettingsPage::Appearance);

        let before = state.snapshot().logical_rect;
        assert_eq!(before.width, 360);
        state.apply(Intent::Setting(SettingIntent::SetCardWidth(520)));
        let after = state.snapshot().logical_rect;
        assert_eq!(after.width, 520); // re-applied immediately
        assert_eq!(after.x, 700);

        state.apply(Intent::Setting(SettingIntent::CloseSettings));
        assert!(!state.settings_open);
    }
}
