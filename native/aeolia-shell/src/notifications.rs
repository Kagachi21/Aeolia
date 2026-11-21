//! Notification content and behavior for the native runtime (issue #17).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * banner FIFO / 4.2 s timing / mini wake / BANNER_EXTRA:
//!     `src/renderer/renderer.ts:506-606`, `src/main/island.ts:129-152`,
//!     `src/main/bounds.ts:34-35`, `src/main/main.ts:69-72,601-604`
//!   * service bar strings: `src/renderer/renderer.ts:608-637`,
//!     `src/renderer/index.html:198-203`
//!   * toast capture contract: `src/main/notifications.ts:1-18,96-248`
//!   * notice open / reply honesty: `src/main/noticeLaunch.ts:1-3,40-44,139-215`,
//!     `src/renderer/renderer.ts:1089-1155`
//!   * notices are never held during a meeting:
//!     `src/main/main.ts:582-587`
//!
//! Everything here is pure and fixture-driven (ADR-0004/ADR-0005). The toast
//! adapter records the read-only request and the parse result but never opens
//! `wpndatabase.db`; focus is reported as an intent whose `focused` flag is
//! false because the native build cannot verify a real foreground transition.
//! There is no clipboard write and no protocol auto-paste on reply.

use crate::geometry::BANNER_EXTRA;
use serde::Deserialize;
use std::collections::VecDeque;

// ---------------------------------------------------------------------------
// Exact working-tree constants
// ---------------------------------------------------------------------------

/// `renderer.ts:551-555` — one banner is visible for 4200 ms.
pub const BANNER_MS: u64 = 4200;
/// `renderer.ts:554` — gap before the next queued banner.
pub const BANNER_GAP_MS: u64 = 350;
/// `renderer.ts:535-537` — retry while the island is not banner-friendly.
pub const BANNER_NOT_READY_RETRY_MS: u64 = 400;
/// `renderer.ts:587` — the open-state hint strip also lasts 4200 ms.
pub const HINT_MS: u64 = 4200;
/// `renderer.ts:666` — meeting call animation (not a banner duration).
pub const MEETING_CALLOUT_MS: u64 = 2400;
/// `src/main/store.ts:62` — newest 24 notices are kept.
pub const MAX_NOTICES: usize = 24;
/// `src/main/notifications.ts:170-181` — read-only row limit per poll.
pub const TOAST_LIMIT: i64 = 25;
/// Recorded request contract. The native gate never executes this SQL.
pub const TOAST_SQL: &str = "SELECT CAST(n.Id AS TEXT) AS id, h.PrimaryId AS aumid, \
     CAST(n.ArrivalTime AS TEXT) AS at, n.Payload AS payload FROM Notification n \
     JOIN NotificationHandler h ON h.RecordId = n.HandlerId ORDER BY n.Id DESC LIMIT ?";
/// Working-tree source, recorded for traceability only (no live DB access).
pub const TOAST_DB_TEMPLATE: &str =
    "%LOCALAPPDATA%\\Microsoft\\Windows\\Notifications\\wpndatabase.db";

pub const DISABLED: &str = "Tautan notifikasi dinonaktifkan di pengaturan.";
pub const UNKNOWN: &str = "Aplikasi sumber tidak dikenali.";
pub const LAUNCH_FAILED: &str = "Aplikasi tidak dapat dibuka.";
pub const REPLY_HINT: &str = "Aplikasi dibuka · ketik dan kirim di sana";
pub const REPLY_UNFOCUSED: &str =
    "Perintah dibuka diterima Windows · cek jendela aplikasi";
pub const OPEN_FOCUSED_FEEDBACK: &str = "Membuka";
pub const SERVICE_OFFLINE: &str = "Internet terputus, beberapa layanan tertunda.";
pub const SERVICE_RESUME: &str = "Kembali online. Lanjutkan musik?";
pub const SERVICE_MEETING_PREFIX: &str = "Meeting mode";
pub const SERVICE_MEETING_SUFFIX: &str = ". Notifikasi tetap masuk.";
pub const SERVICE_RESUME_LABEL: &str = "Lanjutkan musik";
pub const SERVICE_DISMISS_LABEL: &str = "Abaikan";
pub const MEETING_BANNER_TITLE: &str = "Meeting mode";
pub const MEETING_BANNER_SUFFIX: &str = " · notifikasi tetap masuk";
pub const NOTICE_COUNT_SUFFIX: &str = " notices";
pub const NOTICES_EMPTY: &str =
    "Belum ada notifikasi dari aplikasi. Teks yang disalin ada di tab Clipboard.";
pub const NOTICES_HINT: &str =
    "Klik notifikasi untuk membuka aplikasinya. Balas membuka aplikasi sumber · \
     ketik dan kirim pesan di sana. Windows tidak mengizinkan membalas langsung dari notifikasi.";
pub const NOTICES_STATIC_HINT: &str =
    "Hanya notifikasi dari aplikasi. Teks hasil salin tersimpan di tab Clipboard.";
pub const CLEAR_LABEL: &str = "Clear all";
pub const OPEN_ARIA_PREFIX: &str = "Buka";
pub const OPEN_TITLE: &str = "Buka aplikasi sumber notifikasi";
pub const REPLY_LABEL: &str = "Balas";
pub const REPLY_ARIA_SUFFIX: &str = " untuk membalas";

// ---------------------------------------------------------------------------
// Toast capture — injectable fixture adapter with recorded request/parse
// ---------------------------------------------------------------------------

/// One row of the recorded `wpndatabase.db` read (`notifications.ts:161-186`).
/// All 64-bit fields arrive as text; `at` is a Windows FILETIME string.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ToastRow {
    pub id: String,
    #[serde(default)]
    pub aumid: String,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastRequest {
    pub sql: String,
    pub limit: i64,
    pub read_only: bool,
    pub db_path_template: String,
    /// The self-test/Golden Matrix never opens a live database.
    pub live_db_used: bool,
}

impl Default for ToastRequest {
    fn default() -> Self {
        Self {
            sql: TOAST_SQL.to_string(),
            limit: TOAST_LIMIT,
            read_only: true,
            db_path_template: TOAST_DB_TEMPLATE.to_string(),
            live_db_used: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastParseRecord {
    pub app: String,
    pub title: String,
    pub body: String,
    pub aumid: String,
    pub at_ms: i64,
    pub id: String,
}

/// Byte array / Buffer / CSV-of-bytes / raw XML -> XML string
/// (`notifications.ts:43-75`). The native adapter accepts the text forms a
/// fixture can express; no live SQLite driver is involved.
pub fn decode_payload(payload: &str) -> String {
    let t = payload.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with('<') {
        return t.to_string();
    }
    if t.split(',').all(|p| !p.trim().is_empty() && p.trim().chars().all(|c| c.is_ascii_digit())) {
        let bytes: Vec<u8> = t.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        return String::from_utf8_lossy(&bytes).into_owned();
    }
    t.to_string()
}

fn strip_tags(value: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut pending_space = false;
    for ch in value.chars() {
        if ch == '<' {
            in_tag = true;
            pending_space = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            if ch.is_whitespace() {
                if !pending_space {
                    out.push(' ');
                    pending_space = true;
                }
            } else {
                out.push(ch);
                pending_space = false;
            }
        }
    }
    out.trim().to_string()
}

fn unescape_xml(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        while let Some(&next) = chars.peek() {
            chars.next();
            if next == ';' {
                break;
            }
            entity.push(next);
            if entity.len() > 12 {
                break;
            }
        }
        let decoded = if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
        } else if let Some(dec) = entity.strip_prefix('#') {
            dec.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match entity.to_ascii_lowercase().as_str() {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => None,
            }
        };
        if let Some(c) = decoded {
            out.push(c);
        } else {
            out.push('&');
            out.push_str(&entity);
            out.push(';');
        }
    }
    out
}

/// Title = first `<text>`, body = second (`notifications.ts:98-118`). Tags
/// are stripped from the raw text first, then entities are unescaped.
pub fn parse_toast(xml: &str) -> Option<(String, String)> {
    let src = String::from(xml);
    let lower = src.to_ascii_lowercase();
    let mut parts: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<text") {
        let open_start = cursor + rel;
        let after = lower.as_bytes().get(open_start + 5).copied();
        if !matches!(after, Some(b' ') | Some(b'>') | Some(b'/' | b'\t' | b'\r' | b'\n')) {
            cursor = open_start + 5;
            continue;
        }
        let gt = match src[open_start..].find('>') {
            Some(g) => open_start + g + 1,
            None => break,
        };
        let close = match lower[gt..].find("</text>") {
            Some(c) => gt + c,
            None => break,
        };
        let cleaned = unescape_xml(&strip_tags(&src[gt..close]));
        if !cleaned.is_empty() {
            parts.push(cleaned);
        }
        cursor = close + 7;
    }
    if parts.is_empty() {
        return None;
    }
    let title: String = parts[0].chars().take(140).collect();
    let body: String = parts.get(1).map(|s| s.chars().take(220).collect()).unwrap_or_default();
    Some((title, body))
}

/// `src/main/notifications.ts:123-141`, same order and names.
const APP_NAMES: [(&str, &str); 23] = [
    ("whatsapp", "WhatsApp"),
    ("workbuddy", "WorkBuddy"),
    ("discord", "Discord"),
    ("telegram", "Telegram"),
    ("slack", "Slack"),
    ("spotify", "Spotify"),
    ("zunemusic", "Media"),
    ("mediaplayer", "Media"),
    ("media player", "Media"),
    ("outlook", "Outlook"),
    ("msteams", "Teams"),
    (".teams", "Teams"),
    ("zoom", "Zoom"),
    ("windowsstore", "Store"),
    ("brokerplugin", "Windows"),
    ("cloudexperiencehost", "Windows"),
    ("windows.shell", "Windows"),
    ("shellexperience", "Windows"),
    ("msedge", "Edge"),
    ("chrome", "Chrome"),
    ("firefox", "Firefox"),
    ("steam", "Steam"),
    ("nvidia", "NVIDIA"),
];

/// Friendly app name (`notifications.ts:120-152`).
pub fn friendly_app(aumid: &str) -> String {
    if aumid.is_empty() {
        return "Notifikasi".to_string();
    }
    let lower = aumid.to_ascii_lowercase();
    for (needle, name) in APP_NAMES {
        if lower.contains(needle) {
            return name.to_string();
        }
    }
    let base = aumid.split('!').next().unwrap_or("").split('_').next().unwrap_or("");
    let tail = base.split('.').filter(|s| !s.is_empty()).last().unwrap_or("");
    if tail.is_empty() { "Notifikasi".to_string() } else { tail.to_string() }
}

/// Windows FILETIME (100 ns ticks since 1601) -> epoch ms
/// (`notifications.ts:154-159`).
pub fn filetime_to_ms(value: &str) -> i64 {
    let n = value.trim().parse::<i128>().unwrap_or(0);
    if n <= 0 {
        return 0;
    }
    (n / 10_000 - 11_644_473_600_000i128) as i64
}

#[derive(Clone, Debug, Default)]
pub struct ToastAdapter {
    pub request: ToastRequest,
    pub rows: Vec<ToastRow>,
    pub last_id: Option<i128>,
    pub poll_count: usize,
    pub emitted: usize,
    pub last_parse: Option<ToastParseRecord>,
}

impl ToastAdapter {
    pub fn new(rows: Vec<ToastRow>) -> Self {
        Self { request: ToastRequest::default(), rows, ..Self::default() }
    }

    /// Seed the high-water mark for a probe. Production uses `poll`, which
    /// records the current max on its first call (`notifications.ts:204-217`).
    pub fn set_high_water(&mut self, id: &str) {
        self.last_id = id.trim().parse::<i128>().ok();
    }

    /// One deterministic poll. Returns newly arrived notices in ascending id
    /// order. The first poll records the high-water mark and replays nothing.
    pub fn poll(&mut self) -> Vec<ToastParseRecord> {
        self.poll_count += 1;
        let mut parsed_ids: Vec<(i128, &ToastRow)> = self
            .rows
            .iter()
            .filter_map(|row| row.id.trim().parse::<i128>().ok().map(|id| (id, row)))
            .collect();
        parsed_ids.sort_by(|a, b| a.0.cmp(&b.0));
        if self.last_id.is_none() {
            self.last_id = parsed_ids.last().map(|(id, _)| *id);
            return Vec::new();
        }
        let watermark = self.last_id.unwrap_or(0);
        let fresh: Vec<(i128, &ToastRow)> = parsed_ids
            .into_iter()
            .filter(|(id, _)| *id > watermark)
            .collect();
        if fresh.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (id, row) in fresh {
            self.last_id = Some(id);
            let aumid = row.aumid.clone();
            // Never echo the island's own notices back into itself.
            if aumid.to_ascii_lowercase().contains("aeolia") {
                continue;
            }
            let xml = decode_payload(&row.payload);
            let (title, body) = match parse_toast(&xml) {
                Some(v) => v,
                None => continue,
            };
            let record = ToastParseRecord {
                app: friendly_app(&aumid),
                title,
                body,
                aumid,
                at_ms: filetime_to_ms(&row.at),
                id: id.to_string(),
            };
            self.last_parse = Some(record.clone());
            self.emitted += 1;
            out.push(record);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Notice + banner queue (`renderer.ts:506-561`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: String,
    pub app: String,
    pub title: String,
    pub body: String,
    pub at_ms: i64,
    pub aumid: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerItem {
    pub app: String,
    pub title: String,
    pub body: String,
    pub tone: &'static str,
}

#[derive(Clone, Debug)]
pub struct BannerState {
    pub queue: VecDeque<BannerItem>,
    pub active: Option<BannerItem>,
    /// Counts down from `BANNER_MS` while a banner is visible.
    pub remaining_ms: u64,
    /// 350 ms after a banner hides, 400 ms while waiting for a banner-friendly state.
    pub gap_ms: u64,
    /// Titles actually shown, in order — the FIFO proof.
    pub shown: Vec<String>,
    /// `pill` (banner-friendly), `mini` or `open`.
    pub context: &'static str,
    /// A banner arriving in `mini` wakes the notch to pill for its duration.
    pub mini_awake: bool,
    pub shown_count: usize,
    pub hidden_count: usize,
}

impl Default for BannerState {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            active: None,
            remaining_ms: 0,
            gap_ms: 0,
            shown: Vec::new(),
            context: "pill",
            mini_awake: false,
            shown_count: 0,
            hidden_count: 0,
        }
    }
}

impl BannerState {
    fn banner_ok(&self) -> bool {
        self.context == "pill"
    }

    /// `renderer.ts:530-556`. The state check happens BEFORE `shift`, so an
    /// item is never lost while the island is mini or open.
    fn try_show(&mut self, allow_wake: bool) {
        if self.active.is_some() || self.gap_ms > 0 {
            return;
        }
        // island.ts:133-137 — a banner wakes the notch to pill, but only once
        // the 400 ms retry has elapsed (renderer.ts:535-537). An enqueue in
        // mini first waits; the retry tick performs the wake.
        if allow_wake && self.context == "mini" && !self.queue.is_empty() {
            self.context = "pill";
            self.mini_awake = true;
        }
        if !self.banner_ok() {
            if !self.queue.is_empty() {
                self.gap_ms = BANNER_NOT_READY_RETRY_MS;
            }
            return;
        }
        let Some(item) = self.queue.pop_front() else { return };
        self.shown.push(item.title.clone());
        self.shown_count += 1;
        self.active = Some(item);
        self.remaining_ms = BANNER_MS;
    }

    pub fn enqueue(&mut self, item: BannerItem) {
        self.queue.push_back(item);
        self.try_show(false);
    }

    pub fn tick(&mut self, elapsed_ms: u64) {
        // One timer phase per tick, mirroring the working tree's separate
        // setTimeout callbacks: a banner hides, THEN a gap elapses, THEN the
        // next banner appears. A long elapsed value never consumes several
        // phases in a single deterministic step.
        if let Some(active) = self.active.take() {
            self.remaining_ms = self.remaining_ms.saturating_sub(elapsed_ms);
            if self.remaining_ms == 0 {
                self.hidden_count += 1;
                self.gap_ms = BANNER_GAP_MS;
                if self.mini_awake {
                    // island.ts:139-150 — return to mini once the banner is over.
                    self.context = "mini";
                    self.mini_awake = false;
                }
            } else {
                self.active = Some(active);
            }
            return;
        }
        if self.gap_ms > 0 {
            self.gap_ms = self.gap_ms.saturating_sub(elapsed_ms);
            if self.gap_ms == 0 {
                self.try_show(true);
            }
        }
    }

    pub fn set_context(&mut self, context: &'static str) {
        self.context = context;
        if context == "open" {
            // renderer.ts:590-599 — an open card clears the pill overlay and
            // leaves queued notices waiting for the next pill state.
            self.active = None;
            self.remaining_ms = 0;
            self.gap_ms = 0;
            self.mini_awake = false;
            return;
        }
        if self.banner_ok() && self.active.is_none() && self.gap_ms == 0 {
            self.try_show(false);
        }
    }
}

// ---------------------------------------------------------------------------
// Open-state hint strip (`renderer.ts:563-606`) — 4200 ms and dismissal
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct HintState {
    pub text: String,
    pub visible: bool,
    pub remaining_ms: u64,
    pub dismissals: usize,
}

impl Default for HintState {
    fn default() -> Self {
        Self { text: String::new(), visible: false, remaining_ms: 0, dismissals: 0 }
    }
}

impl HintState {
    pub fn show(&mut self, app: &str, body: &str) {
        self.text = if app.is_empty() {
            body.to_string()
        } else if body.is_empty() {
            app.to_string()
        } else {
            format!("{app} · {body}")
        };
        self.visible = true;
        self.remaining_ms = HINT_MS;
    }

    pub fn tick(&mut self, elapsed_ms: u64) {
        if !self.visible {
            return;
        }
        self.remaining_ms = self.remaining_ms.saturating_sub(elapsed_ms);
        if self.remaining_ms == 0 {
            self.visible = false;
            self.text.clear();
        }
    }

    pub fn dismiss(&mut self) {
        self.visible = false;
        self.text.clear();
        self.remaining_ms = 0;
        self.dismissals += 1;
    }
}

// ---------------------------------------------------------------------------
// Service bar (`renderer.ts:608-637`, `index.html:198-203`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceBarState {
    pub visible: bool,
    pub tone: &'static str,
    pub text: String,
    pub resume_label: &'static str,
    pub dismiss_label: &'static str,
    pub resume_hidden: bool,
    pub dismiss_hidden: bool,
}

impl Default for ServiceBarState {
    fn default() -> Self {
        Self {
            visible: false,
            tone: "ok",
            text: String::new(),
            resume_label: SERVICE_RESUME_LABEL,
            dismiss_label: SERVICE_DISMISS_LABEL,
            resume_hidden: true,
            dismiss_hidden: true,
        }
    }
}

/// `renderExtras` — `svcBar.hidden = !(meeting || offline || offer)`.
pub fn service_bar(
    meeting: bool,
    meeting_mic_button: bool,
    meeting_app: &str,
    online: bool,
    offer: bool,
) -> ServiceBarState {
    let meeting = meeting && meeting_mic_button;
    let offline = !online;
    let visible = meeting || offline || offer;
    let tone = if meeting { "meeting" } else if offline { "offline" } else { "ok" };
    let text = if offline {
        SERVICE_OFFLINE.to_string()
    } else if meeting {
        if meeting_app.is_empty() {
            format!("{SERVICE_MEETING_PREFIX}{SERVICE_MEETING_SUFFIX}")
        } else {
            format!("{SERVICE_MEETING_PREFIX} · {meeting_app}{SERVICE_MEETING_SUFFIX}")
        }
    } else {
        SERVICE_RESUME.to_string()
    };
    ServiceBarState {
        visible,
        tone,
        text,
        resume_label: SERVICE_RESUME_LABEL,
        dismiss_label: SERVICE_DISMISS_LABEL,
        resume_hidden: !offer || offline,
        dismiss_hidden: !offer,
    }
}

// ---------------------------------------------------------------------------
// Notice open/reply — focus intent, no clipboard and no auto-paste
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeVia {
    Aumid,
    Protocol,
    None,
}

impl NoticeVia {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Aumid => "aumid",
            Self::Protocol => "protocol",
            Self::None => "none",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FocusIntent {
    pub app: String,
    pub via: NoticeVia,
    /// `shell:AppsFolder\\<aumid>` or the app protocol URL. It is recorded,
    /// never auto-pasted into a chat.
    pub target: String,
    /// The OS accepted the command. That is NOT a verified foreground change.
    pub accepted: bool,
    /// Native fixtures simulate the focus: never claim a real transition.
    pub simulated: bool,
    pub focused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeLaunchResult {
    pub ok: bool,
    pub app: String,
    pub via: NoticeVia,
    pub target: String,
    pub launched: bool,
    pub focused: bool,
    pub code: &'static str,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeReplyResult {
    pub launch: NoticeLaunchResult,
    pub hint: String,
}

/// Whole-token app match with an optional AUMID fallback
/// (`noticeLaunch.ts:82-117`).
fn tokens(value: &str) -> Vec<String> {
    value
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn matches_tokens(parts: &[String], phrase: &str) -> bool {
    let wanted = tokens(phrase);
    if wanted.is_empty() || wanted.len() > parts.len() {
        return false;
    }
    (0..=parts.len() - wanted.len()).any(|i| wanted.iter().enumerate().all(|(j, w)| &parts[i + j] == w))
}

const TARGETS: [(&str, &str, &[&str], &[&str]); 8] = [
    ("whatsapp", "whatsapp://", &["whatsapp"], &["whatsapp"]),
    ("discord", "discord://", &["discord"], &["discord"]),
    ("telegram", "tg://", &["telegram"], &["telegram"]),
    ("zoom", "zoommtg://", &["zoom", "zoom meeting"], &["zoom"]),
    ("teams", "msteams://", &["teams", "microsoft teams", "ms teams", "ms-teams"], &["teams", "msteams"]),
    ("gmail", "https://mail.google.com", &["gmail", "google mail"], &["gmail"]),
    ("outlook", "msoutlook://", &["outlook", "microsoft outlook"], &["outlook"]),
    ("slack", "slack://", &["slack"], &["slack"]),
];

fn valid_aumid(aumid: &str) -> bool {
    !aumid.is_empty()
        && aumid.len() <= 200
        && aumid.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '!' | '-'))
}

pub fn match_key(app: &str, aumid: &str) -> Option<&'static str> {
    let parts = tokens(app);
    for (key, _, aliases, _) in TARGETS {
        let mut names: Vec<&str> = vec![key];
        names.extend_from_slice(aliases);
        if names.iter().any(|name| matches_tokens(&parts, name)) {
            return Some(key);
        }
    }
    if !valid_aumid(aumid) {
        return None;
    }
    let lower = aumid.to_ascii_lowercase();
    for (key, _, _, patterns) in TARGETS {
        if patterns.iter().any(|p| lower.contains(p)) {
            return Some(key);
        }
    }
    None
}

fn target_url(key: &str, aumid: &str) -> (String, NoticeVia) {
    let Some((_, protocol, _, patterns)) = TARGETS.iter().find(|(k, ..)| *k == key) else {
        return (String::new(), NoticeVia::None);
    };
    if valid_aumid(aumid) && patterns.iter().any(|p| aumid.to_ascii_lowercase().contains(p)) {
        (format!("shell:AppsFolder\\{aumid}"), NoticeVia::Aumid)
    } else {
        ((*protocol).to_string(), NoticeVia::Protocol)
    }
}

#[derive(Clone, Debug)]
pub struct LaunchAdapter {
    /// `noticeOpenLinks` from Settings. Disabled reports an honest denial.
    pub enabled: bool,
    /// Fixture answer for "the OS accepted the command".
    pub focus_accepted: bool,
    /// Native build has no verified foreground source: always false.
    pub verified_focus: bool,
    pub intents: Vec<FocusIntent>,
    pub reply_calls: usize,
    /// No clipboard write and no protocol auto-paste, ever.
    pub clipboard_writes: usize,
    pub auto_pastes: usize,
}

impl Default for LaunchAdapter {
    fn default() -> Self {
        Self {
            enabled: true,
            focus_accepted: true,
            verified_focus: false,
            intents: Vec::new(),
            reply_calls: 0,
            clipboard_writes: 0,
            auto_pastes: 0,
        }
    }
}

impl LaunchAdapter {
    pub fn open(&mut self, app: &str, aumid: &str) -> NoticeLaunchResult {
        let app = app.trim().to_string();
        if !self.enabled {
            return NoticeLaunchResult {
                ok: false,
                app,
                via: NoticeVia::None,
                target: String::new(),
                launched: false,
                focused: false,
                code: "disabled",
                error: DISABLED.to_string(),
            };
        }
        let Some(key) = match_key(&app, aumid) else {
            return NoticeLaunchResult {
                ok: false,
                app,
                via: NoticeVia::None,
                target: String::new(),
                launched: false,
                focused: false,
                code: "unknown-app",
                error: UNKNOWN.to_string(),
            };
        };
        let (target, via) = target_url(key, aumid);
        let accepted = self.focus_accepted;
        let focused = self.verified_focus && accepted;
        self.intents.push(FocusIntent {
            app: app.clone(),
            via: via.clone(),
            target: target.clone(),
            accepted,
            simulated: true,
            focused,
        });
        if !accepted {
            return NoticeLaunchResult {
                ok: false,
                app,
                via,
                target,
                launched: false,
                focused,
                code: "launch-failed",
                error: LAUNCH_FAILED.to_string(),
            };
        }
        NoticeLaunchResult {
            ok: true,
            app,
            via,
            target,
            launched: true,
            focused,
            code: "none",
            error: String::new(),
        }
    }

    /// `noticeLaunch.ts:196-215` — `text` is deliberately unused. Reply only
    /// opens the source app; the user types and sends there.
    pub fn reply(&mut self, app: &str, aumid: &str) -> NoticeReplyResult {
        self.reply_calls += 1;
        let launch = self.open(app, aumid);
        let hint = if !launch.ok {
            if launch.error.is_empty() { LAUNCH_FAILED } else { &launch.error }.to_string()
        } else if launch.focused {
            REPLY_HINT.to_string()
        } else {
            REPLY_UNFOCUSED.to_string()
        };
        NoticeReplyResult { launch, hint }
    }
}

// ---------------------------------------------------------------------------
// Canonical notification state + deterministic intents
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct ServiceFixture {
    #[serde(default)]
    pub meeting: bool,
    /// Working-tree default `meetingMicButton: true` (`settings.ts`).
    #[serde(default = "default_online")]
    pub meeting_mic_button: bool,
    #[serde(default)]
    pub meeting_app: String,
    #[serde(default = "default_online")]
    pub online: bool,
    #[serde(default)]
    pub resume_offer: bool,
}

fn default_online() -> bool {
    true
}

impl Default for ServiceFixture {
    fn default() -> Self {
        Self {
            meeting: false,
            meeting_mic_button: true,
            meeting_app: String::new(),
            online: true,
            resume_offer: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct NotificationFixture {
    /// Rows supplied to the injectable toast adapter (no live database).
    #[serde(default)]
    pub toasts: Vec<ToastRow>,
    /// Probe-only high-water seed. Production `poll()` records the current max
    /// on its first pass and replays nothing (`notifications.ts:204-217`).
    /// Fixtures set `"0"` to replay their rows as newly arrived.
    #[serde(default)]
    pub high_water: Option<String>,
    #[serde(default = "default_true")]
    pub notice_open_links: bool,
    #[serde(default = "default_true")]
    pub focus_accepted: bool,
    #[serde(default)]
    pub service: ServiceFixture,
    #[serde(default)]
    pub meeting: bool,
    #[serde(default)]
    pub meeting_app: String,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeIntent {
    /// One pass of the injectable toast adapter (no live DB).
    PollToasts,
    /// Advance banner and hint timers by N deterministic milliseconds.
    Tick(u64),
    /// Set the banner-friendly island context: pill / mini / open.
    BannerContext(&'static str),
    /// Open the newest notice through the focus adapter.
    NoticeOpen,
    /// Reply to the newest notice (opens the app; never inline).
    NoticeReply,
    /// Show the 4200 ms open-state hint strip.
    HintShow,
    /// Dismiss the open hint strip.
    HintDismiss,
    /// Clear all notices (`clearNotices`).
    NoticesClear,
    /// Simulate `noticeOpenLinks` denied (honest permission case).
    DisableLinks,
}

impl NoticeIntent {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "PollToasts" => Some(Self::PollToasts),
            "NoticeOpen" => Some(Self::NoticeOpen),
            "NoticeReply" => Some(Self::NoticeReply),
            "HintShow" => Some(Self::HintShow),
            "HintDismiss" => Some(Self::HintDismiss),
            "NoticesClear" => Some(Self::NoticesClear),
            "DisableLinks" => Some(Self::DisableLinks),
            _ => {
                if let Some(ms) = value.strip_prefix("Tick(").and_then(|r| r.strip_suffix(')')) {
                    return ms.parse::<u64>().ok().map(Self::Tick);
                }
                value
                    .strip_prefix("BannerContext(")
                    .and_then(|r| r.strip_suffix(')'))
                    .and_then(|ctx| match ctx {
                        "pill" => Some(Self::BannerContext("pill")),
                        "mini" => Some(Self::BannerContext("mini")),
                        "open" => Some(Self::BannerContext("open")),
                        _ => None,
                    })
            }
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::PollToasts => "PollToasts".to_string(),
            Self::Tick(ms) => format!("Tick({ms})"),
            Self::BannerContext(c) => format!("BannerContext({c})"),
            Self::NoticeOpen => "NoticeOpen".to_string(),
            Self::NoticeReply => "NoticeReply".to_string(),
            Self::HintShow => "HintShow".to_string(),
            Self::HintDismiss => "HintDismiss".to_string(),
            Self::NoticesClear => "NoticesClear".to_string(),
            Self::DisableLinks => "DisableLinks".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NotificationState {
    pub notices: Vec<Notice>,
    pub banner: BannerState,
    pub hint: HintState,
    pub service: ServiceBarState,
    pub adapter: ToastAdapter,
    pub launch: LaunchAdapter,
    pub last_open: Option<NoticeLaunchResult>,
    pub last_reply: Option<NoticeReplyResult>,
    pub arrivals: usize,
    /// `main.ts:582-587` — notices are never held, meeting or not.
    pub held_during_meeting: bool,
    pub meeting: bool,
    pub meeting_app: String,
    notice_seq: usize,
}

impl Default for NotificationState {
    fn default() -> Self {
        Self {
            notices: Vec::new(),
            banner: BannerState::default(),
            hint: HintState::default(),
            service: ServiceBarState::default(),
            adapter: ToastAdapter::default(),
            launch: LaunchAdapter::default(),
            last_open: None,
            last_reply: None,
            arrivals: 0,
            held_during_meeting: false,
            meeting: false,
            meeting_app: String::new(),
            notice_seq: 0,
        }
    }
}

impl NotificationState {
    pub fn load_fixture(&mut self, fixture: &NotificationFixture) {
        self.adapter = ToastAdapter::new(fixture.toasts.clone());
        if let Some(mark) = &fixture.high_water {
            self.adapter.set_high_water(mark);
        }
        self.launch.enabled = fixture.notice_open_links;
        self.launch.focus_accepted = fixture.focus_accepted;
        self.meeting = fixture.meeting || fixture.service.meeting;
        self.meeting_app = if fixture.meeting_app.is_empty() {
            fixture.service.meeting_app.clone()
        } else {
            fixture.meeting_app.clone()
        };
        self.service = service_bar(
            self.meeting,
            fixture.service.meeting_mic_button,
            &self.meeting_app,
            fixture.service.online,
            fixture.service.resume_offer,
        );
        self.held_during_meeting = false;
    }

    fn push_notice(&mut self, app: String, title: String, body: String, at_ms: i64, aumid: String) {
        self.notice_seq += 1;
        self.arrivals += 1;
        let notice = Notice {
            id: format!("notice-{}", self.notice_seq),
            app: app.clone(),
            title: if title.is_empty() { app.clone() } else { title.clone() },
            body,
            at_ms,
            aumid,
        };
        // Working-tree behavior: every notice lands, even during a meeting.
        self.notices.insert(0, notice.clone());
        self.notices.truncate(MAX_NOTICES);
        self.banner.enqueue(BannerItem {
            app,
            title: notice.title,
            body: notice.body,
            tone: "notice",
        });
    }

    pub fn apply(&mut self, intent: NoticeIntent) {
        match intent {
            NoticeIntent::PollToasts => {
                let records = self.adapter.poll();
                for record in records {
                    self.push_notice(
                        record.app,
                        record.title,
                        record.body,
                        record.at_ms,
                        record.aumid,
                    );
                }
            }
            NoticeIntent::Tick(ms) => {
                self.banner.tick(ms);
                self.hint.tick(ms);
            }
            NoticeIntent::BannerContext(context) => self.banner.set_context(context),
            NoticeIntent::NoticeOpen => {
                if let Some(notice) = self.notices.first() {
                    let result = self.launch.open(&notice.app, &notice.aumid);
                    self.last_open = Some(result);
                }
            }
            NoticeIntent::NoticeReply => {
                if let Some(notice) = self.notices.first() {
                    let result = self.launch.reply(&notice.app, &notice.aumid);
                    self.last_reply = Some(result);
                }
            }
            NoticeIntent::HintShow => {
                if let Some(notice) = self.notices.first() {
                    self.hint.show(&notice.app, &notice.body);
                }
            }
            NoticeIntent::HintDismiss => self.hint.dismiss(),
            NoticeIntent::NoticesClear => self.notices.clear(),
            NoticeIntent::DisableLinks => self.launch.enabled = false,
        }
    }

    /// Running edge-triggered meeting banner (`renderer.ts:660-668`). Kept as
    /// a separate method so no notice arrival depends on meeting state.
    pub fn meeting_rising_edge(&mut self, app: &str) {
        let app = if app.is_empty() { "rapat" } else { app };
        self.banner.enqueue(BannerItem {
            app: app.to_string(),
            title: MEETING_BANNER_TITLE.to_string(),
            body: format!("{app}{MEETING_BANNER_SUFFIX}"),
            tone: "meeting",
        });
    }

    /// Exact, immutable notification view. Arrays are joined with `>` in
    /// insertion order so the fingerprint proves FIFO and stable row order.
    pub fn fingerprint(&self) -> Vec<String> {
        let banner = &self.banner;
        let active = banner.active.as_ref();
        let active_title = active.map(|i| i.title.as_str()).unwrap_or("-");
        let active_body = active.map(|i| i.body.as_str()).unwrap_or("");
        let active_tone = active.map(|i| i.tone).unwrap_or("-");
        let shown = banner.shown.join(">");
        let queued = banner.queue.iter().map(|i| i.title.as_str()).collect::<Vec<_>>().join(">");
        let parse = self
            .adapter
            .last_parse
            .as_ref()
            .map(|p| format!("{}|{}|{}|{}|{}|{}", p.app, p.title, p.body, p.aumid, p.at_ms, p.id))
            .unwrap_or_default();
        let titles = self.notices.iter().map(|n| n.title.as_str()).collect::<Vec<_>>().join(">");
        let open = self.last_open.as_ref();
        let launch = match open {
            Some(r) => format!(
                "ok={}|via={}|target={}|launched={}|focused={}|code={}|error={}",
                r.ok,
                r.via.label(),
                r.target,
                r.launched,
                r.focused,
                r.code,
                r.error
            ),
            None => "ok=-|via=none|target=|launched=false|focused=false|code=none|error=".to_string(),
        };
        let reply = self
            .last_reply
            .as_ref()
            .map(|r| r.hint.as_str())
            .unwrap_or("");
        vec![
            format!(
                "banner|active={}|title={}|body={}|tone={}|remaining={}|shown={}|queued={}|context={}|mini_awake={}|width_extra={}",
                active.is_some(),
                active_title,
                active_body,
                active_tone,
                banner.remaining_ms,
                shown,
                queued,
                banner.context,
                banner.mini_awake,
                BANNER_EXTRA
            ),
            format!(
                "hint|visible={}|text={}|remaining={}|dismissals={}",
                self.hint.visible, self.hint.text, self.hint.remaining_ms, self.hint.dismissals
            ),
            format!(
                "service|visible={}|tone={}|text={}|resume={}|dismiss={}|resume_hidden={}|dismiss_hidden={}",
                self.service.visible,
                self.service.tone,
                self.service.text,
                self.service.resume_label,
                self.service.dismiss_label,
                self.service.resume_hidden,
                self.service.dismiss_hidden
            ),
            format!(
                "notices|count={}|titles={}|empty={}|hint={}|static_hint={}|clear={}|open_title={}|open_aria={}|reply_label={}|reply_aria={}",
                self.count_text(),
                titles,
                if self.notices.is_empty() { NOTICES_EMPTY } else { "" },
                NOTICES_HINT,
                NOTICES_STATIC_HINT,
                CLEAR_LABEL,
                OPEN_TITLE,
                OPEN_ARIA_PREFIX,
                REPLY_LABEL,
                REPLY_ARIA_SUFFIX
            ),
            format!(
                "toast|request={}|limit={}|read_only={}|live_db={}|parse={}|emitted={}|polls={}",
                self.adapter.request.sql,
                self.adapter.request.limit,
                self.adapter.request.read_only,
                self.adapter.request.live_db_used,
                parse,
                self.adapter.emitted,
                self.adapter.poll_count
            ),
            format!(
                "launch|{}|open_feedback={}|simulated={}|clipboard_writes={}|auto_pastes={}|intents={}",
                launch,
                OPEN_FOCUSED_FEEDBACK,
                self.launch.intents.iter().all(|i| i.simulated),
                self.launch.clipboard_writes,
                self.launch.auto_pastes,
                self.launch.intents.len()
            ),
            format!(
                "reply|hint={}|inline_reply=false|clipboard_writes={}|auto_pastes={}|reply_calls={}",
                reply, self.launch.clipboard_writes, self.launch.auto_pastes, self.launch.reply_calls
            ),
            format!(
                "meeting|active={}|held={}|arrivals={}",
                self.meeting, self.held_during_meeting, self.arrivals
            ),
        ]
    }

    pub fn count_text(&self) -> String {
        format!("{}{NOTICE_COUNT_SUFFIX}", self.notices.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(id: &str, aumid: &str, title: &str, body: &str) -> ToastRow {
        let xml = format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{title}</text><text>{body}</text></binding></visual></toast>"
        );
        ToastRow {
            id: id.to_string(),
            aumid: aumid.to_string(),
            at: "134000000000000000".to_string(),
            payload: xml,
        }
    }

    #[test]
    fn toast_parse_contract_matches_working_tree() {
        let xml = "<toast><binding><text>Pesan &lt;aktif&gt;</text><text>Halo <b>&amp; dunia</b></text></binding></toast>";
        assert_eq!(parse_toast(xml), Some(("Pesan <aktif>".into(), "Halo & dunia".into())));
        assert_eq!(parse_toast("<toast><text>x</text></toast>"), Some(("x".into(), String::new())));
        assert_eq!(parse_toast("<toast/>"), None);
        let bytes = "60,116,111,97,115,116".to_string();
        assert_eq!(decode_payload(&bytes), "<toast");
        assert_eq!(friendly_app("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"), "WhatsApp");
        assert_eq!(friendly_app(""), "Notifikasi");
    }

    #[test]
    fn toast_adapter_records_high_water_mark_and_parses_fresh_rows() {
        let mut adapter = ToastAdapter::new(vec![
            toast("1", "5319275A.WhatsAppDesktop!App", "A", "body a"),
            toast("2", "Discord", "B", "body b"),
        ]);
        assert_eq!(adapter.poll().len(), 0); // high-water mark, no replay
        assert_eq!(adapter.poll_count, 1);
        adapter.set_high_water("0"); // probe replays history deterministically
        let fresh = adapter.poll();
        assert_eq!(fresh.len(), 2);
        assert_eq!(fresh[0].title, "A");
        assert_eq!(fresh[1].title, "B");
        assert_eq!(fresh[0].app, "WhatsApp");
        assert_eq!(adapter.request.sql, TOAST_SQL);
        assert!(!adapter.request.live_db_used);
    }

    #[test]
    fn banner_is_fifo_timed_and_returns_to_mini_after_wake() {
        let mut banner = BannerState::default();
        banner.set_context("mini");
        banner.enqueue(BannerItem { app: "A".into(), title: "A".into(), body: "a".into(), tone: "notice" });
        banner.enqueue(BannerItem { app: "B".into(), title: "B".into(), body: "b".into(), tone: "notice" });
        assert!(banner.active.is_none());
        assert_eq!(banner.mini_awake, false);
        banner.tick(400); // retry elapsed -> wake to pill and show "A"
        assert_eq!(banner.active.as_ref().unwrap().title, "A");
        assert_eq!(banner.mini_awake, true);
        banner.tick(BANNER_MS); // banner over -> notch returns to mini
        assert_eq!(banner.context, "mini");
        assert_eq!(banner.mini_awake, false);
        assert_eq!(banner.shown, vec!["A"]);
        assert_eq!(banner.queue.len(), 1); // "B" waits for the next pill state
    }

    #[test]
    fn open_is_honest_and_reply_never_writes_clipboard_or_pastes() {
        let mut launch = LaunchAdapter::default();
        let open = launch.open("WhatsApp", "5319275A.WhatsAppDesktop!App");
        assert!(open.ok);
        assert_eq!(open.via, NoticeVia::Aumid);
        assert!(!open.focused); // simulated, never a real foreground claim
        assert!(launch.intents[0].simulated);
        let reply = launch.reply("WhatsApp", "5319275A.WhatsAppDesktop!App");
        assert_eq!(reply.hint, REPLY_UNFOCUSED);
        assert_eq!(launch.clipboard_writes, 0);
        assert_eq!(launch.auto_pastes, 0);

        let mut denied = LaunchAdapter::default();
        denied.enabled = false;
        let result = denied.open("WhatsApp", "");
        assert_eq!(result.code, "disabled");
        assert_eq!(result.error, DISABLED);
        let mut unknown = LaunchAdapter::default();
        assert_eq!(unknown.open("Mystery", "").code, "unknown-app");
    }

    #[test]
    fn hint_is_4200ms_and_dismissal_clears_it() {
        let mut hint = HintState::default();
        hint.show("WhatsApp", "halo");
        assert_eq!(hint.text, "WhatsApp · halo");
        assert_eq!(hint.remaining_ms, HINT_MS);
        hint.tick(HINT_MS);
        assert!(!hint.visible);
        assert!(hint.text.is_empty());
        hint.show("A", "b");
        hint.dismiss();
        assert_eq!(hint.dismissals, 1);
        assert!(!hint.visible);
    }

    #[test]
    fn service_bar_strings_match_working_tree() {
        assert_eq!(service_bar(false, true, "", false, false).text, SERVICE_OFFLINE);
        assert_eq!(service_bar(true, true, "Zoom", true, false).text, "Meeting mode · Zoom. Notifikasi tetap masuk.");
        assert_eq!(service_bar(false, true, "", true, true).text, SERVICE_RESUME);
        assert!(!service_bar(false, true, "", true, false).visible);
    }
}
