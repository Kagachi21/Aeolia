//! Media, lyrics, colors and prayer audio for the native runtime (issue #18).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * media detection (window titles, no SMTC): `src/main/media.ts:1-57`,
//!     `src/main/activeWindow.ts:209-239`
//!   * Pill marquee consumer: `src/renderer/renderer.ts:314-332,1646-1699`
//!   * LRC fetch / parse / offset / speed / progress: `src/main/lyrics.ts:1-63`,
//!     `src/renderer/panels.ts:621-778,896-898`
//!   * Music card colors: `src/main/musicColors.ts:1-250`,
//!     `src/renderer/renderer.ts:1571-1665`
//!   * adhan / beep / worship trigger: `src/renderer/panels.ts:227-258,483-619`
//!   * Music / Sholat panel strings: `src/renderer/index.html:221-279,306-329`
//!
//! Every value is pure and fixture-driven (ADR-0004/ADR-0005). No live network,
//! no WebAudio/file playback and no OS media session is read: the recorded
//! lrclib / iTunes request contracts are supplied by deterministic fixtures and
//! every unsupported audio capability is reported honestly.

use crate::clock::ClockSnapshot;
use crate::settings::CoreSettings;
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Exact working-tree constants
// ---------------------------------------------------------------------------

pub const NO_SONG: &str = "Tidak ada lagu";
pub const NO_PLAYER: &str = "Putar musik di pemutar mana pun";
pub const MEDIA_PLAYER: &str = "Pemutar media";
pub const LYRICS_HEADING: &str = "Lyrics";
pub const LYRICS_META_EMPTY: &str = "Belum ada lirik";
pub const LYRICS_EMPTY_MANUAL: &str = "Belum ada lirik. Tempel teks LRC di Settings > Music, lalu tekan Mulai bersamaan dengan lagu.";
pub const LYRICS_EMPTY_AUTO: &str =
    "Lirik tidak ditemukan untuk lagu ini · tempel manual di Settings > Music.";
pub const LYRIC_STATE_STOPPED: &str = "Berhenti";
pub const LYRIC_STATE_PAUSED: &str = "Jeda";
pub const LYRIC_STATE_PLAYING: &str = "Berputar";
pub const LYRIC_PLAY_START: &str = "Mulai";
pub const LYRIC_PLAY_RESUME: &str = "Lanjut";
pub const LYRIC_RESET: &str = "Ulang";
pub const LYRICS_HINT: &str = "Tempel lirik berformat LRC di Settings > Music. Windows tidak membuka posisi lagu, jadi tekan Mulai bersamaan dengan lagu; kecepatan dan geseran waktu mengatur sinkronnya.";
pub const PROGRESS_TITLE: &str =
    "Progress mengikuti lirik LRC. Tambahkan lirik di Settings > Music.";

pub const LRC_API_BASE: &str = "https://lrclib.net/api";
pub const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
pub const ITUNES_ARTWORK_UPGRADE: &str = "/100x100bb.jpg -> /300x300bb.jpg";
pub const AUDIO_NATIVE_NOTE: &str =
    "no WebAudio/file playback in native build; audio outcome reported honestly";
pub const SMTC_NOTE: &str = "SMTC not available in native build; media is window-title fixture only";

pub const ADHAN_NOTIFY_TITLE: &str = "Waktu ibadah";
pub const ADHAN_BEEP_HZ: u32 = 740;
pub const AUDIO_TEST_HZ: u32 = 660;
pub const PRAYER_HINT: &str = "Perkiraan astronomis (Fajr 20°, Isha 18°). Bukan jadwal resmi Kemenag; untuk ibadah gunakan sumber resmi.";
pub const CUSTOM_HINT: &str =
    "Jadwal ibadah Anda sendiri. Atur hari, jam, dan nama di Settings > Worship.";
pub const NO_SCHEDULE: &str = "Belum ada jadwal. Tambahkan di Settings > Worship.";
pub const ADHAN_FILE_FILTER: &str = "mp3, wav, ogg, m4a, flac";

pub const PRAYER_NAMES: [&str; 5] = ["Subuh", "Dzuhur", "Ashar", "Maghrib", "Isya"];

/// Nine cities from `src/renderer/panels.ts:108-118` (lat, lng, UTC offset).
pub const CITIES: [(&str, f64, f64, f64); 9] = [
    ("Jakarta", -6.2088, 106.8456, 7.0),
    ("Bandung", -6.9175, 107.6191, 7.0),
    ("Surabaya", -7.2575, 112.7521, 7.0),
    ("Yogyakarta", -7.7956, 110.3695, 7.0),
    ("Semarang", -6.9667, 110.4167, 7.0),
    ("Medan", 3.5952, 98.6722, 7.0),
    ("Makassar", -5.1477, 119.4327, 8.0),
    ("Denpasar", -8.65, 115.2167, 8.0),
    ("Banda Aceh", 5.5483, 95.3238, 7.0),
];

/// Exact `FALLBACK_PALETTES` from `src/renderer/renderer.ts:1573-1580`.
pub const FALLBACK_PALETTES: [(&str, &str, &str); 6] = [
    ("#8a3b2a", "#6b2350", "#241436"), // g0 sunset -> plum
    ("#2a6a8a", "#253c78", "#161c3c"), // g1 cyan -> navy
    ("#8a6c2e", "#7a3a20", "#2f1512"), // g2 gold -> rust
    ("#3a7a48", "#1f5c42", "#11291f"), // g3 green -> forest
    ("#6a3f8a", "#432a86", "#1b123c"), // g4 lilac -> indigo
    ("#2a7a7a", "#1f4278", "#101f38"), // g5 teal -> blue
];

// ---------------------------------------------------------------------------
// Pure detector — src/main/media.ts (no SMTC read)
// ---------------------------------------------------------------------------

const PLAYERS: [&str; 12] = [
    "spotify.exe", "music.ui.exe", "foobar2000.exe", "vlc.exe", "aimp.exe",
    "wmplayer.exe", "itunes.exe", "tidal.exe", "deezer.exe", "youtube music.exe",
    "applemusic.exe", "qobuz.exe",
];
const SERVICES: [&str; 12] = [
    "youtube music", "youtube", "spotify", "soundcloud", "deezer", "tidal",
    "apple music", "bandcamp", "mixcloud", "pandora", "last.fm", "bilibili",
];
const HOME_TITLES: [&str; 9] = [
    "youtube", "spotify", "soundcloud", "deezer", "tidal", "apple music",
    "music", "web player", "home",
];

/// The working-tree separator regex is `\s+[-–—|]\s+`: a dash only counts
/// when it is surrounded by whitespace, so "Lo-fi - Artist" keeps the hyphen
/// inside the song name. Scanning bytes is enough because the separators are
/// ASCII and multibyte title text is copied verbatim.
fn split_title_parts(raw: &str) -> Vec<String> {
    let bytes = raw.as_bytes();
    let mut parts: Vec<String> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let tail = raw.get(i..).unwrap_or("");
        let is_sep = matches!(bytes[i], b'-' | b'|')
            || tail.starts_with('\u{2013}')
            || tail.starts_with('\u{2014}');
        if is_sep {
            let before = i > 0 && bytes[i - 1].is_ascii_whitespace();
            let after = if tail.starts_with('\u{2013}') || tail.starts_with('\u{2014}') {
                let n = '\u{2013}'.len_utf8();
                i + n < bytes.len() && bytes[i + n].is_ascii_whitespace()
            } else {
                i + 1 < bytes.len() && bytes[i + 1].is_ascii_whitespace()
            };
            if before && after {
                parts.push(raw[start..i].trim().to_string());
                start = if tail.starts_with('\u{2013}') || tail.starts_with('\u{2014}') {
                    i + '\u{2013}'.len_utf8() + 1
                } else {
                    i + 2
                };
                i = start;
                continue;
            }
        }
        i += 1;
    }
    parts.push(raw[start..].trim().to_string());
    parts
}

/// Portable equivalent of `trackFromTitle` (`media.ts:16-26`): cut at the
/// FIRST service marker after a separator so "Song - Artist - YouTube" keeps
/// both title parts, and bare service home tabs are not a track.
pub fn track_from_title(raw: &str) -> Option<String> {
    let parts = split_title_parts(raw);
    if parts.len() < 2 {
        return None;
    }
    let service_index = parts.iter().enumerate().skip(1).find_map(|(i, part)| {
        let low = part.to_lowercase();
        if SERVICES.iter().any(|s| low.contains(s)) { Some(i) } else { None }
    })?;
    if service_index < 1 {
        return None;
    }
    let track = parts[..service_index].join(" - ");
    let track = track.trim();
    if track.len() < 2 || HOME_TITLES.iter().any(|h| h.eq_ignore_ascii_case(track)) {
        return None;
    }
    Some(track.chars().take(120).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    pub playing: bool,
    pub title: String,
}

/// Portable equivalent of `detectMedia` (`media.ts:28-46`).
pub fn detect_media(windows: &[MediaWindowFixture]) -> MediaState {
    let mut player_name = String::new();
    let mut player_title = String::new();
    for row in windows {
        if !row.title.is_empty() {
            if let Some(track) = track_from_title(&row.title) {
                return MediaState { playing: true, title: track };
            }
        }
        if PLAYERS.iter().any(|p| p.eq_ignore_ascii_case(&row.process)) {
            player_name = row.process.trim_end_matches(".exe").to_string();
            if !row.title.is_empty() {
                player_title = row.title.clone();
            }
        }
    }
    if !player_name.is_empty() {
        let label = if player_title.is_empty() {
            let mut chars = player_name.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => player_name.clone(),
            }
        } else {
            player_title
        };
        return MediaState { playing: true, title: label.chars().take(120).collect() };
    }
    MediaState::default()
}

/// `src/main/lyrics.ts:10-16`: split "Artist - Song" on the first " - ".
pub fn track_parts(media_title: &str) -> (String, String) {
    let t = media_title.trim();
    if let Some(i) = t.find(" - ") {
        if i > 0 {
            return (t[i + 3..].trim().to_string(), t[..i].trim().to_string());
        }
    }
    (t.to_string(), String::new())
}

// ---------------------------------------------------------------------------
// Lyrics — fetch contract + deterministic parse
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct LrcResultFixture {
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
}

/// `src/main/lyrics.ts:21-33`: synced LRC wins; else the first non-empty plain
/// lyric. A synced string without `[` is treated as plain text.
pub fn pick_synced(results: &[LrcResultFixture]) -> Option<String> {
    let mut plain: Option<String> = None;
    for row in results {
        if let Some(s) = &row.synced_lyrics {
            if s.contains('[') {
                return Some(s.clone());
            }
        }
        if plain.is_none() {
            if let Some(p) = &row.plain_lyrics {
                let p = p.trim();
                if !p.is_empty() {
                    plain = Some(p.to_string());
                }
            }
        }
    }
    plain
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    /// Seconds on the lyric timeline.
    pub at: f64,
    pub text: String,
}

/// `src/renderer/panels.ts:650-674`. Multiple stamps per line, metadata lines
/// ignored, plain text scrolls one line every 4 s.
pub fn parse_lyrics(raw: &str) -> Vec<LyricLine> {
    let mut out: Vec<LyricLine> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    for line in raw.split('\n') {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let stamps = find_stamps(text);
        if stamps.is_empty() {
            if !is_metadata(text) {
                plain.push(text.to_string());
            }
            continue;
        }
        let last = stamps.last().expect("non-empty");
        let body = text[last.end..].trim().to_string();
        for stamp in &stamps {
            out.push(LyricLine { at: stamp.at, text: body.clone() });
        }
    }
    if !out.is_empty() {
        out.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        return out;
    }
    plain.into_iter().enumerate().map(|(i, text)| LyricLine {
        at: (i * 4) as f64,
        text,
    }).collect()
}

struct Stamp {
    at: f64,
    /// Byte offset just after `]`.
    end: usize,
}

fn find_stamps(text: &str) -> Vec<Stamp> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if bytes[i] != b'[' {
            i += 1;
            continue;
        }
        // [mm:ss.xx] or [mm:ss:xx] — same grammar as panels.ts:652.
        let mut j = i + 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() && j - i <= 3 { j += 1; }
        if j == i + 1 || j >= bytes.len() || bytes[j] != b':' { i += 1; continue; }
        let min_start = i + 1;
        let min_end = j;
        j += 1;
        let sec_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() && j - sec_start <= 2 { j += 1; }
        if j == sec_start || j >= bytes.len() { i += 1; continue; }
        let sec_end = j;
        let mut frac = 0.0;
        if j < bytes.len() && (bytes[j] == b'.' || bytes[j] == b':') {
            let fstart = j + 1;
            j = fstart;
            while j < bytes.len() && bytes[j].is_ascii_digit() && j - fstart <= 2 { j += 1; }
            if j > fstart {
                let digits = &text[fstart..j];
                frac = format!("0.{digits}").parse::<f64>().unwrap_or(0.0);
            }
        }
        if j < bytes.len() && bytes[j] == b']' {
            let min = text[min_start..min_end].parse::<f64>().unwrap_or(0.0);
            let sec = text[sec_start..sec_end].parse::<f64>().unwrap_or(0.0);
            out.push(Stamp { at: min * 60.0 + sec + frac, end: j + 1 });
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn is_metadata(text: &str) -> bool {
    if !text.starts_with('[') {
        return false;
    }
    let rest = &text[1..];
    let end = rest.find(':').unwrap_or(rest.len());
    end > 0 && rest[..end].chars().all(|c| c.is_ascii_alphabetic())
}

// ---------------------------------------------------------------------------
// Colors — ITunes search + deep palette + g0..g5 fallback
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct TrackColors {
    pub c1: String,
    pub c2: String,
    pub c3: String,
}

fn parse_hex(value: &str) -> Option<(f64, f64, f64)> {
    let v = value.trim().trim_start_matches('#');
    if v.len() != 6 || !v.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(v, 16).ok()?;
    Some((((n >> 16) & 255) as f64, ((n >> 8) & 255) as f64, (n & 255) as f64))
}

fn to_hex(r: f64, g: f64, b: f64) -> String {
    let clamp = |v: f64| -> u8 { v.round().clamp(0.0, 255.0) as u8 };
    format!("#{:02x}{:02x}{:02x}", clamp(r), clamp(g), clamp(b))
}

pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// `src/main/musicColors.ts:67-82`.
pub fn rgb_to_hsl(r: f64, g: f64, b: f64) -> Hsl {
    let rn = r / 255.0;
    let gn = g / 255.0;
    let bn = b / 255.0;
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let d = max - min;
    let l = (max + min) / 2.0;
    let mut h = 0.0;
    if d > 0.0 {
        h = if max == rn {
            (gn - bn) / d
        } else if max == gn {
            (bn - rn) / d + 2.0
        } else {
            (rn - gn) / d + 4.0
        } * 60.0;
        if h < 0.0 {
            h += 360.0;
        }
    }
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    Hsl { h, s, l }
}

fn hsl_to_hex(h: f64, s: f64, l: f64) -> String {
    let hh = (h % 360.0 + 360.0) % 360.0 / 360.0;
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return format!("#{v:02x}{v:02x}{v:02x}");
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let channel = |mut t: f64| -> f64 {
        if t < 0.0 { t += 1.0; }
        if t > 1.0 { t -= 1.0; }
        if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t }
        else if t < 1.0 / 2.0 { q }
        else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 }
        else { p }
    };
    to_hex(channel(hh + 1.0 / 3.0) * 255.0, channel(hh) * 255.0, channel(hh - 1.0 / 3.0) * 255.0)
}

/// `src/main/musicColors.ts:116-132`: keep hue, force saturation >= 0.70 and
/// lightness 0.22..0.32. A fully achromatic palette gets the three reference
/// hues (18, 305, 255) instead of three identical greys.
pub fn to_deep_palette(colors: &[String; 3]) -> Option<TrackColors> {
    let entries: Vec<(f64, f64, f64)> = colors.iter().map(|c| parse_hex(c)).collect::<Option<Vec<_>>>()?;
    let hsl: Vec<Hsl> = entries.iter().map(|(r, g, b)| rgb_to_hsl(*r, *g, *b)).collect();
    let achromatic = hsl.iter().all(|c| c.s < 0.08);
    let references = [18.0, 305.0, 255.0];
    let deep: Vec<String> = hsl.iter().enumerate().map(|(i, c)| {
        let hue = if achromatic { references[i] } else { c.h };
        let sat = c.s.max(0.70).min(1.0);
        let light = c.l.max(0.22).min(0.32);
        hsl_to_hex(hue, sat, light)
    }).collect();
    Some(TrackColors { c1: deep[0].clone(), c2: deep[1].clone(), c3: deep[2].clone() })
}

/// `src/main/musicColors.ts:184-186`.
pub fn upgrade_artwork(url: &str) -> String {
    let low = url.to_lowercase();
    if low.contains("/100x100bb.jpg") {
        let i = low.find("/100x100bb.jpg").expect("checked");
        format!("{}/300x300bb.jpg", &url[..i])
    } else if low.contains("/100x100bb.png") {
        let i = low.find("/100x100bb.png").expect("checked");
        format!("{}/300x300bb.png", &url[..i])
    } else {
        url.to_string()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ArtworkResultFixture {
    pub track_name: String,
    pub artwork_url_100: String,
}

/// `src/main/musicColors.ts:190-207`: prefer the row whose track name matches
/// the song, else the first row that has artwork.
pub fn pick_artwork_url(results: &[ArtworkResultFixture], title: &str) -> Option<String> {
    let wanted = title.trim().to_lowercase();
    let mut first: Option<String> = None;
    for row in results {
        if row.artwork_url_100.is_empty() {
            continue;
        }
        if first.is_none() {
            first = Some(row.artwork_url_100.clone());
        }
        let name = row.track_name.trim().to_lowercase();
        if wanted.len() >= 3 && name.len() >= 3
            && (name.contains(&wanted) || wanted.contains(&name))
        {
            return Some(row.artwork_url_100.clone());
        }
    }
    first
}

/// `src/renderer/renderer.ts:1640-1644`: deterministic g0..g5 hash per title.
pub fn art_gradient_class(title: &str) -> String {
    let mut h: i64 = 0;
    for b in title.bytes() {
        h = (h.wrapping_mul(31).wrapping_add(b as i64)) & 0xffff_ffff;
    }
    format!("g{}", h.unsigned_abs() % 6)
}

/// Pure BGRA palette helper (`musicColors.ts:138-181`) so a synthetic bitmap
/// fixture can exercise the decoder result without a real artwork download.
pub fn dominant_colors(bgra: &[u8], width: usize, height: usize) -> Option<TrackColors> {
    if bgra.len() < 4 || width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return None;
    }
    let pixels = width * height;
    let step = (pixels / 9000).max(1);
    let mut counts: std::collections::HashMap<(i64, i64, i64), (i64, f64, f64, f64)> =
        std::collections::HashMap::new();
    for p in (0..pixels).step_by(step) {
        let i = p * 4;
        if i + 3 >= bgra.len() { break; }
        let (b, g, r, a) = (bgra[i], bgra[i + 1], bgra[i + 2], bgra[i + 3]);
        if a < 128 { continue; }
        if r.max(g).max(b) < 30 || r.min(g).min(b) > 235 { continue; }
        let key = ((r / 8) as i64, (g / 8) as i64, (b / 8) as i64);
        let row = counts.entry(key).or_insert((0, 0.0, 0.0, 0.0));
        row.0 += 1;
        row.1 += r as f64;
        row.2 += g as f64;
        row.3 += b as f64;
    }
    let mut ranked: Vec<(f64, f64, f64)> = counts.values()
        .map(|(n, r, g, b)| (*r / *n as f64, *g / *n as f64, *b / *n as f64))
        .collect();
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let far = |a: &(f64, f64, f64), b: &(f64, f64, f64)| -> bool {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt() >= 48.0
    };
    let mut chosen: Vec<(f64, f64, f64)> = Vec::new();
    for row in ranked {
        if chosen.iter().all(|c| far(c, &row)) {
            chosen.push(row);
        }
        if chosen.len() == 3 { break; }
    }
    if chosen.len() < 3 { return None; }
    Some(TrackColors {
        c1: to_hex(chosen[0].0, chosen[0].1, chosen[0].2),
        c2: to_hex(chosen[1].0, chosen[1].1, chosen[1].2),
        c3: to_hex(chosen[2].0, chosen[2].1, chosen[2].2),
    })
}

// ---------------------------------------------------------------------------
// Prayer times — src/renderer/panels.ts:105-220 (astronomical approximation)
// ---------------------------------------------------------------------------

fn city(name: &str) -> (&'static str, f64, f64, f64) {
    CITIES.iter().copied().find(|c| c.0 == name).unwrap_or(CITIES[0])
}

fn day_of_year(clock: &ClockSnapshot) -> i64 {
    let leap = (clock.year % 4 == 0 && clock.year % 100 != 0) || clock.year % 400 == 0;
    let lengths = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let m = (clock.month.saturating_sub(1).min(11)) as usize;
    lengths[..m].iter().sum::<i64>() + clock.day as i64
}

fn sun_params(clock: &ClockSnapshot) -> (f64, f64) {
    let d2r = std::f64::consts::PI / 180.0;
    let g = 2.0 * std::f64::consts::PI / 365.0 * (day_of_year(clock) - 1) as f64;
    let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin()
        - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos() + 0.00148 * (3.0 * g).sin();
    let eqt = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin()
        - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
    let _ = d2r;
    (decl, eqt)
}

fn hour_angle(deg: f64, lat: f64, decl: f64) -> f64 {
    let d2r = std::f64::consts::PI / 180.0;
    let r2d = 180.0 / std::f64::consts::PI;
    let c = (-(deg * d2r).sin() - (lat * d2r).sin() * decl.sin())
        / ((lat * d2r).cos() * decl.cos());
    c.clamp(-1.0, 1.0).acos() * r2d / 15.0
}

/// Decimal local hours for the five prayers (+2/+3 min ihtiyat).
pub fn prayer_hours(clock: &ClockSnapshot, name: &str) -> [f64; 5] {
    let d2r = std::f64::consts::PI / 180.0;
    let r2d = 180.0 / std::f64::consts::PI;
    let (_, lat, lng, tz) = city(name);
    let (decl, eqt) = sun_params(clock);
    let noon = 12.0 + tz - lng / 15.0 - eqt / 60.0;
    let asr_elev = (1.0 / (1.0 + ((lat - decl * r2d).abs() * d2r).tan())).atan() * r2d;
    let c_asr = ((asr_elev * d2r).sin() - (lat * d2r).sin() * decl.sin())
        / ((lat * d2r).cos() * decl.cos());
    let asr = noon + c_asr.clamp(-1.0, 1.0).acos() * r2d / 15.0;
    [
        noon - hour_angle(20.0, lat, decl) + 2.0 / 60.0,
        noon + 3.0 / 60.0,
        asr + 3.0 / 60.0,
        noon + hour_angle(0.833, lat, decl) + 3.0 / 60.0,
        noon + hour_angle(18.0, lat, decl) + 3.0 / 60.0,
    ]
}

pub fn fmt_time(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    format!("{:02}.{:02}", m.div_euclid(60), m.rem_euclid(60))
}

pub fn now_hours(clock: &ClockSnapshot) -> f64 {
    clock.hour as f64 + clock.minute as f64 / 60.0
}

// ---------------------------------------------------------------------------
// Fixture adapters
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MediaWindowFixture {
    pub process: String,
    pub title: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct LyricsFixture {
    /// False reports the honest "network unavailable" path; the manual LRC
    /// from Settings remains the only source.
    pub network_available: bool,
    pub get: Option<LrcResultFixture>,
    pub search: Vec<LrcResultFixture>,
}

impl Default for LyricsFixture {
    fn default() -> Self {
        Self { network_available: true, get: None, search: Vec::new() }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ColorsFixture {
    pub network_available: bool,
    pub search_results: Vec<ArtworkResultFixture>,
    /// Decoded artwork palette fixture (three raw hex colours). Recorded as a
    /// fixture so no real JPEG decoder or live HTTP call is needed.
    pub artwork_colors: Vec<String>,
}

impl Default for ColorsFixture {
    fn default() -> Self {
        Self { network_available: true, search_results: Vec::new(), artwork_colors: Vec::new() }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct AdhanFixture {
    /// Worship slot that fires, e.g. "Subuh" (Fajr) or "Dzuhur".
    pub slot: String,
    /// Whether the user-picked audio file still exists on disk.
    pub file_present: bool,
}

impl Default for AdhanFixture {
    fn default() -> Self {
        Self { slot: "Dzuhur".to_string(), file_present: false }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct MediaFixture {
    pub windows: Vec<MediaWindowFixture>,
    pub lyrics: LyricsFixture,
    pub colors: ColorsFixture,
    pub adhan: AdhanFixture,
    pub prayer_city: String,
}

impl Default for MediaFixture {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            lyrics: LyricsFixture::default(),
            colors: ColorsFixture::default(),
            adhan: AdhanFixture::default(),
            prayer_city: "Jakarta".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic intents
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum MediaIntent {
    PollMedia,
    FetchLyrics,
    LyricStart,
    LyricPause,
    LyricReset,
    LyricTick(u64),
    FetchColors,
    AdhanTrigger(String),
    BeepTest,
}

impl MediaIntent {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "PollMedia" => Some(Self::PollMedia),
            "FetchLyrics" => Some(Self::FetchLyrics),
            "LyricStart" => Some(Self::LyricStart),
            "LyricPause" => Some(Self::LyricPause),
            "LyricReset" => Some(Self::LyricReset),
            "FetchColors" => Some(Self::FetchColors),
            "BeepTest" => Some(Self::BeepTest),
            _ => {
                if let Some(ms) = value.strip_prefix("LyricTick(").and_then(|r| r.strip_suffix(')')) {
                    return ms.parse::<u64>().ok().map(Self::LyricTick);
                }
                value.strip_prefix("AdhanTrigger(")
                    .and_then(|r| r.strip_suffix(')'))
                    .map(|slot| Self::AdhanTrigger(slot.to_string()))
            }
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::PollMedia => "PollMedia".to_string(),
            Self::FetchLyrics => "FetchLyrics".to_string(),
            Self::LyricStart => "LyricStart".to_string(),
            Self::LyricPause => "LyricPause".to_string(),
            Self::LyricReset => "LyricReset".to_string(),
            Self::LyricTick(ms) => format!("LyricTick({ms})"),
            Self::FetchColors => "FetchColors".to_string(),
            Self::AdhanTrigger(slot) => format!("AdhanTrigger({slot})"),
            Self::BeepTest => "BeepTest".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Mutable canonical media state (owned by AppState; ADR-0005)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct LyricsState {
    pub lines: Vec<LyricLine>,
    pub running: bool,
    pub elapsed_ms: f64,
    pub started_ms: u64,
    pub auto_lrc: Option<String>,
    pub auto_tried: bool,
    pub fetch_error: bool,
    pub request_get: String,
    pub request_search: String,
    pub kind: &'static str,
}

impl Default for LyricsState {
    fn default() -> Self {
        Self {
            lines: Vec::new(), running: false, elapsed_ms: 0.0, started_ms: 0,
            auto_lrc: None, auto_tried: false, fetch_error: false,
            request_get: String::new(), request_search: String::new(), kind: "none",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ColorsState {
    pub palette: Option<TrackColors>,
    pub source: &'static str,
    pub request_url: String,
    pub artwork_url: String,
    pub gradient: String,
}

impl Default for ColorsState {
    fn default() -> Self {
        Self {
            palette: None, source: "none", request_url: String::new(),
            artwork_url: String::new(), gradient: "g0".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AdhanState {
    pub slot: String,
    pub is_fajr: bool,
    pub outcome: &'static str,
    pub volume: i64,
    pub file: String,
    pub notify_title: String,
    pub notify_body: String,
    pub pause_music: bool,
    pub adhan_enabled: bool,
    pub tone_hz: u32,
}

impl Default for AdhanState {
    fn default() -> Self {
        Self {
            slot: String::new(), is_fajr: false, outcome: "none", volume: 0,
            file: String::new(), notify_title: String::new(), notify_body: String::new(),
            pause_music: false, adhan_enabled: false, tone_hz: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MediaContentState {
    pub detected: Option<MediaState>,
    pub lyrics: LyricsState,
    pub colors: ColorsState,
    pub adhan: AdhanState,
    pub city: String,
    pub now_ms: u64,
    fixture: MediaFixture,
    /// Fixture clock used only for deterministic prayer times at snapshot.
    snapshot_clock: ClockSnapshot,
}

impl Default for MediaContentState {
    fn default() -> Self {
        Self {
            detected: None,
            lyrics: LyricsState::default(),
            colors: ColorsState::default(),
            adhan: AdhanState::default(),
            city: "Jakarta".to_string(),
            now_ms: 0,
            fixture: MediaFixture::default(),
            snapshot_clock: ClockSnapshot {
                year: 2026, month: 11, day: 21, hour: 9, minute: 41,
            },
        }
    }
}

impl MediaContentState {
    pub fn load_fixture(&mut self, fixture: &MediaFixture) {
        self.fixture = fixture.clone();
        self.city = fixture.prayer_city.clone();
        self.detected = None;
        self.lyrics = LyricsState::default();
        self.colors = ColorsState::default();
        self.adhan = AdhanState::default();
        self.now_ms = 0;
    }

    /// Media title that the Pill marquee and both panels consume. Until a
    /// `PollMedia` runs there is no detected media, so older Pill rows are
    /// untouched (the Pill fixture remains their source of truth).
    pub fn detected_title(&self) -> Option<&MediaState> {
        self.detected.as_ref()
    }

    fn media_title(&self) -> String {
        self.detected.as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_default()
    }

    fn lyric_now(&self, core: &CoreSettings) -> f64 {
        let live = if self.lyrics.running {
            (self.now_ms.saturating_sub(self.lyrics.started_ms)) as f64 / 1000.0 * core.lyricsSpeed
        } else {
            0.0
        };
        (self.lyrics.elapsed_ms / 1000.0 + live + core.lyricsOffsetSec).max(0.0)
    }

    pub fn apply(&mut self, intent: MediaIntent, core: &CoreSettings) {
        match intent {
            MediaIntent::PollMedia => {
                let state = detect_media(&self.fixture.windows);
                let song = track_parts(&state.title).0;
                self.colors.gradient = art_gradient_class(&song);
                self.detected = Some(state);
            }
            MediaIntent::FetchLyrics => {
                let title = self.media_title();
                let (song, artist) = track_parts(&title);
                self.lyrics.auto_tried = true;
                self.lyrics.fetch_error = false;
                if song.is_empty() {
                    self.lyrics.lines = parse_lyrics(&core.lyricsText);
                    self.lyrics.kind = if self.lyrics.lines.is_empty() { "none" } else { "LRC" };
                    return;
                }
                if artist.is_empty() {
                    self.lyrics.request_get = "skipped: no artist".to_string();
                } else {
                    self.lyrics.request_get = format!(
                        "{}/get?artist_name={}&track_name={}",
                        LRC_API_BASE, percent_encode(&artist), percent_encode(&song)
                    );
                }
                let q = if artist.is_empty() { song.clone() } else { format!("{artist} {song}") };
                self.lyrics.request_search = format!("{}/search?q={}", LRC_API_BASE, percent_encode(&q));
                let mut lrc: Option<String> = None;
                if !self.fixture.lyrics.network_available {
                    self.lyrics.fetch_error = true;
                } else {
                    if !artist.is_empty() {
                        if let Some(get) = &self.fixture.lyrics.get {
                            if let Some(s) = &get.synced_lyrics {
                                if s.contains('[') {
                                    lrc = Some(s.clone());
                                } else if let Some(p) = &get.plain_lyrics {
                                    if !p.trim().is_empty() {
                                        lrc = Some(p.trim().to_string());
                                    }
                                }
                            } else if let Some(p) = &get.plain_lyrics {
                                if !p.trim().is_empty() {
                                    lrc = Some(p.trim().to_string());
                                }
                            }
                        }
                    }
                    if lrc.is_none() {
                        lrc = pick_synced(&self.fixture.lyrics.search);
                    }
                }
                self.lyrics.auto_lrc = lrc.clone();
                if let Some(text) = &lrc {
                    self.lyrics.lines = parse_lyrics(text);
                    // Auto-LRC resets and STARTS the timeline without Mulai.
                    self.lyrics.elapsed_ms = 0.0;
                    self.lyrics.started_ms = self.now_ms;
                    self.lyrics.running = true;
                } else {
                    self.lyrics.lines = parse_lyrics(&core.lyricsText);
                }
                self.lyrics.kind = lyric_kind(&self.lyrics.lines);
            }
            MediaIntent::LyricStart => {
                if !self.lyrics.lines.is_empty() {
                    self.lyrics.started_ms = self.now_ms;
                    self.lyrics.running = true;
                }
            }
            MediaIntent::LyricPause => {
                if self.lyrics.running {
                    self.lyrics.elapsed_ms +=
                        (self.now_ms.saturating_sub(self.lyrics.started_ms)) as f64 * core.lyricsSpeed;
                    self.lyrics.running = false;
                }
            }
            MediaIntent::LyricReset => {
                self.lyrics.running = false;
                self.lyrics.elapsed_ms = 0.0;
            }
            MediaIntent::LyricTick(ms) => self.now_ms = self.now_ms.saturating_add(ms),
            MediaIntent::FetchColors => {
                let title = self.media_title();
                let (song, artist) = track_parts(&title);
                let term = if artist.is_empty() { song.clone() } else { format!("{artist} {song}") };
                self.colors.request_url = format!(
                    "{}?term={}&entity=song&limit=6",
                    ITUNES_SEARCH_URL, percent_encode(&term)
                );
                let mut palette = None;
                if self.fixture.colors.network_available {
                    if let Some(url) = pick_artwork_url(&self.fixture.colors.search_results, &song) {
                        self.colors.artwork_url = upgrade_artwork(&url);
                        let colors = &self.fixture.colors.artwork_colors;
                        if colors.len() == 3 {
                            let raw = [colors[0].clone(), colors[1].clone(), colors[2].clone()];
                            palette = to_deep_palette(&raw);
                        }
                    }
                }
                if let Some(p) = palette {
                    self.colors.palette = Some(p);
                    self.colors.source = "itunes";
                } else {
                    let index = art_gradient_class(&song)
                        .trim_start_matches('g')
                        .parse::<usize>()
                        .unwrap_or(0)
                        % FALLBACK_PALETTES.len();
                    let (c1, c2, c3) = FALLBACK_PALETTES[index];
                    self.colors.palette = Some(TrackColors {
                        c1: c1.to_string(), c2: c2.to_string(), c3: c3.to_string(),
                    });
                    self.colors.source = "fallback";
                }
            }
            MediaIntent::AdhanTrigger(slot) => {
                let is_fajr = slot == PRAYER_NAMES[0];
                let file = &core.adhanFile;
                let file_ok = !file.is_empty() && self.fixture.adhan.file_present;
                self.adhan = AdhanState {
                    slot: slot.clone(),
                    is_fajr,
                    outcome: adhan_outcome(core, is_fajr, file_ok),
                    volume: core.adhanVolume,
                    file: file.clone(),
                    notify_title: ADHAN_NOTIFY_TITLE.to_string(),
                    notify_body: format!("{slot} sudah masuk."),
                    pause_music: core.worshipPauseMusic,
                    adhan_enabled: core.adhanEnabled,
                    tone_hz: ADHAN_BEEP_HZ,
                };
            }
            MediaIntent::BeepTest => {
                self.adhan = AdhanState {
                    slot: String::new(),
                    outcome: "beep-test",
                    tone_hz: AUDIO_TEST_HZ,
                    ..AdhanState::default()
                };
            }
        }
    }

    /// Exact immutable media view for the renderer / Golden Matrix.
    pub fn snapshot(&self, core: &CoreSettings) -> MediaSnapshot {
        let title = self.media_title();
        let (song, artist) = track_parts(&title);
        let playing = self.detected.as_ref().map_or(false, |m| m.playing && !m.title.is_empty());
        let t = self.lyric_now(core);
        let total = self.lyrics.lines.last().map_or(0.0, |l| l.at);
        let text = match self.lyrics.lines.iter().rposition(|l| l.at <= t) {
            Some(i) => {
                let raw = &self.lyrics.lines[i].text;
                if raw.is_empty() { "\u{266A}".to_string() } else { raw.clone() }
            }
            None => String::new(),
        };
        let state = if self.lyrics.running {
            LYRIC_STATE_PLAYING
        } else if self.lyrics.elapsed_ms > 0.0 {
            LYRIC_STATE_PAUSED
        } else {
            LYRIC_STATE_STOPPED
        };
        let play_label = if self.lyrics.running {
            "Jeda"
        } else if self.lyrics.elapsed_ms > 0.0 {
            LYRIC_PLAY_RESUME
        } else {
            LYRIC_PLAY_START
        };
        let at_val = if total > 0.0 { t.min(total).max(0.0) } else { t };
        let palette = self.colors.palette.clone();
        let lines = vec![
            format!(
                "media|source=window-title|smtc=false|playing={}|title={}|artist={}|song={}",
                playing, title, artist, song
            ),
            format!("media-fallback|title={}|sub={}", NO_SONG, NO_PLAYER),
            format!(
                "lyrics-request|base={}|get={}|search={}|network={}|error={}",
                LRC_API_BASE,
                if self.lyrics.request_get.is_empty() { "-" } else { &self.lyrics.request_get },
                if self.lyrics.request_search.is_empty() { "-" } else { &self.lyrics.request_search },
                self.fixture.lyrics.network_available,
                self.lyrics.fetch_error
            ),
            format!(
                "lyrics-parse|lines={}|kind={}|first={:.2}|last={:.2}",
                self.lyrics.lines.len(),
                self.lyrics.kind,
                self.lyrics.lines.first().map_or(0.0, |l| l.at),
                total
            ),
            format!(
                "lyrics-state|text={}|at={:.2}|total={:.2}|running={}|speed={}|offset={}|state={}|play={}|rate={}",
                if text.is_empty() { "-" } else { &text },
                at_val, total, self.lyrics.running,
                format_float(core.lyricsSpeed), format_float(core.lyricsOffsetSec),
                state, play_label, format_rate(core.lyricsSpeed)
            ),
            format!(
                "lyrics-controls|play={}|reset={}|empty={}|hint={}",
                play_label, LYRIC_RESET,
                if self.lyrics.auto_tried && self.lyrics.auto_lrc.is_none() {
                    LYRICS_EMPTY_AUTO
                } else {
                    LYRICS_EMPTY_MANUAL
                },
                LYRICS_HINT
            ),
            format!(
                "colors-request|url={}|artwork={}|network={}|upgrade={}",
                if self.colors.request_url.is_empty() { "-" } else { &self.colors.request_url },
                if self.colors.artwork_url.is_empty() { "-" } else { &self.colors.artwork_url },
                self.fixture.colors.network_available,
                ITUNES_ARTWORK_UPGRADE
            ),
            format!(
                "colors|source={}|gradient={}|palette={}",
                self.colors.source,
                self.colors.gradient,
                palette.as_ref().map(|p| format!("{}|{}|{}", p.c1, p.c2, p.c3))
                    .unwrap_or_else(|| String::new())
            ),
            format!(
                "adhan|slot={}|enabled={}|outcome={}|fajr={}|volume={}|file={}|notify={}|pause_music={}|tone_hz={}|native={}",
                if self.adhan.slot.is_empty() { "-" } else { &self.adhan.slot },
                self.adhan.adhan_enabled,
                self.adhan.outcome,
                self.adhan.is_fajr,
                self.adhan.volume,
                if self.adhan.file.is_empty() { "-" } else { &self.adhan.file },
                if self.adhan.notify_body.is_empty() { "-" } else { &self.adhan.notify_body },
                self.adhan.pause_music,
                self.adhan.tone_hz,
                AUDIO_NATIVE_NOTE
            ),
            format!(
                "time|cur={}|end={}|pill_lyric={}",
                fmt_sec(at_val),
                if total > 0.0 { format!("-{}", fmt_sec((total - at_val).max(0.0))) } else { "--:--".to_string() },
                core.pillLyrics
            ),
        ];
        let music = MusicPanelContent {
            title: if playing && !song.is_empty() { song.clone() } else { NO_SONG.to_string() },
            sub: if playing {
                if artist.is_empty() { MEDIA_PLAYER.to_string() } else { artist.clone() }
            } else {
                NO_PLAYER.to_string()
            },
            time_cur: fmt_sec(at_val),
            time_end: if total > 0.0 {
                format!("-{}", fmt_sec((total - at_val).max(0.0)))
            } else {
                "--:--".to_string()
            },
            progress_title: if total > 0.0 { String::new() } else { PROGRESS_TITLE.to_string() },
            lyric_heading: LYRICS_HEADING.to_string(),
            lyric_meta: if self.lyrics.lines.is_empty() {
                LYRICS_META_EMPTY.to_string()
            } else {
                format!("{} baris · {}", self.lyrics.lines.len(), self.lyrics.kind)
            },
            lyric_state: state.to_string(),
            lyric_empty: if self.lyrics.auto_tried && self.lyrics.auto_lrc.is_none() {
                LYRICS_EMPTY_AUTO.to_string()
            } else {
                LYRICS_EMPTY_MANUAL.to_string()
            },
            lyric_play: play_label.to_string(),
            lyric_reset: LYRIC_RESET.to_string(),
            rate: format_rate(core.lyricsSpeed),
            hint: LYRICS_HINT.to_string(),
        };
        let sholat = build_sholat_panel(&self.city, core, &self.snapshot_clock);
        MediaSnapshot {
            lines,
            media_title: title,
            media_playing: playing,
            smtc_available: false,
            fallback_title: NO_SONG.to_string(),
            fallback_sub: NO_PLAYER.to_string(),
            lyric_text: text,
            lyric_at: at_val,
            lyric_total: total,
            lyric_state: state.to_string(),
            lyric_play_label: play_label.to_string(),
            lyric_rate: format_rate(core.lyricsSpeed),
            lrc_lines: self.lyrics.lines.len(),
            lrc_kind: self.lyrics.kind,
            palette,
            palette_source: self.colors.source,
            gradient: self.colors.gradient.clone(),
            adhan_outcome: self.adhan.outcome,
            adhan_notify: self.adhan.notify_body.clone(),
            music,
            sholat,
        }
    }

    /// Snapshot needs the fixture clock for deterministic prayer times. The
    /// AppState assigns it immediately before calling `snapshot`.
    pub fn set_snapshot_clock(&mut self, clock: ClockSnapshot) {
        self.snapshot_clock = clock;
    }
}

fn format_float(v: f64) -> String {
    format!("{v}")
}

fn format_rate(v: f64) -> String {
    format!("{:.1}×", v).replace('.', ",")
}

fn fmt_sec(seconds: f64) -> String {
    let s = seconds.max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn lyric_kind(lines: &[LyricLine]) -> &'static str {
    if lines.is_empty() {
        "none"
    } else if lines.len() > 1 && lines[0].at == 0.0 && lines[1].at == 4.0 {
        "teks polos"
    } else {
        "LRC"
    }
}

fn adhan_outcome(core: &CoreSettings, is_fajr: bool, file_ok: bool) -> &'static str {
    if !core.adhanEnabled {
        return "disabled";
    }
    if !file_ok || (is_fajr && !core.adhanFajr) {
        "beep"
    } else {
        "file"
    }
}

/// Minimal RFC 3986 component encoding, matching `encodeURIComponent` for the
/// ASCII request strings used by the recorded contracts.
fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Immutable panel content (exact working-tree strings)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct MusicPanelContent {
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
    pub hint: String,
}

#[derive(Clone, Debug)]
pub struct SholatPanelContent {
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

pub fn build_sholat_panel(city: &str, core: &CoreSettings, clock: &ClockSnapshot) -> SholatPanelContent {
    let name = if CITIES.iter().any(|c| c.0 == city) { city } else { "Jakarta" };
    let hours = prayer_hours(clock, name);
    let now_h = now_hours(clock);
    let (next_name, next_at, tomorrow) = match hours.iter().position(|h| *h > now_h) {
        Some(i) => (PRAYER_NAMES[i], hours[i], false),
        None => {
            // Tomorrow's Fajr, using the same declination approximation.
            let tomorrow_clock = ClockSnapshot { day: clock.day + 1, ..*clock };
            (PRAYER_NAMES[0], prayer_hours(&tomorrow_clock, name)[0] + 24.0, true)
        }
    };
    let mins = ((next_at - now_h) * 60.0).round().max(0.0) as i64;
    let countdown = if mins >= 60 {
        format!("{}j{}m lagi", mins / 60, mins % 60)
    } else {
        format!("{mins}m lagi")
    };
    let times: Vec<(String, String)> = PRAYER_NAMES.iter()
        .zip(hours.iter())
        .map(|(n, h)| (n.to_string(), fmt_time(*h)))
        .collect();
    let mut hint = PRAYER_HINT.to_string();
    if core.worshipImsakIftar {
        let imsak = hours[0] - 10.0 / 60.0;
        let maghrib = hours[3];
        hint = format!("{PRAYER_HINT} Imsak {}, Iftar {}.", fmt_time(imsak), fmt_time(maghrib));
        if now_h >= imsak && now_h < hours[0] {
            let n = ((hours[0] - now_h) * 60.0).round().max(0.0) as i64;
            hint = format!("Imsak: {n} menit menuju Subuh. {hint}");
        } else if now_h >= maghrib && now_h < hours[4] {
            hint = format!("Iftar: waktu berbuka puasa telah tiba. {hint}");
        }
    }
    SholatPanelContent {
        city: name.to_string(),
        next_name: next_name.to_string(),
        next_time: fmt_time(next_at % 24.0),
        countdown,
        date: format!("{} {}", clock.day, MONTH_SHORT[(clock.month.saturating_sub(1).min(11)) as usize]),
        moon: (if tomorrow || now_h < hours[0] || now_h > hours[4] { "\u{263E}" } else { "\u{2600}" }).to_string(),
        hint,
        times,
        empty: NO_SCHEDULE.to_string(),
    }
}

const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

/// Exact immutable media view. `lines` is the ordered fingerprint the Golden
/// Matrix compares; typed fields are convenience views for the self-test.
#[derive(Clone, Debug)]
pub struct MediaSnapshot {
    pub lines: Vec<String>,
    pub media_title: String,
    pub media_playing: bool,
    pub smtc_available: bool,
    pub fallback_title: String,
    pub fallback_sub: String,
    pub lyric_text: String,
    pub lyric_at: f64,
    pub lyric_total: f64,
    pub lyric_state: String,
    pub lyric_play_label: String,
    pub lyric_rate: String,
    pub lrc_lines: usize,
    pub lrc_kind: &'static str,
    pub palette: Option<TrackColors>,
    pub palette_source: &'static str,
    pub gradient: String,
    pub adhan_outcome: &'static str,
    pub adhan_notify: String,
    pub music: MusicPanelContent,
    pub sholat: SholatPanelContent,
}

// ---------------------------------------------------------------------------
// Unit proofs — pure, no OS/wall-clock/network
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> CoreSettings {
        CoreSettings::default().clamped()
    }

    #[test]
    fn title_detection_preserves_working_tree_fallback() {
        assert_eq!(track_from_title("Song - YouTube Music"), Some("Song".to_string()));
        assert_eq!(track_from_title("Song - Artist - YouTube"), Some("Song - Artist".to_string()));
        assert_eq!(track_from_title("YouTube"), None);
        let media = detect_media(&[MediaWindowFixture {
            process: "chrome.exe".into(), title: "Lagu - Artis - YouTube Music".into(),
        }]);
        assert!(media.playing);
        assert_eq!(media.title, "Lagu - Artis");
        let player = detect_media(&[MediaWindowFixture {
            process: "spotify.exe".into(), title: "Spotify".into(),
        }]);
        assert_eq!(player.title, "Spotify");
    }

    #[test]
    fn lrc_parse_handles_multi_stamp_metadata_and_plain_text() {
        let raw = "[ar:Artis]\n[ti:Lagu]\n[00:01.00][00:03.00]Baris\n[01:02.5]B\n";
        let lines = parse_lyrics(raw);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], LyricLine { at: 1.0, text: "Baris".into() });
        assert_eq!(lines[1], LyricLine { at: 3.0, text: "Baris".into() });
        assert_eq!(lines[2], LyricLine { at: 62.5, text: "B".into() });
        let plain = parse_lyrics("Satu\nDua");
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[1].at, 4.0);
    }

    #[test]
    fn colors_match_documented_hex_values() {
        let palettes = FALLBACK_PALETTES;
        assert_eq!(palettes[0].0, "#8a3b2a");
        assert_eq!(palettes[5].2, "#101f38");
        let deep = to_deep_palette(&[
            "#808080".into(), "#808080".into(), "#808080".into(),
        ]).expect("achromatic palette");
        // An achromatic palette gets three DISTINCT reference hues, not grey.
        assert!(deep.c1.starts_with('#') && deep.c1.len() == 7);
        assert_ne!(deep.c1, deep.c2);
        assert_ne!(deep.c2, deep.c3);
        assert_eq!(upgrade_artwork("https://x/100x100bb.jpg"), "https://x/300x300bb.jpg");
    }

    #[test]
    fn adhan_outcome_is_honest_and_prayer_times_are_finite() {
        let mut c = core();
        assert_eq!(adhan_outcome(&c, false, false), "disabled");
        c.adhanEnabled = true;
        assert_eq!(adhan_outcome(&c, false, false), "beep");
        assert_eq!(adhan_outcome(&c, false, true), "file");
        c.adhanFajr = false;
        assert_eq!(adhan_outcome(&c, true, true), "beep");
        let clock = ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 };
        for h in prayer_hours(&clock, "Jakarta") {
            assert!(h.is_finite() && h > 0.0 && h < 24.0);
        }
    }
}
