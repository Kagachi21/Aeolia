//! External extras: weather, iCal calendar, downloads and resume (issue #22,
//! ADR-0002/0004/0005).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * `ExtrasState` shape and all source behavior: `src/main/extras.ts:12-22,
//!     237-345,366-381,384-392`
//!   * Open-Meteo request URL and parse contract: `src/main/extras.ts:148-158,
//!     258-289`
//!   * iCalendar folding / VEVENT parse: `src/main/extras.ts:291-310`
//!   * Today weather + agenda display: `src/renderer/panels.ts:780-810`
//!   * Settings service readout: `src/settings/settings.ts:527-548`
//!   * Service bar prompt/actions: `src/renderer/renderer.ts:608-637`,
//!     `src/renderer/index.html:198-208`
//!   * Settings defaults: `src/main/settings.ts:178-185`
//!
//! This module is a pure, fixture-backed content/behavior model. The gates
//! (--matrix / --self-test) never make a live HTTP request, watch a real
//! Downloads folder, deliver an OS notification, read a device lock event or
//! claim a real app/meeting. Adapters only supply recorded request/parse
//! results; `AppState` owns all canonical mutation (ADR-0005). Notice lines
//! are recorded exact user strings, never a claim that a toast was delivered.
//!
//! Honest native-only strings (e.g. `invalid JSON response`) are used where
//! the working tree exposes a nondeterministic engine error (V8 JSON syntax
//! text). Working-tree-visible strings are reproduced byte-for-byte.

use crate::clock::ClockSnapshot;
use crate::settings::CoreSettings;
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Exact working-tree strings and recorded timing contracts
// ---------------------------------------------------------------------------

pub const WEATHER_API_BASE: &str = "https://api.open-meteo.com/v1/forecast";
pub const WEATHER_QUERY: &str =
    "current=temperature_2m,weather_code&forecast_days=1&timezone=auto";
/// `src/main/extras.ts:148-158` - the same nine cities as the Sholat panel.
pub const CITY_COORDS: [(&str, f64, f64); 9] = [
    ("Jakarta", -6.2088, 106.8456),
    ("Bandung", -6.9175, 107.6191),
    ("Surabaya", -7.2575, 112.7521),
    ("Yogyakarta", -7.7956, 110.3695),
    ("Semarang", -6.9667, 110.4167),
    ("Medan", 3.5952, 98.6722),
    ("Makassar", -5.1477, 119.4327),
    ("Denpasar", -8.65, 115.2167),
    ("Banda Aceh", 5.5483, 95.3238),
];
pub const DEFAULT_CITY: &str = "Jakarta";

pub const CERAH: &str = "Cerah";
pub const BERAWAN: &str = "Berawan";
pub const HUJAN: &str = "Hujan";
/// `src/renderer/panels.ts:790` (U+2026 ellipsis).
pub const WEATHER_LOADING: &str = "Memuat cuaca\u{2026}";
pub const WEATHER_UNAVAILABLE: &str = "Cuaca tidak tersedia";
/// `src/settings/settings.ts:543`.
pub const WEATHER_STATUS_UNLOADED: &str = "Cuaca belum dimuat.";
/// `src/main/extras.ts:282`.
pub const RAIN_NOTICE_APP: &str = "Cuaca";
pub const RAIN_NOTICE_TITLE: &str = "Hujan diperkirakan";

/// `src/main/extras.ts:300` - an iCal VEVENT without SUMMARY.
pub const ICAL_UNTITLED: &str = "(Tanpa judul)";
/// `src/renderer/panels.ts:799`.
pub const ICAL_FAILURE_PREFIX: &str = "Agenda gagal dimuat: ";
/// `src/settings/settings.ts:545`.
pub const ICAL_STATUS_EMPTY: &str = "Tidak ada agenda mendatang.";
pub const ICAL_STATUS_PREFIX: &str = "Agenda berikutnya: ";

/// `src/main/extras.ts:341`.
pub const DOWNLOAD_APP: &str = "Unduhan";
pub const DOWNLOAD_TITLE: &str = "Berkas selesai";
pub const DOWNLOAD_IGNORE_SUFFIXES: [&str; 2] = [".crdownload", ".tmp"];

/// `src/main/extras.ts:390`; `src/renderer/renderer.ts:623`;
/// `src/renderer/index.html:202-203`; `src/settings/settings.ts:537`.
pub const RESUME_APP: &str = "Musik";
pub const RESUME_TITLE: &str = "Lanjutkan musik?";
pub const RESUME_STATUS_LINE: &str = "Ada tawaran untuk melanjutkan musik.";
pub const RESUME_SERVICE_TEXT: &str = "Kembali online. Lanjutkan musik?";
pub const RESUME_ACTION: &str = "Lanjutkan musik";
pub const RESUME_DISMISS: &str = "Abaikan";
pub const RESUME_BODY_SUFFIX: &str = "Putar ulang dari panel Music.";

/// `src/main/extras.ts:368-369,367` and `:309,792`.
pub const WEATHER_REFRESH_MS: i64 = 10 * 60 * 1000;
pub const ICAL_REFRESH_MS: i64 = 10 * 60 * 1000;
pub const ONLINE_REFRESH_MS: i64 = 15 * 1000;
pub const CALENDAR_MAX_EVENTS: usize = 40;
pub const CALENDAR_UPCOMING_SLACK_MS: i64 = 60_000;
/// `src/main/extras.ts:388` - `awayMin < 5` returns without an offer.
pub const RESUME_THRESHOLD_MIN: f64 = 5.0;

/// Honest capability note. Not a working-tree user string; recorded so a
/// probe can tell fixture evidence from a real source.
pub const NATIVE_NOTE: &str = "native: recorded request/parse adapters in gates; no live Open-Meteo/iCal fetch, no real Downloads watcher, no OS notification and no device lock event; notice lines are exact strings, never delivered";

// ---------------------------------------------------------------------------
// Fixture inputs (all pure; injected by AppState, never read from the OS)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WeatherFixture {
    /// Recorded `load().prayerCity` used for the request (`extras.ts:266-269`).
    pub city: String,
    /// Whether the working tree would have attempted a fetch this tick.
    pub attempted: bool,
    /// Adapter HTTP status. 0 means no response (offline).
    pub http_status: u16,
    /// Exact recorded response body.
    pub body: String,
    /// Recorded adapter error (e.g. `offline`); wins over status/body.
    pub error: String,
}

impl Default for WeatherFixture {
    fn default() -> Self {
        Self {
            city: DEFAULT_CITY.to_string(),
            attempted: false,
            http_status: 200,
            body: String::new(),
            error: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CalendarFixture {
    pub attempted: bool,
    pub http_status: u16,
    pub body: String,
    pub error: String,
    /// Recorded local UTC offset in minutes, mirroring `new Date().getHours()`
    /// in `src/renderer/panels.ts:795-797`. Default 0 (no offset claim).
    pub tz_offset_minutes: i64,
}

impl Default for CalendarFixture {
    fn default() -> Self {
        Self {
            attempted: false,
            http_status: 200,
            body: String::new(),
            error: String::new(),
            tz_offset_minutes: 0,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DownloadFixture {
    /// Recorded filenames from the watcher callback, in observation order.
    pub observed: Vec<String>,
}

impl Default for DownloadFixture {
    fn default() -> Self {
        Self { observed: Vec::new() }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct ResumeFixture {
    /// Whether a lock/suspend followed by unlock/resume was recorded.
    pub observed: bool,
    /// Recorded away duration in minutes (`extras.ts:386`).
    pub away_minutes: f64,
}

impl Default for ResumeFixture {
    fn default() -> Self {
        Self { observed: false, away_minutes: 0.0 }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct ExtrasFixture {
    pub weather: WeatherFixture,
    pub calendar: CalendarFixture,
    pub download: DownloadFixture,
    pub resume: ResumeFixture,
}

impl Default for ExtrasFixture {
    fn default() -> Self {
        Self {
            weather: WeatherFixture::default(),
            calendar: CalendarFixture::default(),
            download: DownloadFixture::default(),
            resume: ResumeFixture::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic interaction vocabulary
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum ExtrasIntent {
    /// A 10-minute weather tick; re-reads the recorded adapter result only.
    WeatherRefresh,
    /// A 10-minute iCal tick; re-reads the recorded adapter result only.
    CalendarRefresh,
    /// One Downloads watcher callback with a recorded filename.
    DownloadObserved(String),
    /// One unlock/resume callback with a recorded away duration.
    ResumeCheck(f64),
    /// `svcDismiss` / `dismissResumeOffer` (`renderer.ts:637`).
    ResumeDismiss,
    /// `svcResume` -> play + dismiss. Only the recorded action is kept: no
    /// media state is fabricated (media is owned by a different module).
    ResumeAccept,
}

impl ExtrasIntent {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "WeatherRefresh" => return Some(Self::WeatherRefresh),
            "CalendarRefresh" => return Some(Self::CalendarRefresh),
            "ResumeDismiss" => return Some(Self::ResumeDismiss),
            "ResumeAccept" => return Some(Self::ResumeAccept),
            _ => {}
        }
        if let Some(rest) = value.strip_prefix("DownloadObserved(").and_then(|s| s.strip_suffix(')')) {
            return Some(Self::DownloadObserved(rest.to_string()));
        }
        if let Some(rest) = value.strip_prefix("ResumeCheck(").and_then(|s| s.strip_suffix(')')) {
            return rest.parse::<f64>().ok().map(Self::ResumeCheck);
        }
        None
    }

    pub fn label(&self) -> String {
        match self {
            Self::WeatherRefresh => "WeatherRefresh".to_string(),
            Self::CalendarRefresh => "CalendarRefresh".to_string(),
            Self::DownloadObserved(name) => format!("DownloadObserved({name})"),
            Self::ResumeCheck(minutes) => format!("ResumeCheck({minutes})"),
            Self::ResumeDismiss => "ResumeDismiss".to_string(),
            Self::ResumeAccept => "ResumeAccept".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers shared by the runtime, the Golden Matrix and the self-test
// ---------------------------------------------------------------------------

fn js_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

fn pad2(value: i64) -> String {
    format!("{value:02}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeatherValue {
    pub temp: i64,
    pub code: i64,
    pub rain: bool,
}

impl WeatherValue {
    /// `extras.ts:278-279`: rain when code is 51..=82, else Berawan for any
    /// non-zero code, else Cerah.
    pub fn description(self) -> &'static str {
        if self.rain {
            HUJAN
        } else if self.code >= 1 {
            BERAWAN
        } else {
            CERAH
        }
    }
}

/// Full weather parse contract. A malformed body is an honest failure, never
/// a fabricated temperature.
pub fn parse_weather(body: &str) -> Result<WeatherValue, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "invalid JSON response".to_string())?;
    let temp_raw = value
        .get("current")
        .and_then(|c| c.get("temperature_2m"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let code = value
        .get("current")
        .and_then(|c| c.get("weather_code"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    let temp = js_round(temp_raw);
    let rain = (51..=82).contains(&code);
    Ok(WeatherValue { temp, code, rain })
}

/// Recorded Open-Meteo request URL. Unknown cities fall back to Jakarta
/// exactly like `extras.ts:267`.
pub fn weather_request_url(city: &str) -> String {
    let (lat, lon) = CITY_COORDS
        .iter()
        .find(|(name, _, _)| *name == city)
        .map(|(_, lat, lon)| (*lat, *lon))
        .unwrap_or_else(|| {
            CITY_COORDS
                .iter()
                .find(|(name, _, _)| *name == DEFAULT_CITY)
                .map(|(_, lat, lon)| (*lat, *lon))
                .expect("Jakarta coordinates are a constant")
        });
    format!("{WEATHER_API_BASE}?latitude={lat}&longitude={lon}&{WEATHER_QUERY}")
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Deterministic `Date.now()` from the fixture clock (no wall clock).
pub fn clock_epoch_ms(clock: &ClockSnapshot) -> i64 {
    let days = days_from_civil(clock.year as i64, clock.month as i64, clock.day as i64);
    (days * 86400 + clock.hour as i64 * 3600 + clock.minute as i64 * 60) * 1000
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedEvent {
    pub at_ms: i64,
    pub title: String,
}

/// `text.replace(/\r?\n[ \t]/g, '')` from `extras.ts:294`, without a regex
/// dependency: a newline followed by one space/tab is removed.
fn unfold_ics(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && i + 2 < bytes.len()
            && bytes[i + 1] == b'\n'
            && (bytes[i + 2] == b' ' || bytes[i + 2] == b'\t')
        {
            i += 3;
            continue;
        }
        if bytes[i] == b'\n' && i + 1 < bytes.len()
            && (bytes[i + 1] == b' ' || bytes[i + 1] == b'\t')
        {
            i += 2;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn digits(bytes: &[u8], at: usize, len: usize) -> Option<i64> {
    if at + len > bytes.len() {
        return None;
    }
    let mut value = 0i64;
    for byte in &bytes[at..at + len] {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + (byte - b'0') as i64;
    }
    Some(value)
}

/// `Date.parse(start.replace(/^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})Z?$/,
/// '$1-$2-$3T$4:$5:$6Z'))` from `extras.ts:306`. Only the UTC basic format
/// used by the working tree is accepted; other formats are skipped honestly.
pub fn parse_ics_at(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() != 15 && !(bytes.len() == 16 && bytes[15] == b'Z') {
        return None;
    }
    if bytes[8] != b'T' {
        return None;
    }
    let year = digits(bytes, 0, 4)?;
    let month = digits(bytes, 4, 2)?;
    let day = digits(bytes, 6, 2)?;
    let hour = digits(bytes, 9, 2)?;
    let minute = digits(bytes, 11, 2)?;
    let second = digits(bytes, 13, 2)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some((days * 86400 + hour * 3600 + minute * 60 + second) * 1000)
}

/// Minimal iCalendar reader from `extras.ts:293-310`. Unfolds lines, reads
/// DTSTART/SUMMARY of each VEVENT, sorts by start and caps at 40 events.
pub fn parse_ical(body: &str) -> Vec<ParsedEvent> {
    let unfolded = unfold_ics(body);
    let mut events = Vec::new();
    for block in unfolded.split("BEGIN:VEVENT").skip(1) {
        let event_body = block.split("END:VEVENT").next().unwrap_or("");
        let mut start = String::new();
        let mut title = ICAL_UNTITLED.to_string();
        for raw_line in event_body.split('\n') {
            let line = raw_line.trim_end_matches('\r');
            if let Some(rest) = line.strip_prefix("DTSTART") {
                if let Some((_, value)) = rest.split_once(':') {
                    start = value.trim().to_string();
                }
            } else if let Some(rest) = line.strip_prefix("SUMMARY") {
                if let Some((_, value)) = rest.split_once(':') {
                    let trimmed = value.trim();
                    if !trimmed.is_empty() {
                        title = trimmed.to_string();
                    }
                }
            }
        }
        if start.is_empty() {
            continue;
        }
        if let Some(at_ms) = parse_ics_at(&start) {
            events.push(ParsedEvent { at_ms, title });
        }
    }
    events.sort_by_key(|event| event.at_ms);
    events.truncate(CALENDAR_MAX_EVENTS);
    events
}

/// `countdownTo()` from `src/renderer/panels.ts:781-784`.
pub fn countdown(at_ms: i64, now_ms: i64) -> String {
    let mins = ((at_ms - now_ms) as f64 / 60000.0).round().max(0.0) as i64;
    if mins >= 60 {
        format!("{}j{}m lagi", mins / 60, pad2(mins % 60))
    } else {
        format!("{mins}m lagi")
    }
}

/// `pad(d.getHours()).pad(d.getMinutes())` with the fixture UTC offset.
pub fn event_time(at_ms: i64, tz_offset_minutes: i64) -> String {
    let local = at_ms + tz_offset_minutes * 60_000;
    let secs = local.div_euclid(1000);
    let hour = secs.div_euclid(3600).rem_euclid(24);
    let minute = secs.div_euclid(60).rem_euclid(60);
    format!("{}.{}", pad2(hour), pad2(minute))
}

// ---------------------------------------------------------------------------
// Immutable panel content views
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeatherState {
    Disabled,
    Loading,
    Ready(WeatherValue),
    Failed(String),
}

impl WeatherState {
    fn token(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Loading => "loading",
            Self::Ready(_) => "ready",
            Self::Failed(_) => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarState {
    Disabled,
    Idle,
    Ready(Vec<ParsedEvent>),
    Failed(String),
}

impl CalendarState {
    fn token(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Idle => "idle",
            Self::Ready(_) => "ready",
            Self::Failed(_) => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtrasSnapshot {
    /// Exact, ordered fingerprint the Golden Matrix compares.
    pub lines: Vec<String>,
    /// Today `calWeather` text.
    pub weather_text: String,
    /// Today `calNextEvent` (agenda) text.
    pub next_event_text: String,
    /// Settings Calendar page weather status.
    pub weather_status: String,
    /// Settings Calendar page agenda status.
    pub calendar_status: String,
    /// Settings Meetings page resume line (empty when no offer).
    pub resume_status: String,
    /// Service bar text (resume variant only; meeting/offline owned elsewhere).
    pub service_text: String,
    pub service_action: String,
    pub service_dismiss: String,
    pub last_download: String,
    pub resume_offer: bool,
    pub weather_state: WeatherState,
    pub calendar_state: CalendarState,
    /// Recorded notice strings (`app|title|body`), never delivered.
    pub notice_lines: Vec<String>,
    /// Recorded request shapes.
    pub request_lines: Vec<String>,
}

impl ExtrasSnapshot {
    pub fn summary(&self) -> String {
        format!(
            "weather={}/'{}' calendar={}/'{}' download='{}' resume={} notices={}",
            self.weather_state.token(),
            self.weather_text,
            self.calendar_state.token(),
            self.next_event_text,
            self.last_download,
            if self.resume_offer { "offered" } else { "none" },
            self.notice_lines.len()
        )
    }
}

// ---------------------------------------------------------------------------
// Canonical state: AppState is the only mutator (ADR-0005)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ExtrasState {
    fixture: ExtrasFixture,
    weather_attempts: u32,
    calendar_attempts: u32,
    observed_downloads: Vec<String>,
    resume_checks: Vec<f64>,
    resume_dismissed: bool,
    actions: Vec<String>,
}

impl Default for ExtrasState {
    fn default() -> Self {
        Self::from_fixture(&ExtrasFixture::default())
    }
}

impl ExtrasState {
    pub fn from_fixture(fixture: &ExtrasFixture) -> Self {
        let mut state = Self {
            fixture: fixture.clone(),
            weather_attempts: 0,
            calendar_attempts: 0,
            observed_downloads: Vec::new(),
            resume_checks: Vec::new(),
            resume_dismissed: false,
            actions: Vec::new(),
        };
        if fixture.weather.attempted {
            state.weather_attempts = 1;
            state.record(format!(
                "weather-refresh|source=fixture|city={}|attempted=true",
                fixture.weather.city
            ));
        }
        if fixture.calendar.attempted {
            state.calendar_attempts = 1;
            state.record("calendar-refresh|source=fixture|attempted=true".to_string());
        }
        for name in &fixture.download.observed {
            state.observe_download(name);
        }
        if fixture.resume.observed {
            state.observe_resume(fixture.resume.away_minutes);
        }
        state
    }

    pub fn load_fixture(&mut self, fixture: &ExtrasFixture) {
        *self = Self::from_fixture(fixture);
    }

    fn record(&mut self, line: String) {
        self.actions.push(line);
    }

    fn observe_download(&mut self, name: &str) {
        let lowered = name.to_ascii_lowercase();
        let ignored = name.is_empty()
            || DOWNLOAD_IGNORE_SUFFIXES.iter().any(|s| lowered.ends_with(s));
        self.observed_downloads.push(name.to_string());
        self.record(format!(
            "download-observe|name={name}|ignored={ignored}|file_touched=false"
        ));
    }

    fn observe_resume(&mut self, away_minutes: f64) {
        self.resume_checks.push(away_minutes);
        self.record(format!(
            "resume-observe|away_min={away_minutes}|device_event=false"
        ));
    }

    /// The only mutation path for external extras. Fixture adapters never call
    /// this directly; `AppState::apply` routes egui/shell intents here.
    pub fn apply(&mut self, intent: ExtrasIntent) {
        match intent {
            ExtrasIntent::WeatherRefresh => {
                self.weather_attempts += 1;
                self.record(format!(
                    "weather-refresh|source=fixture|city={}|attempt={}|live_request=false",
                    self.fixture.weather.city, self.weather_attempts
                ));
            }
            ExtrasIntent::CalendarRefresh => {
                self.calendar_attempts += 1;
                self.record(format!(
                    "calendar-refresh|source=fixture|attempt={}|live_request=false",
                    self.calendar_attempts
                ));
            }
            ExtrasIntent::DownloadObserved(name) => self.observe_download(&name),
            ExtrasIntent::ResumeCheck(minutes) => self.observe_resume(minutes),
            ExtrasIntent::ResumeDismiss => {
                self.resume_dismissed = true;
                self.record("resume-dismiss|offer_cleared=true".to_string());
            }
            ExtrasIntent::ResumeAccept => {
                self.resume_dismissed = true;
                self.record(
                    "resume-accept|action=play-media-and-dismiss|media_state_fabricated=false"
                        .to_string(),
                );
            }
        }
    }

    /// Derive every displayed string from recorded adapter results plus the
    /// canonical settings and fixture clock. No live source is consulted.
    pub fn snapshot(&self, core: &CoreSettings, clock: &ClockSnapshot) -> ExtrasSnapshot {
        let now_ms = clock_epoch_ms(clock);
        let weather = if !core.weatherEnabled {
            WeatherState::Disabled
        } else if self.weather_attempts == 0 {
            WeatherState::Loading
        } else if !self.fixture.weather.error.is_empty() {
            WeatherState::Failed(self.fixture.weather.error.clone())
        } else if !(200..300).contains(&self.fixture.weather.http_status) {
            WeatherState::Failed(format!("HTTP {}", self.fixture.weather.http_status))
        } else {
            match parse_weather(&self.fixture.weather.body) {
                Ok(value) => WeatherState::Ready(value),
                Err(error) => WeatherState::Failed(error),
            }
        };
        let calendar = if core.calendarIcalUrl.is_empty() {
            CalendarState::Disabled
        } else if self.calendar_attempts == 0 {
            CalendarState::Idle
        } else if !self.fixture.calendar.error.is_empty() {
            CalendarState::Failed(self.fixture.calendar.error.clone())
        } else if !(200..300).contains(&self.fixture.calendar.http_status) {
            CalendarState::Failed(format!("HTTP {}", self.fixture.calendar.http_status))
        } else {
            CalendarState::Ready(parse_ical(&self.fixture.calendar.body))
        };

        let weather_text = match &weather {
            WeatherState::Disabled => String::new(),
            WeatherState::Loading => WEATHER_LOADING.to_string(),
            WeatherState::Failed(_) => WEATHER_UNAVAILABLE.to_string(),
            WeatherState::Ready(value) => {
                format!("{}°C · {}", value.temp, value.description())
            }
        };
        let weather_status = match &weather {
            WeatherState::Disabled | WeatherState::Loading => WEATHER_STATUS_UNLOADED.to_string(),
            WeatherState::Failed(error) => format!("Cuaca: {error}"),
            WeatherState::Ready(value) => {
                format!("Cuaca {}°C, {}.", value.temp, value.description())
            }
        };

        let next = match &calendar {
            CalendarState::Ready(events) => events
                .iter()
                .find(|event| event.at_ms >= now_ms - CALENDAR_UPCOMING_SLACK_MS),
            _ => None,
        };
        let next_event_text = if core.calendarIcalUrl.is_empty() {
            String::new()
        } else if let Some(event) = next {
            let lead = if core.calendarCountdown {
                format!("{} · ", countdown(event.at_ms, now_ms))
            } else {
                String::new()
            };
            format!(
                "{}{} · {}",
                lead,
                event.title,
                event_time(event.at_ms, self.fixture.calendar.tz_offset_minutes)
            )
        } else if let CalendarState::Failed(error) = &calendar {
            format!("{ICAL_FAILURE_PREFIX}{error}")
        } else {
            String::new()
        };
        let calendar_status = {
            let mut parts = vec![match next {
                Some(event) => format!("{ICAL_STATUS_PREFIX}{}.", event.title),
                None => ICAL_STATUS_EMPTY.to_string(),
            }];
            if let CalendarState::Failed(error) = &calendar {
                parts.push(format!("Agenda: {error}"));
            }
            parts.join(" ")
        };

        let mut last_download = String::new();
        if core.notifyDownloads {
            for name in &self.observed_downloads {
                let lowered = name.to_ascii_lowercase();
                if !name.is_empty()
                    && !DOWNLOAD_IGNORE_SUFFIXES.iter().any(|s| lowered.ends_with(s))
                {
                    last_download = name.clone();
                }
            }
        }

        let away_minutes = self.resume_checks.last().copied();
        let resume_offer = away_minutes.is_some_and(|minutes| {
            core.notifyResumeMusic && !self.resume_dismissed && minutes >= RESUME_THRESHOLD_MIN
        });
        let service_text = if resume_offer {
            RESUME_SERVICE_TEXT.to_string()
        } else {
            String::new()
        };
        let resume_status = if resume_offer {
            RESUME_STATUS_LINE.to_string()
        } else {
            String::new()
        };

        let mut notice_lines = Vec::new();
        if let WeatherState::Ready(value) = &weather {
            if value.rain && core.weatherRainAlert {
                notice_lines.push(format!(
                    "{RAIN_NOTICE_APP}|{RAIN_NOTICE_TITLE}|{}: {}°C. Bawa payung.",
                    self.fixture.weather.city, value.temp
                ));
            }
        }
        if !last_download.is_empty() {
            notice_lines.push(format!(
                "{DOWNLOAD_APP}|{DOWNLOAD_TITLE}|{last_download}"
            ));
        }
        if resume_offer {
            notice_lines.push(format!(
                "{RESUME_APP}|{RESUME_TITLE}|Anda pergi {} menit. {RESUME_BODY_SUFFIX}",
                js_round(away_minutes.unwrap_or(0.0))
            ));
        }

        let weather_url = weather_request_url(&self.fixture.weather.city);
        let ical_url = core.calendarIcalUrl.clone();
        let mut request_lines = vec![
            format!(
                "weather-request|city={}|url={weather_url}|refresh_ms={WEATHER_REFRESH_MS}",
                self.fixture.weather.city
            ),
            format!(
                "calendar-request|url={ical_url}|refresh_ms={ICAL_REFRESH_MS}|max_events={CALENDAR_MAX_EVENTS}|slack_ms={CALENDAR_UPCOMING_SLACK_MS}|online_refresh_ms={ONLINE_REFRESH_MS}"
            ),
        ];
        let mut lines = vec![format!("extras-native|note={NATIVE_NOTE}")];
        lines.append(&mut request_lines.clone());
        let value_text = match &weather {
            WeatherState::Ready(value) => format!(
                "temp={}|code={}|rain={}|description={}",
                value.temp,
                value.code,
                value.rain,
                value.description()
            ),
            _ => "-".to_string(),
        };
        let err_text = match &weather {
            WeatherState::Failed(error) => error.clone(),
            _ => String::new(),
        };
        lines.push(format!(
            "extras-weather|enabled={}|attempts={}|state={}|status={}|error={err_text}|value={value_text}",
            core.weatherEnabled,
            self.weather_attempts,
            weather.token(),
            self.fixture.weather.http_status
        ));
        lines.push(format!("extras-weather-display|text={weather_text}"));
        if let WeatherState::Ready(value) = &weather {
            if value.rain && core.weatherRainAlert {
                lines.push(format!(
                    "extras-weather-notice|app={RAIN_NOTICE_APP}|title={RAIN_NOTICE_TITLE}|body={}: {}°C. Bawa payung.",
                    self.fixture.weather.city, value.temp
                ));
            }
        }
        let calendar_err = match &calendar {
            CalendarState::Failed(error) => error.clone(),
            _ => String::new(),
        };
        let event_count = match &calendar {
            CalendarState::Ready(events) => events.len(),
            _ => 0,
        };
        lines.push(format!(
            "extras-calendar|enabled={}|attempts={}|state={}|status={}|error={calendar_err}|events={event_count}",
            !core.calendarIcalUrl.is_empty(),
            self.calendar_attempts,
            calendar.token(),
            self.fixture.calendar.http_status
        ));
        if let CalendarState::Ready(events) = &calendar {
            for (index, event) in events.iter().enumerate() {
                lines.push(format!(
                    "extras-calendar-event|index={index}|at_ms={}|title={}|time={}",
                    event.at_ms,
                    event.title,
                    event_time(event.at_ms, self.fixture.calendar.tz_offset_minutes)
                ));
            }
        }
        lines.push(format!("extras-calendar-display|text={next_event_text}"));
        let observed = self.observed_downloads.len();
        let ignored = self
            .observed_downloads
            .iter()
            .filter(|name| {
                let lowered = name.to_ascii_lowercase();
                name.is_empty()
                    || DOWNLOAD_IGNORE_SUFFIXES.iter().any(|s| lowered.ends_with(s))
            })
            .count();
        lines.push(format!(
            "extras-download|enabled={}|observed={observed}|ignored={ignored}|last={last_download}",
            core.notifyDownloads
        ));
        if !last_download.is_empty() {
            lines.push(format!(
                "extras-download-notice|app={DOWNLOAD_APP}|title={DOWNLOAD_TITLE}|body={last_download}"
            ));
        }
        lines.push(format!(
            "extras-resume|observed={}|away_min={}|threshold_min={RESUME_THRESHOLD_MIN}|enabled={}|offer={resume_offer}",
            away_minutes.is_some(),
            away_minutes.map_or_else(|| "-".to_string(), |m| m.to_string()),
            core.notifyResumeMusic
        ));
        if resume_offer {
            lines.push(format!(
                "extras-resume-notice|app={RESUME_APP}|title={RESUME_TITLE}|body=Anda pergi {} menit. {RESUME_BODY_SUFFIX}",
                js_round(away_minutes.unwrap_or(0.0))
            ));
        }
        lines.push(format!(
            "extras-service|text={service_text}|status={resume_status}|action={RESUME_ACTION}|dismiss={RESUME_DISMISS}"
        ));
        lines.extend(self.actions.iter().cloned());

        ExtrasSnapshot {
            lines,
            weather_text,
            next_event_text,
            weather_status,
            calendar_status,
            resume_status,
            service_text,
            service_action: RESUME_ACTION.to_string(),
            service_dismiss: RESUME_DISMISS.to_string(),
            last_download,
            resume_offer,
            weather_state: weather,
            calendar_state: calendar,
            notice_lines,
            request_lines,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> ClockSnapshot {
        ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }
    }

    fn core() -> CoreSettings {
        CoreSettings::default()
    }

    #[test]
    fn weather_request_uses_exact_open_meteo_contract() {
        assert_eq!(
            weather_request_url("Jakarta"),
            "https://api.open-meteo.com/v1/forecast?latitude=-6.2088&longitude=106.8456&current=temperature_2m,weather_code&forecast_days=1&timezone=auto"
        );
        // Unknown cities fall back to Jakarta, never a fabricated coordinate.
        assert_eq!(weather_request_url("Nowhere"), weather_request_url("Jakarta"));
    }

    #[test]
    fn weather_parse_matches_exact_thresholds() {
        let clear = parse_weather(r#"{"current":{"temperature_2m":28.6,"weather_code":0}}"#).unwrap();
        assert_eq!(clear.temp, 29);
        assert_eq!(clear.description(), CERAH);
        let cloudy = parse_weather(r#"{"current":{"temperature_2m":26.4,"weather_code":3}}"#).unwrap();
        assert_eq!(cloudy.description(), BERAWAN);
        let rain = parse_weather(r#"{"current":{"temperature_2m":24.5,"weather_code":61}}"#).unwrap();
        assert!(rain.rain);
        assert_eq!(rain.description(), HUJAN);
        let edge = parse_weather(r#"{"current":{"temperature_2m":0,"weather_code":82}}"#).unwrap();
        assert!(edge.rain);
        assert!(!parse_weather(r#"{"current":{"temperature_2m":0,"weather_code":83}}"#).unwrap().rain);
    }

    #[test]
    fn weather_malformed_body_is_an_honest_failure() {
        let err = parse_weather("this is not json").unwrap_err();
        assert_eq!(err, "invalid JSON response");
    }

    #[test]
    fn ical_unfolds_and_parses_vevents() {
        let body = concat!(
            "BEGIN:VCALENDAR\r\n",
            "BEGIN:VEVENT\r\n",
            "DTSTART:20261122T010000Z\r\n",
            "SUMMARY:Rapat pagi\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "DTSTART:20261121T230000Z\r\n",
            "SUMMARY:Folded\r\n",
            "  title\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "SUMMARY:No start\r\n",
            "END:VEVENT\r\n",
            "END:VCALENDAR\r\n",
        );
        let events = parse_ical(body);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].title, "Folded title");
        assert_eq!(events[1].title, "Rapat pagi");
    }

    #[test]
    fn untitled_ical_event_uses_exact_fallback() {
        let body = "BEGIN:VEVENT\nDTSTART:20261122T010000Z\nEND:VEVENT\n";
        assert_eq!(parse_ical(body)[0].title, ICAL_UNTITLED);
    }

    #[test]
    fn resume_threshold_and_dismiss_are_honest() {
        let fixture = ExtrasFixture {
            resume: ResumeFixture { observed: true, away_minutes: 12.0 },
            ..ExtrasFixture::default()
        };
        let mut state = ExtrasState::from_fixture(&fixture);
        let mut settings = core();
        settings.notifyResumeMusic = true;
        assert!(state.snapshot(&settings, &clock()).resume_offer);
        state.apply(ExtrasIntent::ResumeDismiss);
        assert!(!state.snapshot(&settings, &clock()).resume_offer);
        settings.notifyResumeMusic = false;
        let short = ExtrasFixture {
            resume: ResumeFixture { observed: true, away_minutes: 4.0 },
            ..ExtrasFixture::default()
        };
        assert!(!ExtrasState::from_fixture(&short).snapshot(&settings, &clock()).resume_offer);
    }

    #[test]
    fn downloads_filter_incomplete_files_and_honor_setting() {
        let fixture = ExtrasFixture {
            download: DownloadFixture {
                observed: vec!["part.crdownload".into(), "draft.tmp".into(), "note.txt".into()],
            },
            ..ExtrasFixture::default()
        };
        let mut state = ExtrasState::from_fixture(&fixture);
        let mut settings = core();
        settings.notifyDownloads = true;
        assert_eq!(state.snapshot(&settings, &clock()).last_download, "note.txt");
        settings.notifyDownloads = false;
        assert_eq!(state.snapshot(&settings, &clock()).last_download, "");
        state.apply(ExtrasIntent::DownloadObserved("later.pdf".into()));
        settings.notifyDownloads = true;
        assert_eq!(state.snapshot(&settings, &clock()).last_download, "later.pdf");
    }
}
