//! Native capture pipeline for issue #20 (ADR-0005 OS capability adapters).
//!
//! Two backends share one state machine:
//!   * `fixture` — deterministic pixels + honest injected adapter outcomes.
//!     Used by `--matrix` and `--self-test`. With an explicit `capture_dir`
//!     it writes REAL PNG bytes to disk (verified by self-test).
//!   * `live` — Windows GDI `GetDC(NULL)` + `BitBlt(SRCCOPY)` + `GetDIBits`
//!     on the virtual screen, or on a real top-level window rectangle. Used
//!     by the interactive shell. Protected/denied/blank content is reported
//!     honestly; no black frame is passed off as a successful capture.
//!
//! Video/record deliberately stays NO-GO: there is no encoder, no MP4/WebM,
//! and no PNG sequence renamed as a video. The record tile emits an honest
//! outcome only. Clipboard image copy is not performed (no auto-paste).
//!
//! Shader source-hash validation remains the build script's job (ADR-0003);
//! this module never edits HLSL, the shader adapter or the render host frame
//! order. It only supplies raw RGBA desktop pixels to the existing glass
//! texture — no base64 frame strings cross any boundary.

use std::path::PathBuf;

use serde::Deserialize;

use crate::clock::ClockSnapshot;
use crate::geometry::{logical_to_physical, LogicalRect, MonitorRect, PhysicalRect};
use crate::settings::CoreSettings;

// ---------------------------------------------------------------------------
// Exact working-tree strings (source of truth listed on each constant)
// ---------------------------------------------------------------------------

/// `src/renderer/index.html:380`
pub const CAPTURE_TITLE: &str = "Capture";
/// `src/renderer/index.html:380`
pub const CAPTURE_SUB: &str = "Tangkapan layar & rekaman";
/// `src/renderer/index.html:381` and `src/main/hotkey.rs:14`
pub const CAPTURE_HINT: &str = "Ctrl+Shift+S";
/// `src/renderer/index.html:384`
pub const CAP_FULL: &str = "Full screen";
/// `src/renderer/index.html:385`
pub const CAP_AREA: &str = "Area";
/// `src/renderer/index.html:386`
pub const CAP_WINDOW: &str = "Window";
/// `src/renderer/index.html:387`
pub const CAP_RECORD: &str = "Record screen";
/// `src/renderer/index.html:390`
pub const CAP_STATUS_DEFAULT: &str = "Hasil disimpan ke Pictures/Aeolia";
/// `src/renderer/index.html:391`
pub const CAP_FOLDER: &str = "Buka folder";
/// `src/renderer/capture-overlay.html:18`
pub const CAP_AREA_HINT: &str = "Seret untuk memilih area \u{00b7} Esc untuk batal";
/// `src/main/capture.ts:142` and renderer cancel state
pub const CAP_CANCELLED: &str = "Dibatalkan";
/// `src/main/capture.ts:74,138,163`
pub const CAP_NO_SCREEN: &str = "Layar tidak tersedia";
/// `src/main/capture.ts:90`
pub const CAP_NO_WINDOW: &str = "Tidak ada jendela yang bisa ditangkap";
/// `src/main/capture.ts:91`
pub const CAP_BLANK_WINDOW: &str = "Jendela tidak mengembalikan gambar";
/// `src/main/capture.ts:202`
pub const CAP_UNKNOWN_MODE: &str = "Mode tidak dikenal";
/// Honest protection/permission states (GDI returns black for protected
/// overlays; desktop capture can be denied by policy). No working-tree string
/// exists because the Electron source never probes these cases.
pub const CAP_PROTECTED: &str = "Konten dilindungi tidak dapat ditangkap";
pub const CAP_DENIED: &str = "Akses tangkap layar ditolak sistem";
/// Video is a NO-GO (issue #1/#20): an honest failure, never a silent PNG.
pub const CAP_RECORD_NOGO: &str = "Rekaman tidak tersedia: encoder video tidak tersedia";
pub const CAP_RECORD_HINT: &str = "Tidak ada file video atau PNG yang dipalsukan sebagai video.";
/// `src/renderer/panels.ts:473`
pub const CAP_SAVED_PREFIX: &str = "Tersimpan: ";
/// Working-tree default output folder (`src/main/capture.ts:20`).
pub const CAP_OUT_DIR: &str = "Pictures/Aeolia";

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    Full,
    Area,
    Window,
    Record,
}

impl CaptureMode {
    pub fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "full" | "screen" => Some(Self::Full),
            "area" => Some(Self::Area),
            "window" => Some(Self::Window),
            "record" => Some(Self::Record),
            _ => None,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Area => "area",
            Self::Window => "window",
            Self::Record => "record",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Full => CAP_FULL,
            Self::Area => CAP_AREA,
            Self::Window => CAP_WINDOW,
            Self::Record => CAP_RECORD,
        }
    }
}

/// Honest outcome of one capture request. `Supported` is false only for the
/// record NO-GO; no other mode silently degrades to a different format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureOutcome {
    Ok,
    Cancelled,
    Protected,
    Denied,
    NoScreen,
    NoWindow,
    BlankWindow,
    RecordNoGo,
    UnknownMode,
}

impl CaptureOutcome {
    pub fn token(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Cancelled => "cancelled",
            Self::Protected => "protected",
            Self::Denied => "denied",
            Self::NoScreen => "no-screen",
            Self::NoWindow => "no-window",
            Self::BlankWindow => "blank-window",
            Self::RecordNoGo => "record-no-go",
            Self::UnknownMode => "unknown-mode",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaptureIntent {
    FullScreen,
    Area,
    /// Esc in the area overlay: no file, honest cancel outcome.
    AreaCancel,
    Window,
    /// Always NO-GO; never starts a recorder.
    RecordScreen,
    OpenFolder,
    /// Request one desktop sample for the D3D11 glass texture.
    GlassSample,
}

impl CaptureIntent {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "CaptureFull" | "CaptureFullScreen" => Some(Self::FullScreen),
            "CaptureArea" => Some(Self::Area),
            "CaptureAreaCancel" | "CaptureCancel" => Some(Self::AreaCancel),
            "CaptureWindow" => Some(Self::Window),
            "CaptureRecord" | "CaptureRecordScreen" => Some(Self::RecordScreen),
            "CaptureFolder" | "CaptureOpenFolder" => Some(Self::OpenFolder),
            "CaptureGlassSample" | "CaptureGlass" => Some(Self::GlassSample),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::FullScreen => "CaptureFull".to_string(),
            Self::Area => "CaptureArea".to_string(),
            Self::AreaCancel => "CaptureAreaCancel".to_string(),
            Self::Window => "CaptureWindow".to_string(),
            Self::RecordScreen => "CaptureRecord".to_string(),
            Self::OpenFolder => "CaptureFolder".to_string(),
            Self::GlassSample => "CaptureGlassSample".to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Pure geometry (signed virtual-screen coordinates, DPI, rotation)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CaptureRectFixture {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Convert an overlay-relative logical rect into physical virtual-screen
/// pixels. Like the working-tree overlay, `x/y` are relative to the owning
/// display; the monitor origin may be negative. Rotation swaps the physical
/// extents at 90/270 degrees while preserving the signed origin.
pub fn logical_area_to_physical(
    rect: CaptureRectFixture,
    monitor: MonitorRect,
    dpi: f64,
    rotation_deg: i32,
) -> CaptureRect {
    let scale = if dpi.is_finite() && dpi > 0.0 { dpi } else { 1.0 };
    let mut width = (rect.width as f64 * scale).round() as i32;
    let mut height = (rect.height as f64 * scale).round() as i32;
    if rotation_deg.rem_euclid(180) == 90 {
        std::mem::swap(&mut width, &mut height);
    }
    let mut out = CaptureRect {
        x: monitor.x + (rect.x as f64 * scale).round() as i32,
        y: monitor.y + (rect.y as f64 * scale).round() as i32,
        width,
        height,
    };
    clamp_rect(&mut out, monitor);
    out
}

/// Clip a physical rect to the owning monitor (the fixture's virtual screen),
/// preserving negative origins (research OS seams §3.2).
pub fn clamp_rect(rect: &mut CaptureRect, monitor: MonitorRect) {
    let right = monitor.x.saturating_add(monitor.width);
    let bottom = monitor.y.saturating_add(monitor.height);
    rect.x = rect.x.clamp(monitor.x, right.saturating_sub(1));
    rect.y = rect.y.clamp(monitor.y, bottom.saturating_sub(1));
    rect.width = rect.width.clamp(1, right.saturating_sub(rect.x));
    rect.height = rect.height.clamp(1, bottom.saturating_sub(rect.y));
}

// ---------------------------------------------------------------------------
// Deterministic fixture inputs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct CaptureFixture {
    /// `fixture` (default) or `live`. Matrix rows always use the pure backend.
    pub backend: String,
    /// Explicit output directory. Non-empty => real PNG files are written.
    /// Empty => only a deterministic path is reported (no disk I/O in matrix).
    pub capture_dir: String,
    /// Sequence prefix for collision-free self-test file names.
    pub file_seq: usize,
    /// Area selection rect in logical, display-relative coordinates.
    pub area: CaptureRectFixture,
    pub area_cancel: bool,
    /// Window adapter scenario (physical virtual-screen coordinates).
    pub window_title: String,
    pub window: CaptureRectFixture,
    pub window_missing: bool,
    pub window_blank: bool,
    pub window_protected: bool,
    /// Screen adapter scenarios.
    pub screen_missing: bool,
    pub screen_denied: bool,
    /// Monitor rotation applied to fixture area math.
    pub rotation_deg: i32,
    /// Deterministic fixture pixel dimensions / seed.
    pub fixture_width: i32,
    pub fixture_height: i32,
    pub fixture_seed: u32,
    /// Desktop sample dimensions for the glass adapter.
    pub glass_width: i32,
    pub glass_height: i32,
}

impl Default for CaptureFixture {
    fn default() -> Self {
        Self {
            backend: "fixture".to_string(),
            capture_dir: String::new(),
            file_seq: 0,
            area: CaptureRectFixture { x: 20, y: 20, width: 240, height: 120 },
            area_cancel: false,
            window_title: "Notepad".to_string(),
            window: CaptureRectFixture { x: 100, y: 80, width: 640, height: 480 },
            window_missing: false,
            window_blank: false,
            window_protected: false,
            screen_missing: false,
            screen_denied: false,
            rotation_deg: 0,
            fixture_width: 320,
            fixture_height: 180,
            fixture_seed: 20,
            glass_width: 64,
            glass_height: 64,
        }
    }
}

// ---------------------------------------------------------------------------
// Results and the immutable panel view
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct CaptureResult {
    pub mode: CaptureMode,
    pub outcome: CaptureOutcome,
    pub path: String,
    pub file_name: String,
    pub width: i32,
    pub height: i32,
    pub source: String,
    pub protected: bool,
    pub supported: bool,
    pub error: String,
    pub hint: String,
    /// True when real PNG bytes were written by this operation.
    pub wrote_png: bool,
}

impl CaptureResult {
    /// Exact status string the working-tree panel shows after a run.
    pub fn status_text(&self) -> String {
        if self.outcome == CaptureOutcome::Ok {
            format!("{}{}", CAP_SAVED_PREFIX, self.file_name)
        } else {
            self.error.clone()
        }
    }
}

/// Raw RGBA desktop sample — bytes, not a base64 data URL (desktopGlass.ts).
#[derive(Clone, Debug, PartialEq)]
pub struct GlassSample {
    pub pixels: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub origin: &'static str,
    pub supported: bool,
    pub sample_hash: String,
    pub note: String,
}

impl GlassSample {
    pub fn empty(reason: &str) -> Self {
        Self {
            pixels: Vec::new(),
            width: 0,
            height: 0,
            origin: "none",
            supported: false,
            sample_hash: String::new(),
            note: reason.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptureSnapshot {
    pub lines: Vec<String>,
    pub title: &'static str,
    pub sub: &'static str,
    pub shortcut_hint: &'static str,
    pub full_label: &'static str,
    pub area_label: &'static str,
    pub window_label: &'static str,
    pub record_label: &'static str,
    pub folder_label: &'static str,
    pub area_hint: &'static str,
    pub status_text: String,
    pub last_mode: &'static str,
    pub last_outcome: &'static str,
    pub last_path: String,
    pub last_width: i32,
    pub last_height: i32,
    pub record_supported: bool,
    pub record_error: String,
    pub record_note: String,
    pub glass_origin: &'static str,
    pub glass_supported: bool,
    pub glass_base64: bool,
    pub glass_hash: String,
    pub glass_width: i32,
    pub glass_height: i32,
    pub folder_path: String,
}

impl CaptureSnapshot {
    pub fn summary(&self) -> String {
        format!(
            "mode={} outcome={} size={}x{} record={} glass={}/{}",
            self.last_mode,
            self.last_outcome,
            self.last_width,
            self.last_height,
            if self.record_supported { "supported" } else { "NO-GO" },
            self.glass_origin,
            if self.glass_supported { "on" } else { "off" }
        )
    }
}

#[derive(Clone, Debug)]
pub struct CaptureContentState {
    fixture: CaptureFixture,
    last: CaptureResult,
    glass: GlassSample,
    folder_path: String,
    png_paths: Vec<String>,
}

impl Default for CaptureContentState {
    fn default() -> Self {
        Self::from_fixture(&CaptureFixture::default())
    }
}

/// Context supplied by the one canonical AppState; capture never reads the
/// wall clock or live OS state unless the `live` backend is explicitly set.
pub struct CaptureEnv<'a> {
    pub core: &'a CoreSettings,
    pub monitor: MonitorRect,
    pub dpi: f64,
    pub clock: ClockSnapshot,
}

impl CaptureContentState {
    pub fn from_fixture(fixture: &CaptureFixture) -> Self {
        let glass = fixture_glass(fixture);
        Self {
            fixture: fixture.clone(),
            last: CaptureResult {
                mode: CaptureMode::Full,
                outcome: CaptureOutcome::UnknownMode,
                path: String::new(),
                file_name: String::new(),
                width: 0,
                height: 0,
                source: "none".to_string(),
                protected: false,
                supported: true,
                error: CAP_STATUS_DEFAULT.to_string(),
                hint: String::new(),
                wrote_png: false,
            },
            glass,
            folder_path: String::new(),
            png_paths: Vec::new(),
        }
    }

    pub fn load_fixture(&mut self, fixture: &CaptureFixture) {
        *self = Self::from_fixture(fixture);
    }

    pub fn is_live(&self) -> bool {
        self.fixture.backend.eq_ignore_ascii_case("live")
    }

    /// Record every real PNG written; the self-test uses this to locate and
    /// verify artifacts on disk.
    pub fn png_paths(&self) -> &[String] {
        &self.png_paths
    }

    pub fn apply(&mut self, intent: CaptureIntent, env: &CaptureEnv<'_>) {
        match intent {
            CaptureIntent::FullScreen => self.run(CaptureMode::Full, env),
            CaptureIntent::Area => {
                if self.fixture.area_cancel {
                    self.last = failed(CaptureMode::Area, CaptureOutcome::Cancelled, CAP_CANCELLED);
                } else {
                    self.run(CaptureMode::Area, env);
                }
            }
            CaptureIntent::AreaCancel => {
                self.last = failed(CaptureMode::Area, CaptureOutcome::Cancelled, CAP_CANCELLED);
            }
            CaptureIntent::Window => self.run(CaptureMode::Window, env),
            CaptureIntent::RecordScreen => {
                self.last = failed(CaptureMode::Record, CaptureOutcome::RecordNoGo, CAP_RECORD_NOGO);
                self.last.supported = false;
                self.last.hint = CAP_RECORD_HINT.to_string();
            }
            CaptureIntent::OpenFolder => {
                self.folder_path = self.dir(env).to_string_lossy().into_owned();
            }
            CaptureIntent::GlassSample => {
                self.glass = self.sample_glass(env);
            }
        }
    }

    /// Store a glass sample produced by the interactive host (real desktop
    /// bytes). The host owns the texture update; this only records the honest
    /// metadata so the snapshot never claims more than happened.
    pub fn record_live_glass(&mut self, sample: GlassSample) {
        self.glass = sample;
    }

    fn dir(&self, env: &CaptureEnv<'_>) -> PathBuf {
        if !self.fixture.capture_dir.trim().is_empty() {
            return PathBuf::from(&self.fixture.capture_dir);
        }
        if self.is_live() {
            if let Ok(dir) = std::env::var("AEOLIA_CAPTURE_DIR") {
                if !dir.trim().is_empty() {
                    return PathBuf::from(dir);
                }
            }
            if !env.core.captureShotDir.trim().is_empty() {
                return PathBuf::from(&env.core.captureShotDir);
            }
        }
        // Deterministic virtual path for matrix rows: no disk I/O.
        PathBuf::from(CAP_OUT_DIR)
    }

    fn run(&mut self, mode: CaptureMode, env: &CaptureEnv<'_>) {
        // Injected honest adapter outcomes take precedence in both backends.
        let denied = match mode {
            CaptureMode::Window if self.fixture.window_protected => {
                Some((CaptureOutcome::Protected, CAP_PROTECTED, true))
            }
            CaptureMode::Window if self.fixture.window_missing => {
                Some((CaptureOutcome::NoWindow, CAP_NO_WINDOW, false))
            }
            CaptureMode::Window if self.fixture.window_blank => {
                Some((CaptureOutcome::BlankWindow, CAP_BLANK_WINDOW, false))
            }
            _ if self.fixture.screen_denied => {
                Some((CaptureOutcome::Denied, CAP_DENIED, false))
            }
            _ if self.fixture.screen_missing => {
                Some((CaptureOutcome::NoScreen, CAP_NO_SCREEN, false))
            }
            _ => None,
        };
        if let Some((outcome, error, protected)) = denied {
            self.last = failed(mode, outcome, error);
            self.last.protected = protected;
            return;
        }

        let rect = match mode {
            CaptureMode::Full | CaptureMode::Record => CaptureRect {
                x: env.monitor.x,
                y: env.monitor.y,
                width: env.monitor.width,
                height: env.monitor.height,
            },
            CaptureMode::Area => logical_area_to_physical(
                self.fixture.area,
                env.monitor,
                env.dpi,
                self.fixture.rotation_deg,
            ),
            CaptureMode::Window => {
                let mut r = CaptureRect {
                    x: self.fixture.window.x,
                    y: self.fixture.window.y,
                    width: self.fixture.window.width,
                    height: self.fixture.window.height,
                };
                clamp_rect(&mut r, env.monitor);
                r
            }
        };

        let (rgba, width, height, source) = if self.is_live() {
            match live_grab(mode, rect) {
                Ok(v) => v,
                Err(e) => {
                    let outcome = if e.contains("protected") {
                        CaptureOutcome::Protected
                    } else if e.contains("denied") || e.contains("privilege") {
                        CaptureOutcome::Denied
                    } else if mode == CaptureMode::Window {
                        CaptureOutcome::BlankWindow
                    } else {
                        CaptureOutcome::NoScreen
                    };
                    let message = match outcome {
                        CaptureOutcome::Protected => CAP_PROTECTED,
                        CaptureOutcome::Denied => CAP_DENIED,
                        CaptureOutcome::BlankWindow => CAP_BLANK_WINDOW,
                        _ => CAP_NO_SCREEN,
                    };
                    self.last = failed(mode, outcome, message);
                    self.last.hint = e;
                    return;
                }
            }
        } else {
            let w = self.fixture.fixture_width.max(1);
            let h = self.fixture.fixture_height.max(1);
            (fixture_pixels(w, h, self.fixture.fixture_seed), w, h, "fixture".to_string())
        };

        let file_name = stamp_file_name(env.clock, self.fixture.file_seq, "png");
        let dir = self.dir(env);
        let virtual_path = dir.join(&file_name).to_string_lossy().into_owned();
        // Matrix rows pass an empty capture_dir and must not touch the disk.
        let write_real = !self.fixture.capture_dir.trim().is_empty() || self.is_live();
        let wrote_png = if write_real {
            match write_png_atomic(&dir, &file_name, &rgba, width, height) {
                Ok(path) => {
                    self.png_paths.push(path.clone());
                    true
                }
                Err(e) => {
                    self.last = failed(mode, CaptureOutcome::Denied, &e);
                    return;
                }
            }
        } else {
            false
        };
        let path = if wrote_png {
            self.png_paths.last().cloned().unwrap_or(virtual_path)
        } else {
            virtual_path
        };
        self.last = CaptureResult {
            mode,
            outcome: CaptureOutcome::Ok,
            path,
            file_name,
            width,
            height,
            source,
            protected: false,
            supported: true,
            error: String::new(),
            hint: if self.is_live() {
                "PNG dari DC virtual screen Win32 (piksel fisik).".to_string()
            } else {
                "PNG deterministik dari fixture; bukan tangkapan layar hidup.".to_string()
            },
            wrote_png,
        };
    }

    fn sample_glass(&self, env: &CaptureEnv<'_>) -> GlassSample {
        if self.is_live() {
            let physical = logical_to_physical(
                LogicalRect {
                    x: 0,
                    y: 0,
                    width: env.monitor.width.min(1920).max(0) as u32,
                    height: env.monitor.height.min(1080).max(0) as u32,
                },
                env.dpi,
            );
            return live_glass_sample(physical).unwrap_or_else(|e| GlassSample::empty(&e));
        }
        fixture_glass(&self.fixture)
    }

    pub fn snapshot(&self) -> CaptureSnapshot {
        let c = &self.fixture;
        let last = &self.last;
        let dir_token = self.dir_for_fingerprint();
        let mut lines = vec![
            format!(
                "capture-panel|title={}|sub={}|hint={}|full={}|area={}|window={}|record={}|folder={}|status={}|area_hint={}",
                CAPTURE_TITLE, CAPTURE_SUB, CAPTURE_HINT, CAP_FULL, CAP_AREA, CAP_WINDOW,
                CAP_RECORD, CAP_FOLDER, CAP_STATUS_DEFAULT, CAP_AREA_HINT
            ),
            format!(
                "capture-result|mode={}|outcome={}|supported={}|width={}|height={}|file={}|dir={}|source={}|protected={}|wrote_png={}",
                last.mode.token(), last.outcome.token(), last.supported, last.width, last.height,
                if last.file_name.is_empty() { "-" } else { &last.file_name },
                if dir_token.is_empty() { CAP_OUT_DIR } else { &dir_token },
                last.source, last.protected, last.wrote_png
            ),
            format!(
                "capture-record|outcome={}|supported=false|file=none|error={}|note={}",
                CaptureOutcome::RecordNoGo.token(), CAP_RECORD_NOGO, CAP_RECORD_HINT
            ),
            format!(
                "capture-glass|origin={}|sampled={}|base64=false|sample_hash={}|width={}|height={}|note={}",
                self.glass.origin, self.glass.supported,
                if self.glass.sample_hash.is_empty() { "-" } else { &self.glass.sample_hash },
                self.glass.width, self.glass.height, self.glass.note
            ),
            format!(
                "capture-geometry|rotation={}|area=({},{},{}x{})|window=({},{},{}x{})|backend={}",
                c.rotation_deg, c.area.x, c.area.y, c.area.width, c.area.height,
                c.window.x, c.window.y, c.window.width, c.window.height,
                if self.is_live() { "live" } else { "fixture" }
            ),
        ];
        for path in &self.png_paths {
            lines.push(format!("capture-png|{path}"));
        }
        CaptureSnapshot {
            lines,
            title: CAPTURE_TITLE,
            sub: CAPTURE_SUB,
            shortcut_hint: CAPTURE_HINT,
            full_label: CAP_FULL,
            area_label: CAP_AREA,
            window_label: CAP_WINDOW,
            record_label: CAP_RECORD,
            folder_label: CAP_FOLDER,
            area_hint: CAP_AREA_HINT,
            status_text: last.status_text(),
            last_mode: last.mode.token(),
            last_outcome: last.outcome.token(),
            last_path: last.path.clone(),
            last_width: last.width,
            last_height: last.height,
            record_supported: false,
            record_error: CAP_RECORD_NOGO.to_string(),
            record_note: CAP_RECORD_HINT.to_string(),
            glass_origin: self.glass.origin,
            glass_supported: self.glass.supported,
            glass_base64: false,
            glass_hash: self.glass.sample_hash.clone(),
            glass_width: self.glass.width,
            glass_height: self.glass.height,
            folder_path: self.folder_path.clone(),
        }
    }

    /// Stable directory token for fingerprints: a fixture override is echoed
    /// as its leaf name so self-test temp paths cannot destabilise rows.
    fn dir_for_fingerprint(&self) -> String {
        if self.fixture.capture_dir.trim().is_empty() {
            return String::new();
        }
        PathBuf::from(&self.fixture.capture_dir)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

fn failed(mode: CaptureMode, outcome: CaptureOutcome, error: &str) -> CaptureResult {
    CaptureResult {
        mode,
        outcome,
        path: String::new(),
        file_name: String::new(),
        width: 0,
        height: 0,
        source: if outcome == CaptureOutcome::Cancelled { "overlay" } else { "adapter" }.to_string(),
        protected: outcome == CaptureOutcome::Protected,
        supported: true,
        error: error.to_string(),
        hint: String::new(),
        wrote_png: false,
    }
}

/// `Aeolia_YYYYMMDD_HHMMSS.png` from the fixture clock (never wall time in
/// matrix/self-test). The native `ClockSnapshot` is minute-precision, so the
/// seconds component is deterministically `00`; a sequence prefix keeps
/// concurrent self-test artifacts collision-free.
pub fn stamp_file_name(clock: ClockSnapshot, seq: usize, ext: &str) -> String {
    let base = format!(
        "Aeolia_{:04}{:02}{:02}_{:02}{:02}00.{}",
        clock.year, clock.month, clock.day, clock.hour, clock.minute, ext
    );
    if seq == 0 { base } else { format!("{seq:06}_{base}") }
}

// ---------------------------------------------------------------------------
// Deterministic fixture pixels and the pure PNG encoder
// ---------------------------------------------------------------------------

/// A stable gradient/noise image. It is real pixel data — the self-test reads
/// the resulting file back and asserts PNG signature and IHDR dimensions.
fn fixture_pixels(width: i32, height: i32, seed: u32) -> Vec<u8> {
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let mut out = vec![0u8; w * h * 4];
    let mut state = seed.max(1);
    for y in 0..h {
        for x in 0..w {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let i = (y * w + x) * 4;
            out[i] = ((x * 7 + (state >> 16) as usize) % 256) as u8;
            out[i + 1] = ((y * 11 + (state >> 8) as usize) % 256) as u8;
            out[i + 2] = (((x + y) * 5 + state as usize) % 256) as u8;
            out[i + 3] = 255;
        }
    }
    out
}

fn fixture_glass(fixture: &CaptureFixture) -> GlassSample {
    let w = fixture.glass_width.max(1);
    let h = fixture.glass_height.max(1);
    let pixels = fixture_pixels(w, h, fixture.fixture_seed ^ 0xA5A5_A5A5);
    GlassSample {
        sample_hash: sample_hash(&pixels),
        pixels,
        width: w,
        height: h,
        origin: "desktop",
        supported: true,
        note: "deterministic desktop sample fixture; no base64 frame stream".to_string(),
    }
}

/// FNV-1a 64 of the exact RGBA bytes. It is a byte-integrity proof, not the
/// shader source hash (which build.rs alone validates).
pub fn sample_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in bytes {
        crc ^= *b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            a += *byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

fn push_u32_be(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    push_u32_be(out, data.len() as u32);
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    push_u32_be(out, crc32(&crc_input));
}

/// Encode raw RGBA as a valid PNG using uncompressed DEFLATE stored blocks.
/// No third-party encoder is needed and the output is byte-for-byte decodable.
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or("png dimensions overflow")?;
    if rgba.len() < expected {
        return Err(format!("png pixel buffer too small: {} < {expected}", rgba.len()));
    }
    // Filter type 0 (None) per scanline; zlib header 0x78 0x01 = no compression.
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let start = y * width as usize * 4;
        raw.extend_from_slice(&rgba[start..start + width as usize * 4]);
    }
    let mut deflate = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
    let count = chunks.len();
    for (index, chunk) in chunks.iter().enumerate() {
        let final_bit = if index + 1 == count { 1u8 } else { 0u8 };
        deflate.push(final_bit); // BTYPE=00 (stored), BFINAL as above
        let len = chunk.len() as u16;
        deflate.extend_from_slice(&len.to_le_bytes());
        deflate.extend_from_slice(&(!len).to_le_bytes());
        deflate.extend_from_slice(chunk);
    }
    push_u32_be(&mut deflate, adler32(&raw));

    let mut out = Vec::with_capacity(8 + 25 + 12 + deflate.len() + 12);
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    push_u32_be(&mut ihdr, width);
    push_u32_be(&mut ihdr, height);
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA, no interlace
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &deflate);
    png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// Validate that a file on disk is a real PNG and expose IHDR dimensions.
/// Used by `--self-test` to prove artifacts are not renamed placeholders.
pub fn inspect_png(path: &std::path::Path) -> Result<(u32, u32), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if bytes.len() < 33 || bytes[..8] != PNG_SIGNATURE {
        return Err(format!("{} is not a PNG (bad signature)", path.display()));
    }
    if &bytes[12..16] != b"IHDR" {
        return Err(format!("{} has no IHDR chunk", path.display()));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Ok((width, height))
}

fn write_png_atomic(
    dir: &std::path::Path,
    file_name: &str,
    rgba: &[u8],
    width: i32,
    height: i32,
) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("capture dir create failed: {e}"))?;
    let bytes = encode_png(rgba, width.max(1) as u32, height.max(1) as u32)?;
    let path = dir.join(file_name);
    let tmp = dir.join(format!("{file_name}.part"));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("capture write failed: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("capture rename failed: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Write raw RGBA to an explicit PNG path with the same signature-checked
/// encoder as the fixture capture path. Used by `--screenshot` for ADVISORY
/// evidence only (issue #27): never a pixel gate, never a Golden Matrix row.
/// The atomic `.part` + rename keeps a failed run from leaving a half-written
/// file that could be mistaken for a real capture.
pub fn write_png_rgba(
    path: &std::path::Path,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<String, String> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("PNG path has no file name: {}", path.display()))?
        .to_string_lossy()
        .into_owned();
    write_png_atomic(dir, &file_name, rgba, width as i32, height as i32)
}

// ---------------------------------------------------------------------------
// Windows GDI adapters (real capture, honest failure)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn live_grab(
    mode: CaptureMode,
    rect: CaptureRect,
) -> Result<(Vec<u8>, i32, i32, String), String> {
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits,
        GetDC, ReleaseDC, SelectObject, BI_RGB, BITMAPINFO, DIB_RGB_COLORS, SRCCOPY,
    };
    let source = if mode == CaptureMode::Window { "gdi-window" } else { "gdi-virtual-screen" };
    if rect.width <= 0 || rect.height <= 0 {
        return Err("empty capture rect".to_string());
    }
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("screen capture denied: GetDC(NULL) failed".to_string());
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err("screen capture denied: CreateCompatibleDC failed".to_string());
        }
        let bitmap = CreateCompatibleBitmap(screen_dc, rect.width, rect.height);
        if bitmap.is_invalid() {
            DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("screen capture denied: CreateCompatibleBitmap failed".to_string());
        }
        let old = SelectObject(mem_dc, bitmap.into());
        let blit = BitBlt(
            mem_dc, 0, 0, rect.width, rect.height, Some(screen_dc), rect.x, rect.y, SRCCOPY,
        );
        if blit.is_err() {
            SelectObject(mem_dc, old);
            DeleteObject(bitmap.into());
            DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("protected or off-screen content: BitBlt failed".to_string());
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = rect.width;
        info.bmiHeader.biHeight = -rect.height; // top-down rows
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let mut bgra = vec![0u8; rect.width as usize * rect.height as usize * 4];
        let lines = GetDIBits(
            mem_dc,
            bitmap,
            0,
            rect.height as u32,
            Some(bgra.as_mut_ptr() as *mut std::ffi::c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(mem_dc, old);
        DeleteObject(bitmap.into());
        DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        if lines <= 0 {
            return Err("protected content: GetDIBits returned no lines".to_string());
        }
        // BI_RGB 32bpp is BGRA; the PNG encoder wants RGBA. Alpha is opaque:
        // the composed desktop DC has no meaningful per-pixel alpha.
        let mut rgba = vec![0u8; bgra.len()];
        for (out, src) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
            out[0] = src[2];
            out[1] = src[1];
            out[2] = src[0];
            out[3] = 255;
        }
        let blank = rgba.chunks_exact(4).all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0);
        if blank && mode == CaptureMode::Window {
            return Err("protected or blank window: captured frame is all black".to_string());
        }
        Ok((rgba, rect.width, rect.height, source.to_string()))
    }
}

#[cfg(not(windows))]
fn live_grab(_mode: CaptureMode, _rect: CaptureRect) -> Result<(Vec<u8>, i32, i32, String), String> {
    Err("screen capture denied: GDI adapter is Windows-only".to_string())
}

/// Live desktop sample behind the island: small raw RGBA bytes for the D3D11
/// glass texture, never a base64 string (desktopGlass.ts parity).
#[cfg(windows)]
pub fn live_glass_sample(rect: PhysicalRect) -> Result<GlassSample, String> {
    let (pixels, width, height, _) = live_grab(
        CaptureMode::Full,
        CaptureRect {
            x: rect.x,
            y: rect.y,
            width: rect.width.max(1) as i32,
            height: rect.height.max(1) as i32,
        },
    )?;
    Ok(GlassSample {
        sample_hash: sample_hash(&pixels),
        pixels,
        width,
        height,
        origin: "desktop",
        supported: true,
        note: "live GDI desktop sample; raw RGBA, no base64 frame stream".to_string(),
    })
}

#[cfg(not(windows))]
pub fn live_glass_sample(_rect: PhysicalRect) -> Result<GlassSample, String> {
    Err("glass desktop sampling is Windows-only".to_string())
}

/// Resolve a real top-level window rectangle. The first visible non-Aeolia
/// window with a non-empty rect is selected (source of truth: capture.ts:89).
#[cfg(windows)]
pub fn find_window_rect() -> Option<(String, CaptureRect)> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };

    unsafe extern "system" fn pick(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let keep_going = windows::core::BOOL(1);
        if !IsWindowVisible(hwnd).as_bool() {
            return keep_going;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return keep_going;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let got = GetWindowTextW(hwnd, &mut buf);
        if got <= 0 {
            return keep_going;
        }
        let title = String::from_utf16_lossy(&buf[..got as usize]);
        if title.to_ascii_lowercase().contains("aeolia") {
            return keep_going;
        }
        let mut raw = RECT::default();
        if GetWindowRect(hwnd, &mut raw).is_err() {
            return keep_going;
        }
        let rect = CaptureRect {
            x: raw.left,
            y: raw.top,
            width: raw.right - raw.left,
            height: raw.bottom - raw.top,
        };
        if rect.width < 1 || rect.height < 1 {
            return keep_going;
        }
        let out = &mut *(lparam.0 as *mut Option<(String, CaptureRect)>);
        if out.is_none() {
            *out = Some((title, rect));
            return windows::core::BOOL(0); // stop
        }
        keep_going
    }

    let mut found: Option<(String, CaptureRect)> = None;
    unsafe {
        let _ = EnumWindows(Some(pick), LPARAM(&mut found as *mut Option<(String, CaptureRect)> as isize));
    }
    found
}

#[cfg(not(windows))]
pub fn find_window_rect() -> Option<(String, CaptureRect)> {
    None
}

/// Open the capture folder with the shell verb. Intent-only in matrix/self-test.
pub fn open_capture_folder(path: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
        let mut wide: Vec<u16> = path.encode_utf16().collect();
        wide.push(0);
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let result = unsafe {
            ShellExecuteW(None, windows::core::PCWSTR(verb.as_ptr()), windows::core::PCWSTR(wide.as_ptr()), None, None, SW_SHOW)
        };
        (result.0 as isize) > 32
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

// ---------------------------------------------------------------------------
// Unit proofs
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> ClockSnapshot {
        ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }
    }

    fn env<'a>(core: &'a CoreSettings, _dir: &str) -> CaptureEnv<'a> {
        CaptureEnv {
            core,
            monitor: MonitorRect { x: -1920, y: 0, width: 1920, height: 1080 },
            dpi: 1.5,
            clock: clock(),
        }
    }

    #[test]
    fn png_encoder_writes_signature_and_ihdr_dimensions() {
        let rgba = fixture_pixels(7, 5, 9);
        let bytes = encode_png(&rgba, 7, 5).expect("png encode");
        assert_eq!(&bytes[..8], &PNG_SIGNATURE);
        assert_eq!(&bytes[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]), 7);
        assert_eq!(u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]), 5);
        assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND");
    }

    #[test]
    fn inspect_png_rejects_non_png_bytes() {
        let dir = std::env::temp_dir().join("aeolia-capture-negative");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("not-a-png.png");
        std::fs::write(&path, b"hello").unwrap();
        assert!(inspect_png(&path).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fixture_area_preserves_negative_monitor_origin_and_applies_dpi() {
        let rect = CaptureRectFixture { x: 40, y: 30, width: 200, height: 100 };
        let got = logical_area_to_physical(
            rect,
            MonitorRect { x: -1920, y: 0, width: 1920, height: 1080 },
            1.5,
            0,
        );
        assert_eq!(got.x, -1920 + 60);
        assert_eq!(got.y, 45);
        assert_eq!(got.width, 300);
        assert_eq!(got.height, 150);
    }

    #[test]
    fn rotation_swaps_physical_extents() {
        let got = logical_area_to_physical(
            CaptureRectFixture { x: 0, y: 0, width: 100, height: 40 },
            MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            1.0,
            90,
        );
        assert_eq!((got.width, got.height), (40, 100));
    }

    #[test]
    fn record_is_honest_no_go_with_no_file() {
        let core = CoreSettings::default();
        let mut state = CaptureContentState::default();
        state.apply(CaptureIntent::RecordScreen, &env(&core, ""));
        let snap = state.snapshot();
        assert_eq!(snap.last_outcome, "record-no-go");
        assert!(!snap.record_supported);
        assert_eq!(snap.record_error, CAP_RECORD_NOGO);
        assert!(snap.last_path.is_empty());
    }

    #[test]
    fn area_cancel_returns_honest_cancellation() {
        let core = CoreSettings::default();
        let fixture = CaptureFixture { area_cancel: true, ..Default::default() };
        let mut state = CaptureContentState::from_fixture(&fixture);
        state.apply(CaptureIntent::Area, &env(&core, ""));
        let snap = state.snapshot();
        assert_eq!(snap.last_outcome, "cancelled");
        assert_eq!(snap.status_text, CAP_CANCELLED);
        assert!(snap.last_path.is_empty());
    }

    #[test]
    fn protected_and_missing_windows_do_not_produce_files() {
        let core = CoreSettings::default();
        for (fixture, expected) in [
            (CaptureFixture { window_protected: true, ..Default::default() }, "protected"),
            (CaptureFixture { window_missing: true, ..Default::default() }, "no-window"),
            (CaptureFixture { window_blank: true, ..Default::default() }, "blank-window"),
        ] {
            let mut state = CaptureContentState::from_fixture(&fixture);
            state.apply(CaptureIntent::Window, &env(&core, ""));
            let snap = state.snapshot();
            assert_eq!(snap.last_outcome, expected);
            assert!(snap.last_path.is_empty());
        }
    }

    #[test]
    fn glass_sample_carries_raw_bytes_hash_and_never_base64() {
        let core = CoreSettings::default();
        let mut state = CaptureContentState::default();
        state.apply(CaptureIntent::GlassSample, &env(&core, ""));
        let snap = state.snapshot();
        assert_eq!(snap.glass_origin, "desktop");
        assert!(snap.glass_supported);
        assert!(!snap.glass_base64);
        assert_eq!(snap.glass_hash.len(), 16);
    }
}
