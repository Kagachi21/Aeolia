#![windows_subsystem = "windows"]
//! Native shell and island (issues #11/#12/#13).
//!
//!   cargo run -- --self-test [--frames N]   # deterministic transition self-test
//!   cargo run -- --matrix                    # pure Golden Matrix probe, no window
//!   cargo run -- --matrix --json             # machine-readable report on stdout
//!   cargo run -- --matrix --json-out <path>  # machine-readable report to file
//!   cargo run -- --matrix --fixture <path>   # probe an alternate fixture
//!   cargo run                                # live island with a message loop
//!
//! No Electron, WebView2, or Tauri runtime is linked or started. One process
//! owns one AppState; the render host receives immutable frame snapshots and
//! reports interaction intents back. The `--matrix` path touches no Win32/GPU/
//! network resource: it evaluates the fixture against the same pure modules
//! and exits nonzero on any mismatch.

mod app_state;
mod capture;
mod clock;
mod controls;
mod diagnose;
mod extras;
mod expanded_ui;
mod geometry;
mod golden;
mod host;
mod media;
mod notifications;
mod panels;
mod pill_content;
mod settings;
mod shell;
mod stubs;
mod utility;

use app_state::{AppState, Intent, IslandMode, OpenSource};
use clock::ClockSnapshot;
use geometry::{GeometrySettings, IslandPosition, IslandScale, IslandStyle, MonitorRect};
use host::RenderHost;
use panels::PanelId;
use serde_json::Value;
use settings::{SettingIntent, SettingsPage, SettingsStore, SETTINGS_PAGES};
use std::env;
use windows::core::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, GetMessageW, MSG, SetTimer, TranslateMessage, WM_TIMER,
};

const DETERMINISTIC_MONITOR: MonitorRect = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
const CLOCK_TIMER_ID: u32 = 1;

fn print_banner() {
    println!("============================================================");
    println!(" A E O L I A  -  NATIVE SHELL + EXPANDED MODE (issue #13)");
    println!();
    println!(" Pure native Rust/Win32/D3D11. No Electron, WebView2 or Tauri.");
    println!(" One canonical AppState; renderers get immutable snapshots.");
    println!(" Frame order: HLSL glass -> D2D/DirectWrite -> egui (Expanded only) -> Present.");
    println!(" Pill: no egui input/draw. Expanded: measured card, tab strip, Today, grid.");
    println!("============================================================");
}

fn print_shader_hashes() {
    println!("[shader] build status = {}", env!("AEOLIA_SHADER_STATUS"));
    println!("[shader] candy variant = {}", env!("AEOLIA_CANDY_STATUS"));
    let hashes = include_str!(concat!(env!("OUT_DIR"), "/SOURCE_HASHES.txt"));
    for line in hashes.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        println!("[shader] {line}");
    }
}

fn fixture_settings(row: &golden::GoldenRow) -> GeometrySettings {
    GeometrySettings {
        position: IslandPosition::parse(&row.fixture.settings.position),
        style: IslandStyle::parse(&row.fixture.settings.style),
        scale: IslandScale::parse(&row.fixture.settings.scale),
        edge_margin: row.fixture.settings.edge_margin,
        offset_x: row.fixture.settings.offset_x,
        offset_y: row.fixture.settings.offset_y,
        card_width: row.fixture.settings.card_width,
        animation_ms: row.fixture.settings.animation_ms,
    }
    .clamped()
}

/// Read one persisted field through the same serde view the Golden Matrix
/// uses. Unknown keys resolve to Null, which fails the comparison honestly.
fn core_json_value(core: &settings::CoreSettings, key: &str) -> Value {
    serde_json::to_value(core)
        .ok()
        .and_then(|v| v.get(key).cloned())
        .unwrap_or(Value::Null)
}

/// One exact default-state string per page, checked before any edit. The full
/// post-edit fingerprint is checked against the committed Golden Matrix row.
fn default_page_string(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::General => "Startup|Run at startup|Daftarkan Aeolia ke login Windows.|toggle|off",
        SettingsPage::Appearance => "Island style|Dynamic|A floating pill with a shadow.|choice|on",
        SettingsPage::Robot => "Eye colour|#46e0dc||swatch|on",
        SettingsPage::Island => "Placement|Monitor|Layar yang dipakai.|segment|Main display",
        SettingsPage::Panels => "Visible tabs|Web||tabchip|on",
        SettingsPage::Keys => "Global shortcuts|Open or close the island|Contoh: Ctrl+Alt+N|text|Ctrl+Alt+N",
        SettingsPage::Music => "Tampilan music card|Visualizer|Gaya indikator pemutaran di pill dan music card.|segment|Pixels",
        SettingsPage::Meetings => "Mode rapat|Kontrol kamera|Shortcut aplikasi rapat, izin kamera Windows (HKCU, tanpa admin), atau keduanya. Mode izin membaca status dari Windows setelah perubahan.|segment|Keduanya",
        SettingsPage::Calendar => "Agenda|Hitung mundur agenda|Tampilkan sisa waktu menuju acara berikutnya.|toggle|on",
        SettingsPage::Worship => "Sesuaikan dengan ibadah Anda|Jadwal sholat|Perkiraan astronomis 5 waktu, 9 kota.|choice|on",
        SettingsPage::Capture => "Pintasan|Ctrl+Shift+S|Matikan bila pintasan ini dipakai aplikasi lain.|segment|Aktif",
        SettingsPage::About => "Aeolia Island|Version|Build yang sedang berjalan.|note|1.2.5",
    }
}

/// Representative real edit for each page. About has no controls (it is
/// informational), so its deterministic state change is the navigation itself.
fn page_change(page: SettingsPage) -> Option<(SettingIntent, &'static str, Value)> {
    match page {
        SettingsPage::General => Some((SettingIntent::SetBool("hiddenUntilHover".into(), true), "hiddenUntilHover", Value::Bool(true))),
        SettingsPage::Appearance => Some((SettingIntent::SetText("surface".into(), "Liquid glass".into()), "surface", Value::String("Liquid glass".into()))),
        SettingsPage::Robot => Some((SettingIntent::SetText("robotEyeColor".into(), "#b48cff".into()), "robotEyeColor", Value::String("#b48cff".into()))),
        SettingsPage::Island => Some((SettingIntent::SetText("monitor".into(), "cursor".into()), "monitor", Value::String("cursor".into()))),
        SettingsPage::Panels => Some((SettingIntent::SetStringList("visibleTabs".into(), vec!["web".into()]), "visibleTabs", serde_json::json!(["web"]))),
        SettingsPage::Keys => Some((SettingIntent::SetText("hotkeyOpen".into(), "Ctrl+Shift+N".into()), "hotkeyOpen", Value::String("Ctrl+Shift+N".into()))),
        SettingsPage::Music => Some((SettingIntent::SetBool("pillLyrics".into(), true), "pillLyrics", Value::Bool(true))),
        SettingsPage::Meetings => Some((SettingIntent::SetBool("meetingAuto".into(), false), "meetingAuto", Value::Bool(false))),
        SettingsPage::Calendar => Some((SettingIntent::SetBool("weatherEnabled".into(), true), "weatherEnabled", Value::Bool(true))),
        SettingsPage::Worship => Some((SettingIntent::SetText("worshipMode".into(), "other".into()), "worshipMode", Value::String("other".into()))),
        SettingsPage::Capture => Some((SettingIntent::SetText("captureShortcut".into(), "off".into()), "captureShortcut", Value::String("off".into()))),
        SettingsPage::About => None,
    }
}

/// Render the current canonical state: resize the window/swap chain to the
/// measured geometry, feed queued Win32 input to egui only while Expanded,
/// then apply any intents egui reported. This is the ONLY bridge from render
/// back to state; the host never writes AppState itself.
fn render_and_apply(hwnd: HWND, host: &mut RenderHost, state: &mut AppState) -> Result<host::FrameReport> {
    let snapshot = state.snapshot();
    shell::apply_physical_bounds(hwnd, snapshot.physical_rect)?;
    host.resize(snapshot.physical_rect.width, snapshot.physical_rect.height)?;
    let events = if snapshot.mode.egui_input() {
        shell::drain_input()
    } else {
        // Pill must never feed input to egui; discard anything queued while
        // the island was Expanded and has just closed.
        let _ = shell::drain_input();
        Vec::new()
    };
    let (frame, intents) = host.render_frame(&snapshot, &events)?;
    println!(
        "[frame {:<2}] {} | {} | glass={} d2d={} egui={} | Present(hr=0x{:08x})",
        frame.frame,
        frame.state_line.split(" clock=").next().unwrap_or(&frame.state_line),
        snapshot.geometry_line(),
        frame.glass_draw,
        frame.d2d_draw,
        frame.egui_draw,
        frame.present_hr as u32
    );
    for intent in intents {
        println!("[intent] {}", intent.label());
        state.apply(intent);
    }
    shell::set_mode(state.mode);
    Ok(frame)
}

/// Parse a small inline Pill fixture for the self-test. Uses the same serde
/// view as the Golden Matrix, so a missing field resolves to the honest
/// `PillFixture::default()` value.
fn pill_fixture(json: &str) -> crate::pill_content::PillFixture {
    serde_json::from_str(json).expect("inline Pill fixture must parse")
}

/// Build a fresh deterministic state, inject the Pill fixture, then apply the
/// listed intents. Fresh launch arms the greeting and evaluates the meeting
/// edge, matching the Golden Matrix path exactly.
fn pill_self_test_state(pill_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_pill_fixture(&pill_fixture(pill_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable Pill state for one step and assert the expected
/// content facts through the same checker the Golden Matrix uses (issue #16).
fn check_pill_step(
    label: &str,
    snapshot: &app_state::FrameSnapshot,
    expected: &golden::PillExpected,
    failures: &mut i32,
) {
    let pill = &snapshot.pill;
    println!("[pill {}] {}", label, pill.content_line());
    println!("[pill {}] {}", label, pill.marks());
    println!("[pill {}] {}", label, snapshot.state_line());
    for mismatch in expected.mismatches(pill) {
        eprintln!("[pill {label}] {mismatch}");
        *failures += 1;
    }
}

/// Parse an inline notification fixture for the self-test. Missing fields fall
/// back to honest defaults (no notices, fixture adapters, no live DB).
fn notification_fixture(json: &str) -> crate::notifications::NotificationFixture {
    serde_json::from_str(json).expect("inline notification fixture must parse")
}

/// Fresh canonical state with an injected notification fixture and deterministic
/// notice intents applied. No OS, wall-clock, clipboard or network is touched.
fn notification_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_notification_fixture(&notification_fixture(fixture_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test notice intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable notification state for one deterministic step.
fn check_notification_step(label: &str, snapshot: &app_state::FrameSnapshot) {
    let n = &snapshot.notifications;
    println!(
        "[notice {}] banner={}/{} title='{}' body='{}' remaining={} context={} mini_awake={} widened={}px",
        label,
        if n.banner_active { "on" } else { "off" },
        n.banner_tone,
        n.banner_title,
        n.banner_body,
        n.banner_remaining_ms,
        n.banner_context,
        n.banner_mini_awake,
        n.widened_pill_width
    );
    println!("[notice {}] banner_shown={:?}", label, n.banner_shown);
    println!(
        "[notice {}] hint={}/'{}' remaining={} dismissals={}",
        label, n.hint_visible, n.hint_text, n.hint_remaining_ms, n.hint_dismissals
    );
    println!(
        "[notice {}] service={}/{} '{}'",
        label, n.service_visible, n.service_tone, n.service_text
    );
    println!(
        "[notice {}] notices={} titles={:?} toast_emitted={} polls={}",
        label, n.notice_count_text, n.notice_titles, n.toast_emitted, n.toast_polls
    );
    println!(
        "[notice {}] launch via={} target='{}' focused={} code={} reply='{}' held={}",
        label, n.launch_via, n.launch_target, n.launch_focused, n.launch_code, n.reply_hint,
        n.held_during_meeting
    );
    for line in &n.lines {
        println!("[notice {}] {}", label, line);
    }
}

fn expect_notice(ok: bool, message: &str, failures: &mut i32) {
    if !ok {
        eprintln!("[notice] FAIL {message}");
        *failures += 1;
    }
}

/// Parse an inline media fixture for the self-test. Missing fields resolve to
/// the honest inert defaults (no detected media, no live network).
fn media_fixture(json: &str) -> crate::media::MediaFixture {
    serde_json::from_str(json).expect("inline media fixture must parse")
}

/// Fresh canonical state with injected media fixture and deterministic intents.
/// No OS window list, HTTP request or audio device is touched.
fn media_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_media_fixture(&media_fixture(fixture_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test media intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable media/lyrics/colors/adhan state plus both panel
/// string sets for one deterministic step (issue #18).
fn check_media_step(label: &str, snapshot: &app_state::FrameSnapshot) {
    let m = &snapshot.media;
    println!(
        "[media {}] title='{}' playing={} smtc={} fallback='{}'/'{}'",
        label, m.media_title, m.media_playing, m.smtc_available, m.fallback_title, m.fallback_sub
    );
    println!(
        "[media {}] lyric text='{}' at={:.2} total={:.2} state={} play={} rate={} lines={} kind={}",
        label, m.lyric_text, m.lyric_at, m.lyric_total, m.lyric_state, m.lyric_play_label,
        m.lyric_rate, m.lrc_lines, m.lrc_kind
    );
    println!(
        "[media {}] colors source={} gradient={} palette={:?}",
        label, m.palette_source, m.gradient, m.palette
    );
    println!(
        "[media {}] adhan outcome={} notify='{}' pill='{}'",
        label, m.adhan_outcome, m.adhan_notify, snapshot.pill.media.base_title
    );
    for line in &m.lines {
        println!("[media {}] {line}", label);
    }
    println!("[media {}] music title='{}' sub='{}' time={}/{} meta='{}' state={} play={} rate={}",
        label, m.music.title, m.music.sub, m.music.time_cur, m.music.time_end,
        m.music.lyric_meta, m.music.lyric_state, m.music.lyric_play, m.music.rate);
    println!("[media {}] sholat city={} next={}/{} countdown='{}' moon={} times={:?} hint='{}'",
        label, m.sholat.city, m.sholat.next_name, m.sholat.next_time,
        m.sholat.countdown, m.sholat.moon, m.sholat.times, m.sholat.hint);
}

/// Parse an inline utility fixture for the self-test. Missing fields resolve
/// to working-tree defaults; no OS file/clipboard/network state is read.
fn utility_fixture(json: &str) -> crate::utility::UtilityFixture {
    serde_json::from_str(json).expect("inline utility fixture must parse")
}

/// Fresh canonical state with an injected utility fixture and deterministic
/// intents. The UI never mutates state here; `AppState::apply` does.
fn utility_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_utility_fixture(&utility_fixture(fixture_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test utility intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable utility view for one deterministic step (issue #19).
fn check_utility_step(label: &str, snapshot: &app_state::FrameSnapshot) {
    let u = &snapshot.utility;
    println!("[utility {}] web sites={} first='{}' add='{}' save='{}' native='{}'",
        label, u.web.sites.len(),
        u.web.sites.first().map(|s| s.0.as_str()).unwrap_or(""),
        u.web.add_site, u.web.save_label, u.web.native_note);
    println!("[utility {}] shelf drop='{}' empty='{}' rows={:?}",
        label, u.shelf.drop_label, u.shelf.empty_text, u.shelf.rows);
    println!("[utility {}] clipboard count='{}' clear='{}' hint='{}' rows={:?}",
        label, u.clipboard.count_text, u.clipboard.clear_label, u.clipboard.hint, u.clipboard.rows);
    println!("[utility {}] timer chips={:?} stop='{}' text='{}'",
        label, u.timer.chips, u.timer.stop_label, u.timer.text);
    println!("[utility {}] reminders title='{}' sub='{}' badge={} toggle={} chips={:?} text='{}'",
        label, u.reminders.title, u.reminders.sub, u.reminders.badge,
        u.reminders.toggle, u.reminders.chips, u.reminders.text);
    println!("[utility {}] water title='{}' badge={} now='{}' add='{}' schedule='{}' toggle={} sound={}",
        label, u.water.title, u.water.badge, u.water.now_text, u.water.add_label,
        u.water.schedule, u.water.toggle_label, u.water.sound_on);
    for line in &u.lines {
        println!("[utility {}] {line}", label);
    }
}

/// Deterministic capture output directory used only by `--self-test`. It is
/// reset at the start of every run so file names and artifact counts are
/// reproducible and stale PNGs cannot mask a failed write.
fn capture_selftest_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("aeolia-capture-selftest")
}

/// Parse an inline capture fixture. Serde defaults cover every omitted field,
/// so each step only states the scenario it actually exercises.
fn capture_fixture(json: &str) -> crate::capture::CaptureFixture {
    serde_json::from_str(json).expect("inline capture fixture must parse")
}

/// Fresh canonical state with an injected capture fixture and deterministic
/// intents. Adapters only report results; `AppState::apply` owns mutation.
fn capture_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_capture_fixture(&capture_fixture(fixture_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test capture intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable capture state for one deterministic step: every
/// fingerprint line plus every real PNG path written by that step.
fn check_capture_step(label: &str, snapshot: &app_state::FrameSnapshot, png_paths: &[String]) {
    let c = &snapshot.capture;
    println!("[capture {}] {}", label, c.summary());
    for line in &c.lines {
        println!("[capture {}] {line}", label);
    }
    for path in png_paths {
        println!("[capture {}] PNG {}", label, path);
    }
}

/// Fixture-backed OS panels (issues #17-#20). Kept in a separate function so
/// debug builds do not allocate a ~900 KB stack frame in self_test (the
/// frame must leave room for the render host / D3D11 device creation).
fn self_test_os_panels(failures: &mut i32) {
    // ---- Issue #17: notifications end to end, deterministic and DB-free ----
    println!("------------------------------------------------------------");
    println!("[self-test] Notifications: arrival -> FIFO banner -> open/reply -> hint -> dismissal -> cleanup");
    const NOTICE_FIXTURE: &str = r#"{
      "high_water": "0",
      "toasts": [
        {"id":"1","aumid":"5319275A.WhatsAppDesktop!App","at":"134000000000000000","payload":"<toast><text>Pesan WhatsApp</text><text>Halo dari Andi</text></toast>"},
        {"id":"2","aumid":"Discord","at":"134000000000000001","payload":"<toast><text>Pesan Discord</text><text>Halo dari Budi</text></toast>"}
      ],
      "service": {"meeting":true,"meeting_app":"Zoom","online":true,"resume_offer":false}
    }"#;
    macro_rules! expect {
        ($ok:expr, $message:expr) => {
            expect_notice($ok, $message, &mut *failures)
        };
    }
    macro_rules! expect_media {
        ($ok:expr, $message:expr) => {
            expect_notice($ok, $message, &mut *failures)
        };
    }

    // 1: notifier arrival. Both rows parse, the newest notice heads the panel
    // while the oldest heads the FIFO banner. The meeting must NOT hold them.
    let s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts"]);
    check_notification_step("01 arrival", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.notice_count_text == "2 notices", "expected 2 arrived notices");
    expect!(n.notice_titles == vec!["Pesan Discord", "Pesan WhatsApp"], "newest-first panel order");
    expect!(n.banner_active && n.banner_title == "Pesan WhatsApp", "oldest notice heads FIFO banner");
    expect!(n.banner_shown == vec!["Pesan WhatsApp"], "banner FIFO order");
    expect!(n.toast_emitted == 2 && n.toast_polls == 1, "toast parse count");
    expect!(n.widened_pill_width == 400, "BANNER_EXTRA widens 150px pill to 400px");
    expect!(!n.held_during_meeting, "notices must never be held during a meeting");
    expect!(n.service_text == "Meeting mode · Zoom. Notifikasi tetap masuk.", "service bar exact string");

    // 2: 4200 ms elapses, 350 ms gap, then the second banner appears.
    let s = notification_self_test_state(
        NOTICE_FIXTURE,
        &["PollToasts", "Tick(4200)", "Tick(350)"],
    );
    check_notification_step("02 banner FIFO timing", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.banner_active && n.banner_title == "Pesan Discord", "second banner after 4200+350 ms");
    expect!(n.banner_shown == vec!["Pesan WhatsApp", "Pesan Discord"], "FIFO shown order");
    expect!(n.banner_remaining_ms == 4200, "each banner restarts its 4200 ms timer");

    // 3: open focuses via an intent adapter, but focus is never claimed as real.
    let s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts", "NoticeOpen"]);
    check_notification_step("03 open honesty", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.launch_code == "none", "open accepted by fixture");
    expect!(!n.launch_focused, "simulated focus must stay false");
    expect!(n.launch_target == "shell:AppsFolder\\Discord", "AUMID focus target recorded");

    // 4: reply is unsupported inline: it opens the app, writes no clipboard and
    // never auto-pastes a protocol URL.
    let s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts", "NoticeReply"]);
    check_notification_step("04 reply unsupported", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.reply_hint == "Perintah dibuka diterima Windows · cek jendela aplikasi", "unfocused reply hint");
    expect!(n.lines.iter().any(|l| l.contains("clipboard_writes=0") && l.contains("auto_pastes=0")), "no clipboard/auto-paste");

    // 5-6: the 4200 ms open-state hint strip and explicit dismissal.
    let s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts", "HintShow"]);
    check_notification_step("05 hint strip", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.hint_visible && n.hint_remaining_ms == 4200, "hint lasts 4200 ms");
    expect!(n.hint_text == "Discord · Halo dari Budi", "hint exact 'app · body' string");

    let s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts", "HintShow", "HintDismiss"]);
    check_notification_step("06 hint dismissal", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(!n.hint_visible && n.hint_dismissals == 1, "hint dismissal clears the strip");

    // 7: a banner arriving in mini wakes the notch to pill and returns to mini
    // when the banner ends (island.ts:129-152).
    let s = notification_self_test_state(
        NOTICE_FIXTURE,
        &["BannerContext(mini)", "PollToasts"],
    );
    check_notification_step("07 mini queue", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(!n.banner_active && n.banner_context == "mini", "mini never shows a banner overlay");
    expect!(n.banner_shown.is_empty(), "queued banner not shifted in mini");

    let s = notification_self_test_state(
        NOTICE_FIXTURE,
        &["BannerContext(mini)", "PollToasts", "Tick(400)", "Tick(4200)"],
    );
    check_notification_step("08 mini wake and return", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.banner_context == "mini" && !n.banner_mini_awake, "notch returns to mini after banner");

    // 9: opening the card clears the pill banner overlay and timers.
    let s = notification_self_test_state(
        NOTICE_FIXTURE,
        &["PollToasts", "BannerContext(open)"],
    );
    check_notification_step("09 overlay cleanup", &s.snapshot());
    expect!(!s.snapshot().notifications.banner_active, "open card clears banner overlay");

    // 10: clear all notices and verify the exact empty string.
    let s = notification_self_test_state(
        NOTICE_FIXTURE,
        &["PollToasts", "NoticesClear"],
    );
    check_notification_step("10 clear notices", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(n.notice_count_text == "0 notices", "clear all empties the panel");
    expect!(n.lines.iter().any(|l| l.contains("Belum ada notifikasi dari aplikasi.")), "empty notice string");

    // 11-12: honest permission-denied, missing-source and recorded DB contract.
    const DENIED_FIXTURE: &str = r#"{
      "high_water":"0","notice_open_links":false,
      "toasts":[{"id":"1","aumid":"WhatsApp","at":"1","payload":"<toast><text>Halo</text><text>Dunia</text></toast>"}]
    }"#;
    let s = notification_self_test_state(DENIED_FIXTURE, &["PollToasts", "NoticeOpen"]);
    check_notification_step("11 denied open", &s.snapshot());
    expect!(s.snapshot().notifications.launch_code == "disabled", "disabled notice links are honest");

    const UNKNOWN_FIXTURE: &str = r#"{
      "high_water":"0",
      "toasts":[{"id":"1","aumid":"UnknownApp","at":"1","payload":"<toast><text>Halo</text><text>Dunia</text></toast>"}]
    }"#;
    let s = notification_self_test_state(UNKNOWN_FIXTURE, &["PollToasts", "NoticeOpen"]);
    check_notification_step("12 missing source", &s.snapshot());
    expect!(s.snapshot().notifications.launch_code == "unknown-app", "unknown source is honest");
    for line in &s.snapshot().notifications.lines {
        if line.starts_with("toast|") {
            expect!(line.contains("live_db=false"), "no live wpndatabase.db in self-test");
            expect!(line.contains("read_only=true"), "recorded request is read-only");
        }
    }

    // 13: the meeting rising edge queues its own banner. It never suppresses
    // notice arrival — the two banner sources share one FIFO queue.
    let mut s = notification_self_test_state(NOTICE_FIXTURE, &["PollToasts"]);
    s.notifications.meeting_rising_edge("Zoom");
    check_notification_step("13 meeting banner", &s.snapshot());
    let n = &s.snapshot().notifications;
    expect!(
        n.lines.iter().any(|l| l.starts_with("banner|") && l.contains("queued=") && l.contains("Meeting mode")),
        "meeting banner queued behind the notice banner"
    );
    expect!(
        n.notice_count_text == "2 notices",
        "meeting must not hold or drop arriving notices"
    );
    expect!(
        crate::notifications::MEETING_CALLOUT_MS == 2400,
        "meeting call animation is 2.4 s"
    );

    // ---- Issue #18: media, lyrics, colors, adhan and both panels --------
    println!("------------------------------------------------------------");
    println!("[self-test] Media: title -> LRC -> colors -> adhan -> Music/Sholat panels (fixture only)");
    expect_media!(true, "media section entered");

    const MEDIA_WINDOWS: &str = r#"{"windows":[{"process":"chrome.exe","title":"Lagu - Artis - YouTube Music"}]}"#;
    // 1: window-title detection; the same state feeds the Pill marquee and
    // both panels. No SMTC source is claimed.
    let s = media_self_test_state(MEDIA_WINDOWS, &["PollMedia"]);
    check_media_step("01 title", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(m.media_title == "Lagu - Artis" && m.media_playing, "fixture window-title detection");
    expect_media!(!m.smtc_available, "never claim an SMTC source");
    expect_media!(s.snapshot().pill.media.base_title == "Lagu - Artis", "Pill marquee consumes same media state");

    // 2: no window title and no player -> honest title-derived fallback.
    let s = media_self_test_state(r#"{"windows":[]}"#, &["PollMedia"]);
    check_media_step("02 fallback", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(!m.media_playing && m.media_title.is_empty(), "no media is not fabricated");
    expect_media!(m.fallback_title == "Tidak ada lagu" && m.fallback_sub == "Putar musik di pemutar mana pun",
        "exact title-derived fallback copy");

    // 3: synced LRC fixture -> parse + auto-start without the Mulai click.
    const LRC_FIXTURE: &str = r#"{"windows":[{"process":"chrome.exe","title":"Lagu - Artis - YouTube Music"}],"lyrics":{"get":{"synced_lyrics":"[0:00.00]Satu\n[0:02.50]Dua\n[0:05.00]Tiga"}}}"#;
    let s = media_self_test_state(LRC_FIXTURE, &["PollMedia", "FetchLyrics"]);
    check_media_step("03 lrc", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(m.lrc_lines == 3 && m.lrc_kind == "LRC", "LRC parse line count and kind");
    expect_media!(m.lyric_total == 5.0, "lyric total is the final timestamp");
    expect_media!(m.lyric_text == "Satu" && m.lyric_state == "Berputar", "auto-LRC starts the timeline");
    expect_media!(m.music.title == "Artis" && m.music.sub == "Lagu", "Music panel track copy");
    expect_media!(m.music.lyric_meta == "3 baris · LRC" && m.music.rate == "1,0×", "Music panel lyric copy");

    // 4: offset and speed applied live to the deterministic progress clock.
    let s = media_self_test_state(LRC_FIXTURE, &[
        "PollMedia", "FetchLyrics", "SetFloat(lyricsSpeed,1.5)",
        "SetFloat(lyricsOffsetSec,-2)", "LyricTick(2500)",
    ]);
    check_media_step("04 offset-speed", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!((m.lyric_at - 1.75).abs() < 0.01, "speed 1.5 and offset -2 applied to progress");
    expect_media!(m.lyric_rate == "1,5×", "rate copy uses Indonesian comma");

    // 5: missing network and malformed lyrics report honestly; manual LRC
    // from Settings is the only remaining source.
    const OFFLINE: &str = r#"{"windows":[{"process":"chrome.exe","title":"Lagu - Artis - YouTube Music"}],"lyrics":{"network_available":false,"get":{"synced_lyrics":"no timestamp here"}}}"#;
    let s = media_self_test_state(OFFLINE, &["PollMedia", "FetchLyrics"]);
    check_media_step("05 offline", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(m.lines.iter().any(|l| l.contains("error=true")), "offline fetch is honest");
    expect_media!(m.music.lyric_meta == "Belum ada lirik", "no invented lyric lines");

    // 6: iTunes fixture search -> decoded palette -> documented deep hex.
    const ITUNES: &str = r##"{"windows":[{"process":"chrome.exe","title":"Lagu - Artis - YouTube Music"}],"colors":{"search_results":[{"track_name":"Lagu","artwork_url_100":"https://is1.example/abc/100x100bb.jpg"}],"artwork_colors":["#808080","#808080","#808080"]}}"##;
    let s = media_self_test_state(ITUNES, &["PollMedia", "FetchColors"]);
    check_media_step("06 colors-itunes", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(m.palette_source == "itunes" && m.palette.is_some(), "iTunes fixture palette");
    expect_media!(m.lines.iter().any(|l| l.contains("300x300bb.jpg")), "artwork upgrade recorded");

    // 7: no artwork -> deterministic g0..g5 fallback palette, exact hex.
    let s = media_self_test_state(MEDIA_WINDOWS, &["PollMedia", "FetchColors"]);
    check_media_step("07 colors-fallback", &s.snapshot());
    let snap = s.snapshot();
    let m = &snap.media;
    expect_media!(m.palette_source == "fallback" && m.gradient == "g5", "deterministic g0 fallback");
    let p = m.palette.as_ref().expect("fallback palette");
    expect_media!(p.c1 == "#2a7a7a" && p.c2 == "#1f4278" && p.c3 == "#101f38", "exact g0 hex values");

    // 8: adhan trigger outcomes with honest audio-support state.
    let s = media_self_test_state(r#"{"adhan":{"slot":"Dzuhur"}}"#,
        &["SetBool(adhanEnabled,true)", "AdhanTrigger(Dzuhur)"]);
    check_media_step("08 adhan-beep", &s.snapshot());
    expect_media!(s.snapshot().media.adhan_outcome == "beep", "no file -> 740 Hz beep");
    expect_media!(s.snapshot().media.adhan_notify == "Dzuhur sudah masuk.", "exact worship notice copy");
    let s = media_self_test_state(r#"{"adhan":{"slot":"Subuh","file_present":true}}"#, &[
        "SetBool(adhanEnabled,true)", "SetText(adhanFile,C://adhan.mp3)", "AdhanTrigger(Subuh)",
    ]);
    check_media_step("09 adhan-file", &s.snapshot());
    expect_media!(s.snapshot().media.adhan_outcome == "file", "Fajr recitation with file");
    let s = media_self_test_state(r#"{"adhan":{"slot":"Subuh","file_present":true}}"#, &[
        "SetBool(adhanEnabled,true)", "SetText(adhanFile,C://adhan.mp3)",
        "SetBool(adhanFajr,false)", "AdhanTrigger(Subuh)",
    ]);
    check_media_step("10 adhan-fajr-optout", &s.snapshot());
    expect_media!(s.snapshot().media.adhan_outcome == "beep", "Fajr opt-out uses short beep");
    let s = media_self_test_state(r#"{"adhan":{"slot":"Dzuhur"}}"#, &["AdhanTrigger(Dzuhur)"]);
    check_media_step("11 adhan-disabled", &s.snapshot());
    expect_media!(s.snapshot().media.adhan_outcome == "disabled", "adhan disabled by default");
    let s = media_self_test_state("{}", &["BeepTest"]);
    check_media_step("12 beep-test", &s.snapshot());
    expect_media!(s.snapshot().media.lines.iter().any(|l| l.contains("tone_hz=660")), "660 Hz speaker test");

    // 9: both panels are real fixture-backed registry entries with exact copy.
    let mut panels_state = media_self_test_state(LRC_FIXTURE, &["PollMedia", "FetchLyrics"]);
    panels_state.apply(Intent::Open(OpenSource::Click));
    panels_state.apply(Intent::SelectTab(PanelId::Music));
    let snap = panels_state.snapshot();
    check_media_step("13 panel-music", &snap);
    expect_media!(snap.expanded.as_ref().unwrap().active_status == "IMPLEMENTED", "Music panel implemented");
    expect_media!(snap.media.music.title == "Artis" && snap.media.music.sub == "Lagu", "Music panel track");
    let mut panels_state = media_self_test_state("{}", &[]);
    panels_state.apply(Intent::Open(OpenSource::Click));
    panels_state.apply(Intent::SelectTab(PanelId::Sholat));
    let snap = panels_state.snapshot();
    check_media_step("14 panel-sholat", &snap);
    expect_media!(snap.expanded.as_ref().unwrap().active_status == "IMPLEMENTED", "Sholat panel implemented");
    expect_media!(snap.media.sholat.city == "Jakarta" && snap.media.sholat.times.len() == 5, "five Jakarta prayer rows");
    expect_media!(snap.media.sholat.hint.contains("Bukan jadwal resmi Kemenag"), "honest prayer-time hint");
    expect_media!(snap.media.sholat.hint.starts_with("Perkiraan astronomis (Fajr 20°, Isha 18°)."), "exact prayer hint copy");

    // ---- Issue #19: deterministic utility panel walk --------------------
    // No embedded browser, clipboard write, OS file, notification or audio
    // device is touched. Only intents and fixture outcomes are asserted.
    println!("------------------------------------------------------------");
    println!("[self-test] Utility panels A: Web/Shelf/Clipboard/Timer/Reminders/Water (fixture only)");
    macro_rules! expect_utility {
        ($ok:expr, $message:expr) => {
            expect_notice($ok, $message, &mut *failures)
        };
    }

    // 1: all six panels are implemented registry entries with exact labels.
    for tab in [
        PanelId::Web, PanelId::Shelf, PanelId::Clipboard,
        PanelId::Timer, PanelId::Reminders, PanelId::Water,
    ] {
        let mut s = utility_self_test_state("{}", &[]);
        s.apply(Intent::Open(OpenSource::Click));
        s.apply(Intent::SelectTab(tab));
        let snap = s.snapshot();
        check_utility_step(&format!("01 panel-{}", tab.token()), &snap);
        expect_utility!(snap.expanded.as_ref().unwrap().active_status == "IMPLEMENTED",
            "utility panel must be implemented");
        expect_utility!(snap.expanded.as_ref().unwrap().active_tab == tab,
            "utility panel tab must be selectable");
    }

    // 2: Web default copy and http/https gated open intent.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("02 web-default", &snap);
    let w = &snap.utility.web;
    expect_utility!(w.sites.len() == 3 && w.sites[0].0 == "YT Music" && w.sites[0].1 == "music.youtube.com",
        "exact default site copy");
    expect_utility!(w.add_site == "+ Add a site" && w.save_label == "Simpan", "exact add-site form copy");
    let s = utility_self_test_state("{}", &["WebOpen(https://www.youtube.com)", "WebAddSite(Cat|https://cat.test)"]);
    let snap = s.snapshot();
    check_utility_step("03 web-open", &snap);
    expect_utility!(snap.utility.web_open_outcome == "intent-only", "open is intent only");
    expect_utility!(snap.utility.web.sites.len() == 4 && snap.utility.web.sites[3].1 == "cat.test", "fixture site added");
    expect_utility!(snap.utility.lines.iter().any(|l| l.contains("embedded_browser=false")), "no embedded browser claimed");
    let s = utility_self_test_state("{}", &["WebOpen(file:///C:/secret)"]);
    expect_utility!(s.snapshot().utility.web_open_outcome.contains("rejected"), "non-http URL rejected");

    // 3: Shelf empty copy and fixture-backed add.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("04 shelf-default", &snap);
    expect_utility!(snap.utility.shelf.drop_label == "Drop files here"
        && snap.utility.shelf.empty_text == "Shelf kosong. Seret file ke area di atas.",
        "exact shelf default copy");
    let s = utility_self_test_state("{}", &["ShelfAdd(catatan.txt|1536|3)"]);
    let snap = s.snapshot();
    check_utility_step("05 shelf-add", &snap);
    expect_utility!(snap.utility.shelf.rows[0].size == "1.5 KB" && snap.utility.shelf.rows[0].time == "3m",
        "exact shelf row size and relative time");

    // 4: Clipboard count/empty copy and the three transient feedback strings.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("06 clip-default", &snap);
    expect_utility!(snap.utility.clipboard.count_text == "0 item" && snap.utility.clipboard.clear_label == "Clear",
        "exact clipboard count and Clear copy");
    const CLIP_FIXTURE: &str = r#"{"clips":[{"id":"clip-1","text":"Halo   dunia","at_age_min":2}]}"#;
    let s = utility_self_test_state(CLIP_FIXTURE, &["ClipCopy(clip-1)"]);
    let snap = s.snapshot();
    check_utility_step("07 clip-copy", &snap);
    expect_utility!(snap.utility.clip_feedback == "Tersalin", "Salin feedback is exact");
    expect_utility!(snap.utility.lines.iter().any(|l| l.contains("real_clipboard_write=false")),
        "no real clipboard write claimed");
    expect_utility!(snap.utility.clipboard.rows[0].text == "Halo dunia", "whitespace collapsed like working tree");
    let s = utility_self_test_state(CLIP_FIXTURE, &["ClipPaste(clip-1)"]);
    let snap = s.snapshot();
    check_utility_step("08 clip-paste", &snap);
    expect_utility!(snap.utility.clip_feedback == "Ditempel", "Tempel feedback is exact");
    expect_utility!(snap.utility.auto_pastes == 0, "no auto-paste keystroke is synthesized");
    expect_utility!(snap.utility.lines.iter().any(|l| l.contains("real_keystroke=false")),
        "no real Ctrl+V keystroke is synthesized");
    let s = utility_self_test_state(CLIP_FIXTURE, &["ClipCopy(missing)"]);
    expect_utility!(s.snapshot().utility.clip_feedback == "Gagal", "failed clip action is honest");

    // 5: Timer chips, deterministic countdown, pause/resume and reset.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("09 timer-default", &snap);
    expect_utility!(snap.utility.timer.text == "Nothing running yet"
        && snap.utility.timer.chips == vec!["1 min", "5 min", "10 min"],
        "exact timer default copy");
    let s = utility_self_test_state("{}", &["TimerStart(1)", "TimerTick(30)", "TimerPause", "TimerResume"]);
    let snap = s.snapshot();
    check_utility_step("10 timer-countdown", &snap);
    expect_utility!(snap.utility.timer.text == "0:30 tersisa", "exact timer countdown copy");
    let s = utility_self_test_state("{}", &["TimerStart(5)", "TimerReset"]);
    expect_utility!(s.snapshot().utility.timer.text == "Nothing running yet", "Stop resets the timer");

    // 6: Eye break reminder default, active countdown and alarm outcome.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("11 eye-default", &snap);
    expect_utility!(snap.utility.reminders.title == "Eye break reminder"
        && snap.utility.reminders.sub == "Istirahatkan mata secara berkala"
        && snap.utility.reminders.badge == "Mati"
        && snap.utility.reminders.toggle == "Off",
        "exact eye reminder default copy");
    let s = utility_self_test_state("{}", &["EyeSetMin(30)", "EyeTick(70)", "EyeTry"]);
    let snap = s.snapshot();
    check_utility_step("12 eye-active", &snap);
    expect_utility!(snap.utility.reminders.badge == "Aktif" && snap.utility.reminders.toggle == "On",
        "active eye badge and toggle");
    expect_utility!(snap.utility.reminders.text == "Pengingat berikutnya dalam 28:50 · lihat jauh 20 detik.",
        "exact eye countdown copy");
    expect_utility!(snap.utility.eye_last.contains("Istirahatkan mata") && snap.utility.eye_last.contains("beep_hz=740"),
        "notification and beep are outcomes only");
    let s = utility_self_test_state("{}", &["EyeSetMin(45)", "EyeToggle"]);
    expect_utility!(s.snapshot().utility.reminders.badge == "Mati", "eye toggle off");

    // 7: Water defaults, +140 ml, steppers, Test and fixture-day reset.
    let s = utility_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_utility_step("13 water-default", &snap);
    expect_utility!(snap.utility.water.title == "Water reminder"
        && snap.utility.water.now_text == "0 dari 2L"
        && snap.utility.water.schedule == "14 kali sehari, sekitar 140 ml · 08.00–22.00",
        "exact water default copy");
    let s = utility_self_test_state("{}", &["WaterAdd", "WaterSetEnabled(true)", "WaterStep(goal+)", "WaterTest"]);
    let snap = s.snapshot();
    check_utility_step("14 water-add", &snap);
    expect_utility!(snap.utility.water.now_text == "140 dari 2L" && snap.utility.water.toggle_label == "Matikan",
        "+140 ml and activated state");
    expect_utility!(snap.utility.water.schedule == "14 kali sehari, sekitar 160 ml · 08.00–22.00",
        "goal stepper recomputes per-slot ml");
    expect_utility!(snap.utility.water_last.contains("Waktunya minum") && snap.utility.water_last.contains("beep_hz=740"),
        "water alarm is an outcome only");
    let s = utility_self_test_state(
        r#"{"water_ml":500,"water_day":"2026-11-21","water_enabled":true}"#,
        &["WaterTickDay(2026-11-22)"]);
    let snap = s.snapshot();
    check_utility_step("15 water-day-reset", &snap);
    expect_utility!(snap.utility.water.now_text == "0 dari 2L", "daily reset by fixture day");
    expect_utility!(snap.utility.lines.iter().any(|l| l.contains("water-day|day=2026-11-22|reset=true")),
        "daily reset recorded honestly");

    // ---- Issue #20: deterministic capture pipeline walk -----------------
    // The fixture backend writes REAL PNG bytes to a fixed temp directory.
    // Every artifact is read back and its signature + IHDR dimensions checked;
    // a lying outcome (blank/protected/denied/record) is a self-test failure.
    println!("------------------------------------------------------------");
    println!("[self-test] Capture: full/area/window PNG bytes, cancel, protected/denied honesty, glass seam, record NO-GO");
    macro_rules! expect_capture {
        ($ok:expr, $message:expr) => {
            expect_notice($ok, $message, &mut *failures)
        };
    }
    let cap_dir = capture_selftest_dir();
    if cap_dir.exists() {
        std::fs::remove_dir_all(&cap_dir).expect("capture self-test dir must reset");
    }
    std::fs::create_dir_all(&cap_dir).expect("capture self-test dir must be created");
    // Forward slashes are valid on Windows and need no JSON escaping.
    let cap_dir_token = cap_dir.to_string_lossy().replace('\\', "/");
    println!("[capture] deterministic output dir: {}", cap_dir.display());
    let fixture_json = |seq: usize, extra: &str| -> String {
        if extra.is_empty() {
            format!(r#"{{"backend":"fixture","capture_dir":"{cap_dir_token}","file_seq":{seq}}}"#)
        } else {
            format!(r#"{{"backend":"fixture","capture_dir":"{cap_dir_token}","file_seq":{seq},{extra}}}"#)
        }
    };
    let mut all_png_paths: Vec<String> = Vec::new();

    // 1: full / area / window each write exactly one real, decodable PNG whose
    //    dimensions match the deterministic fixture image (320x180).
    for (step, intent_token, mode, seq) in [
        ("01-full", "CaptureFull", "full", 1usize),
        ("02-area", "CaptureArea", "area", 2usize),
        ("03-window", "CaptureWindow", "window", 3usize),
    ] {
        let s = capture_self_test_state(&fixture_json(seq, ""), &[intent_token]);
        let snap = s.snapshot();
        let paths = s.capture.png_paths().to_vec();
        all_png_paths.extend(paths.iter().cloned());
        check_capture_step(step, &snap, &paths);
        let c = &snap.capture;
        expect_capture!(c.last_outcome == "ok", "capture outcome must be ok");
        expect_capture!(c.last_mode == mode, "capture mode must match the tile");
        expect_capture!(c.last_width == 320 && c.last_height == 180, "fixture PNG dimensions");
        expect_capture!(paths.len() == 1, "exactly one real PNG written per capture");
        if let Some(path) = paths.first() {
            expect_capture!(path.ends_with(".png"), "artifact must be a .png file");
            match capture::inspect_png(std::path::Path::new(path)) {
                Ok((w, h)) => {
                    println!("[capture {}] PNG verified: {}x{} {}", step, w, h, path);
                    expect_capture!((w, h) == (320, 180), "PNG IHDR dimensions must match state");
                }
                Err(e) => {
                    eprintln!("[capture {}] FAIL PNG verify: {}", step, e);
                    *failures += 1;
                }
            }
        }
        expect_capture!(c.lines.iter().any(|l| l.starts_with("capture-png|")), "PNG path fingerprint line");
        expect_capture!(c.status_text.starts_with(capture::CAP_SAVED_PREFIX), "saved status prefix");
    }

    // 2: Esc-in-area-cancel reports 'Dibatalkan' and writes no file.
    let s = capture_self_test_state(&fixture_json(4, r#""area_cancel":true"#), &["CaptureArea"]);
    let snap = s.snapshot();
    check_capture_step("04-area-cancel", &snap, s.capture.png_paths());
    expect_capture!(snap.capture.last_outcome == "cancelled", "area cancel outcome");
    expect_capture!(snap.capture.status_text == capture::CAP_CANCELLED, "exact cancel string");
    expect_capture!(snap.capture.last_path.is_empty() && s.capture.png_paths().is_empty(), "cancel writes no file");

    // 3: protected / denied / blank / missing adapters never claim success.
    for (step, extra, intent_token, expected) in [
        ("05-protected", r#""window_protected":true"#, "CaptureWindow", "protected"),
        ("06-denied", r#""screen_denied":true"#, "CaptureFull", "denied"),
        ("07-blank-window", r#""window_blank":true"#, "CaptureWindow", "blank-window"),
        ("08-no-window", r#""window_missing":true"#, "CaptureWindow", "no-window"),
        ("08b-no-screen", r#""screen_missing":true"#, "CaptureFull", "no-screen"),
    ] {
        let s = capture_self_test_state(&fixture_json(8, extra), &[intent_token]);
        let snap = s.snapshot();
        check_capture_step(step, &snap, s.capture.png_paths());
        expect_capture!(snap.capture.last_outcome == expected, "honest adapter failure outcome");
        expect_capture!(snap.capture.last_width == 0 && snap.capture.last_height == 0, "no image on failure");
        expect_capture!(s.capture.png_paths().is_empty(), "failed capture writes no PNG");
        expect_capture!(!snap.capture.status_text.starts_with(capture::CAP_SAVED_PREFIX), "no false saved status");
    }

    // 4: record screen stays an honest NO-GO: no encoder, no MP4/WebM, no PNG
    //    sequence renamed as a video, and supported=false in the snapshot.
    let s = capture_self_test_state(&fixture_json(9, ""), &["CaptureRecord"]);
    let snap = s.snapshot();
    check_capture_step("09-record-nogo", &snap, s.capture.png_paths());
    expect_capture!(snap.capture.last_outcome == "record-no-go", "record outcome is NO-GO");
    expect_capture!(!snap.capture.record_supported, "record is unsupported");
    expect_capture!(snap.capture.record_error == capture::CAP_RECORD_NOGO, "exact record NO-GO string");
    expect_capture!(snap.capture.record_note == capture::CAP_RECORD_HINT, "exact no-fabrication note");
    expect_capture!(snap.capture.last_path.is_empty() && s.capture.png_paths().is_empty(), "record writes no file");

    // 5: one desktop sample feeds the glass seam as raw RGBA (never base64).
    let s = capture_self_test_state(&fixture_json(10, ""), &["CaptureGlassSample"]);
    let snap = s.snapshot();
    check_capture_step("10-glass-sample", &snap, s.capture.png_paths());
    expect_capture!(snap.capture.glass_origin == "desktop", "glass origin is the desktop");
    expect_capture!(snap.capture.glass_supported, "glass sampling is supported");
    expect_capture!(!snap.capture.glass_base64, "no base64 frame stream on the glass seam");
    expect_capture!(snap.capture.glass_hash.len() == 16, "raw-byte hash is present");
    expect_capture!(snap.capture.glass_width == 64 && snap.capture.glass_height == 64, "glass sample dimensions");

    // 6: Buka folder is an intent-only result; no shell verb runs in self-test.
    let s = capture_self_test_state(&fixture_json(11, ""), &["CaptureFolder"]);
    let snap = s.snapshot();
    check_capture_step("11-open-folder", &snap, s.capture.png_paths());
    expect_capture!(snap.capture.folder_path == cap_dir_token, "folder path echoes the fixture dir");

    expect_capture!(all_png_paths.len() == 3, "full/area/window must write exactly three real PNGs");
    println!("[capture] real PNG artifacts ({}):", all_png_paths.len());
    for path in &all_png_paths {
        println!("[capture] {path}");
    }

}


/// Parse an inline Controls fixture. Missing fields resolve to the honest
/// defaults: unsupported brightness, registered hotkeys, no freed bytes.
fn controls_fixture(json: &str) -> crate::controls::ControlsFixture {
    serde_json::from_str(json).expect("inline Controls fixture must parse")
}

/// Fresh canonical state with an injected Controls / OS-adapter fixture and
/// deterministic intents. No keystroke, monitor query or working-set trim is
/// performed: adapters only report fixture results to `AppState::apply`.
fn controls_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    state.load_controls_fixture(&controls_fixture(fixture_json));
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test Controls intent must parse");
        state.apply(intent);
    }
    state
}

/// Print the full immutable Controls state for one deterministic step, then
/// let the harness assert exact facts through the same snapshot the renderer
/// reads (issue #21).
fn check_controls_step(label: &str, snapshot: &app_state::FrameSnapshot, failures: &mut i32) {
    let c = &snapshot.controls;
    println!(
        "[controls {}] panel tab='{}' brightness={}/{} value={} disabled={} volume={}",
        label, c.tab_label,
        if c.brightness_supported { "supported" } else { "unsupported" },
        c.brightness_value, c.brightness_value, c.brightness_disabled, c.volume_value
    );
    println!(
        "[controls {}] strip cpu={} ram={} clean='{}' hint='{}'",
        label, c.cpu_text, c.ram_text, c.clean_ram_label, c.hint
    );
    println!("[controls {}] tiles={:?}", label, c.tiles);
    println!(
        "[controls {}] hotkeys open={} play={} capture={}",
        label, c.hotkey_open, c.hotkey_play, c.hotkey_capture
    );
    for (key, result) in &c.hotkey_results {
        println!("[controls {}] hotkey-result {}='{}'", label, key, result);
    }
    println!(
        "[controls {}] media='{}' clean='{}' stats='{}' external_intents={:?}",
        label, c.media_last, c.clean_last, c.stats_last, c.open_external_intents
    );
    for line in &c.lines {
        println!("[controls {}] {}", label, line);
    }
    let _ = failures;
}

/// Deterministic Controls walk (issue #21). Kept in its own helper function so
/// debug builds do not allocate another large stack frame in `self_test`.
fn self_test_controls(failures: &mut i32) {
    println!("------------------------------------------------------------");
    println!("[self-test] Controls: defaults -> hotkeys -> conflicts -> media keys -> DDC/CI -> Clean RAM -> stats");

    // 01 exact defaults, including the honest unsupported brightness state.
    let s = controls_self_test_state("{}", &[]);
    let snap = s.snapshot();
    check_controls_step("01-default", &snap, failures);
    let c = &snap.controls;
    if c.tab_label != "Controls" || c.brightness_value != "50" || c.volume_value != "50"
        || c.cpu_text != "-" || c.ram_text != "-" || c.clean_ram_label != "Clear RAM"
        || !c.brightness_disabled
    {
        eprintln!("[controls] FAIL exact default panel strings / unsupported brightness");
        *failures += 1;
    }
    if c.tiles != vec![
        ("Wi-Fi".to_string(), "ms-settings:network-wifi".to_string()),
        ("Bluetooth".to_string(), "ms-settings:bluetooth".to_string()),
        ("Night light".to_string(), "ms-settings:nightlight".to_string()),
        ("Focus".to_string(), "ms-settings:quiethours".to_string()),
        ("Mute".to_string(), String::new()),
    ] {
        eprintln!("[controls] FAIL tile labels or ms-settings targets");
        *failures += 1;
    }
    if c.hotkey_open != "Ctrl+Alt+N" || c.hotkey_play != "Ctrl+Alt+P"
        || c.hotkey_capture != "Ctrl+Shift+S"
    {
        eprintln!("[controls] FAIL default global accelerator strings");
        *failures += 1;
    }

    // 02 all three registered accelerators fire.
    let s = controls_self_test_state("{}", &[
        "HotkeyFire(open)", "HotkeyFire(play_pause)", "HotkeyFire(capture)",
    ]);
    let snap = s.snapshot();
    check_controls_step("02-hotkeys-fired", &snap, failures);
    for key in ["open", "play_pause", "capture"] {
        if snap.controls.hotkey_results.get(key).map(String::as_str) != Some("fired") {
            eprintln!("[controls] FAIL {key} did not fire through the registered adapter");
            *failures += 1;
        }
    }

    // 03 a conflict is honest: no accelerator fires.
    let s = controls_self_test_state(r#"{"open_binding":{"registration":"conflict"}}"#, &[
        "HotkeyFire(open)",
    ]);
    let snap = s.snapshot();
    check_controls_step("03-hotkey-conflict", &snap, failures);
    if !snap.controls.hotkey_results["open"].contains("unregistered") {
        eprintln!("[controls] FAIL conflicting hotkey must stay honestly unregistered");
        *failures += 1;
    }

    // 04 media keys are relative and never synthesize a real keystroke.
    let s = controls_self_test_state("{}", &["VolumeUp(2)", "VolumeDown(4)", "Mute"]);
    let snap = s.snapshot();
    check_controls_step("04-media-keys", &snap, failures);
    if snap.controls.volume_value != "46" {
        eprintln!("[controls] FAIL relative media-key volume arithmetic");
        *failures += 1;
    }
    for vk in ["0xaf", "0xae", "0xad"] {
        if !snap.controls.lines.iter().any(|l| l.contains(vk)) {
            eprintln!("[controls] FAIL missing media virtual key {vk}");
            *failures += 1;
        }
    }
    if snap.controls.lines.iter().any(|l| l.contains("real_keystroke=true")) {
        eprintln!("[controls] FAIL self-test must never claim a real keystroke");
        *failures += 1;
    }

    // 05 a DDC/CI-capable fixture reports and writes a real-looking percent.
    let s = controls_self_test_state(
        r#"{"brightness":{"supported":true,"current":60,"min":0,"max":100}}"#,
        &["BrightnessRead", "BrightnessSet(80)"],
    );
    let snap = s.snapshot();
    check_controls_step("05-brightness-supported", &snap, failures);
    if snap.controls.brightness_value != "80" || snap.controls.brightness_disabled {
        eprintln!("[controls] FAIL supported DDC/CI brightness outcome");
        *failures += 1;
    }

    // 06 unsupported monitor: no fake brightness support or value.
    let s = controls_self_test_state("{}", &["BrightnessSet(80)"]);
    let snap = s.snapshot();
    check_controls_step("06-brightness-unsupported", &snap, failures);
    if snap.controls.brightness_value != "50" || !snap.controls.brightness_disabled
        || !snap.controls.lines.iter().any(|l| l.contains("unsupported: monitor has no DDC/CI"))
    {
        eprintln!("[controls] FAIL unsupported brightness must stay honest");
        *failures += 1;
    }

    // 07 Clean RAM success reports the actual bytes from the fixture adapter.
    let s = controls_self_test_state(
        r#"{"clean_ram":{"ok":true,"freed_mb":42,"trimmed":5,"denied":2}}"#,
        &["CleanRam"],
    );
    let snap = s.snapshot();
    check_controls_step("07-clean-ram-success", &snap, failures);
    if snap.controls.clean_ram_label != "42 MB freed"
        || !snap.controls.clean_last.contains("freed_mb=42")
    {
        eprintln!("[controls] FAIL Clean RAM success must report actual freed bytes");
        *failures += 1;
    }

    // 08 adapter failure reverts to the default label with no byte claim.
    let s = controls_self_test_state("{}", &["CleanRam"]);
    let snap = s.snapshot();
    check_controls_step("08-clean-ram-failed", &snap, failures);
    if snap.controls.clean_ram_label != "Clear RAM"
        || !snap.controls.clean_last.contains("outcome=failed|freed_mb=0")
    {
        eprintln!("[controls] FAIL Clean RAM failure must not fabricate freed bytes");
        *failures += 1;
    }

    // 09 CPU/RAM strip came from the fixture adapter, and ms-settings tiles
    // record intent only.
    let s = controls_self_test_state(
        r#"{"cpu_percent":42,"ram_used_mb":8397,"ram_total_mb":16384}"#,
        &["StatsRefresh", "SettingsTile(ms-settings:bluetooth)"],
    );
    let snap = s.snapshot();
    check_controls_step("09-stats-and-tiles", &snap, failures);
    if snap.controls.cpu_text != "42%" || snap.controls.ram_text != "8.2/16 GB" {
        eprintln!("[controls] FAIL CPU/RAM strip formatting");
        *failures += 1;
    }
    if !snap.controls.open_external_intents.iter().any(|l| l.contains("shell_execute=false")) {
        eprintln!("[controls] FAIL ms-settings tile must be intent-only");
        *failures += 1;
    }

    println!("[controls] walk complete: 9 deterministic steps.");
}

fn extras_fixture(json: &str) -> crate::extras::ExtrasFixture {
    serde_json::from_str(json).expect("inline extras fixture must parse")
}

/// Fresh canonical state with an injected external-extras adapter fixture and
/// deterministic intents. No HTTP request, Downloads watch, OS notice or
/// device lock event is performed: adapters only report recorded results.
fn extras_self_test_state(fixture_json: &str, intents: &[&str]) -> AppState {
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    for token in intents {
        let intent = Intent::parse(token).expect("hard-coded self-test extras intent must parse");
        state.apply(intent);
    }
    state.load_extras_fixture(&extras_fixture(fixture_json));
    state
}

fn expect_extras(ok: bool, message: &str, failures: &mut i32) {
    if ok {
        println!("[extras check] {message}");
    } else {
        eprintln!("[FAIL] {message}");
        *failures += 1;
    }
}

/// Print the full immutable extras state for one deterministic step.
fn check_extras_step(label: &str, snapshot: &app_state::FrameSnapshot, failures: &mut i32) {
    let e = &snapshot.extras;
    println!(
        "[extras {}] weather='{}' calendar='{}' download='{}' resume={} notices={}",
        label, e.weather_text, e.next_event_text, e.last_download,
        if e.resume_offer { "offered" } else { "none" }, e.notice_lines.len()
    );
    println!(
        "[extras {}] weather_status='{}' calendar_status='{}' service='{}'",
        label, e.weather_status, e.calendar_status, e.service_text
    );
    for line in &e.lines {
        println!("[extras {}] {}", label, line);
    }
    let _ = failures;
}

/// Deterministic external-extras walk (issue #22). Kept in its own helper so
/// debug builds do not allocate another large stack frame in `self_test`.
fn self_test_extras(failures: &mut i32) {
    println!("------------------------------------------------------------");
    println!("[self-test] Extras: weather success/empty/malformed/offline -> iCal success/empty/failure -> downloads -> resume -> dismiss");

    // 01 Open-Meteo success: exact 29°C · Cerah, request URL recorded.
    {
        let s = extras_self_test_state(
            r#"{"weather":{"attempted":true,"http_status":200,"body":"{\"current\":{\"temperature_2m\":28.6,\"weather_code\":0}}"}}"#,
            &["SetBool(weatherEnabled,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("01-weather-clear", &snap, failures);
        expect_extras(snap.extras.weather_text == "29°C · Cerah", "weather success renders '29°C · Cerah'", failures);
        expect_extras(
            snap.extras.request_lines[0].contains("latitude=-6.2088&longitude=106.8456")
                && snap.extras.request_lines[0].contains("forecast_days=1&timezone=auto"),
            "weather request URL follows the Open-Meteo contract",
            failures,
        );
    }

    // 02 Rain alert: exact Hujan description and recorded (not delivered) notice.
    {
        let s = extras_self_test_state(
            r#"{"weather":{"attempted":true,"http_status":200,"body":"{\"current\":{\"temperature_2m\":24.4,\"weather_code\":61}}"}}"#,
            &["SetBool(weatherEnabled,true)", "SetBool(weatherRainAlert,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("02-weather-rain", &snap, failures);
        expect_extras(snap.extras.weather_text == "24°C · Hujan", "rain code 61 renders '24°C · Hujan'", failures);
        expect_extras(
            snap.extras.notice_lines.iter().any(|l| l == "Cuaca|Hujan diperkirakan|Jakarta: 24°C. Bawa payung."),
            "rain notice is recorded with the exact working-tree body",
            failures,
        );
    }

    // 03 Disabled + 04 not-yet-fetched are honest, distinct empty states.
    {
        let s = extras_self_test_state("{}", &[]);
        let snap = s.snapshot();
        check_extras_step("03-weather-disabled", &snap, failures);
        expect_extras(snap.extras.weather_text.is_empty(), "weather disabled stays empty", failures);
    }
    {
        let s = extras_self_test_state("{}", &["SetBool(weatherEnabled,true)"]);
        let snap = s.snapshot();
        check_extras_step("04-weather-loading", &snap, failures);
        expect_extras(snap.extras.weather_text == "Memuat cuaca…", "weather loading uses the exact ellipsis string", failures);
    }

    // 05 Malformed response + 06 offline are honest failures, never a temp.
    {
        let s = extras_self_test_state(
            r#"{"weather":{"attempted":true,"body":"not json"}}"#,
            &["SetBool(weatherEnabled,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("05-weather-malformed", &snap, failures);
        expect_extras(snap.extras.weather_text == "Cuaca tidak tersedia", "malformed weather shows the exact unavailable string", failures);
        expect_extras(snap.extras.weather_status == "Cuaca: invalid JSON response", "malformed weather keeps an honest error", failures);
    }
    {
        let s = extras_self_test_state(
            r#"{"weather":{"attempted":true,"error":"offline"}}"#,
            &["SetBool(weatherEnabled,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("06-weather-offline", &snap, failures);
        expect_extras(snap.extras.weather_text == "Cuaca tidak tersedia", "offline weather shows the exact unavailable string", failures);
        expect_extras(snap.extras.weather_status == "Cuaca: offline", "offline weather keeps the recorded error", failures);
    }

    // 07 iCal success: two VEVENTs sorted; next one uses exact countdown text.
    {
        let body = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261122T010000Z\nSUMMARY:Rapat pagi\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20261121T230000Z\nSUMMARY:Malam\nEND:VEVENT\nEND:VCALENDAR\n";
        let fixture = format!(r#"{{"calendar":{{"attempted":true,"http_status":200,"body":"{}"}}}}"#, body.replace('\n', "\\n"));
        let s = extras_self_test_state(
            &fixture,
            &["SetText(calendarIcalUrl,https://example.test/basic.ics)"],
        );
        let snap = s.snapshot();
        check_extras_step("07-ical-success", &snap, failures);
        expect_extras(snap.extras.next_event_text == "13j19m lagi · Malam · 23.00", "next iCal event renders the exact agenda string", failures);
        expect_extras(snap.extras.calendar_status == "Agenda berikutnya: Malam.", "calendar status names the next event", failures);
    }

    // 08 Empty feed URL + 09 failed feed are honest.
    {
        let s = extras_self_test_state("{}", &[]);
        let snap = s.snapshot();
        check_extras_step("08-ical-empty", &snap, failures);
        expect_extras(snap.extras.next_event_text.is_empty(), "no iCal URL leaves the agenda empty", failures);
        expect_extras(snap.extras.calendar_status == "Tidak ada agenda mendatang.", "no iCal URL uses the exact empty status", failures);
    }
    {
        let s = extras_self_test_state(
            r#"{"calendar":{"attempted":true,"error":"offline"}}"#,
            &["SetText(calendarIcalUrl,https://example.test/basic.ics)"],
        );
        let snap = s.snapshot();
        check_extras_step("09-ical-failure", &snap, failures);
        expect_extras(snap.extras.next_event_text == "Agenda gagal dimuat: offline", "failed iCal feed shows the exact prefix", failures);
        expect_extras(snap.extras.calendar_status == "Tidak ada agenda mendatang. Agenda: offline", "failed feed keeps an honest status", failures);
    }

    // 10 Downloads success: .crdownload/.tmp ignored, exact notice recorded.
    {
        let s = extras_self_test_state(
            r#"{"download":{"observed":["partial.crdownload","draft.tmp","note.txt"]}}"#,
            &["SetBool(notifyDownloads,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("10-download-success", &snap, failures);
        expect_extras(snap.extras.last_download == "note.txt", "only a completed file becomes lastDownload", failures);
        expect_extras(
            snap.extras.notice_lines.iter().any(|l| l == "Unduhan|Berkas selesai|note.txt"),
            "download notice uses the exact working-tree strings",
            failures,
        );
    }

    // 11 Downloads disabled: no file state claimed.
    {
        let s = extras_self_test_state(
            r#"{"download":{"observed":["note.txt"]}}"#,
            &[],
        );
        let snap = s.snapshot();
        check_extras_step("11-download-disabled", &snap, failures);
        expect_extras(snap.extras.last_download.is_empty(), "disabled downloads claim no file", failures);
    }

    // 12 Resume success: exact prompt/body. 13 short absence: no offer.
    {
        let s = extras_self_test_state(
            r#"{"resume":{"observed":true,"away_minutes":12}}"#,
            &["SetBool(notifyResumeMusic,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("12-resume-success", &snap, failures);
        expect_extras(snap.extras.resume_offer, "a 12-minute absence offers resume", failures);
        expect_extras(snap.extras.service_text == "Kembali online. Lanjutkan musik?", "resume uses the exact service-bar text", failures);
        expect_extras(
            snap.extras.notice_lines.iter().any(|l| l == "Musik|Lanjutkan musik?|Anda pergi 12 menit. Putar ulang dari panel Music."),
            "resume notice uses the exact working-tree body",
            failures,
        );
        expect_extras(snap.extras.service_action == "Lanjutkan musik" && snap.extras.service_dismiss == "Abaikan", "resume actions use exact labels", failures);
    }
    {
        let s = extras_self_test_state(
            r#"{"resume":{"observed":true,"away_minutes":4.5}}"#,
            &["SetBool(notifyResumeMusic,true)"],
        );
        let snap = s.snapshot();
        check_extras_step("13-resume-short", &snap, failures);
        expect_extras(!snap.extras.resume_offer, "a sub-5-minute absence stays honest", failures);
    }

    // 14 Dismiss/accept intents clear the offer without touching media state.
    {
        let mut s = extras_self_test_state(
            r#"{"resume":{"observed":true,"away_minutes":12}}"#,
            &["SetBool(notifyResumeMusic,true)"],
        );
        s.apply(Intent::parse("ResumeDismiss").expect("dismiss must parse"));
        let snap = s.snapshot();
        check_extras_step("14-resume-dismissed", &snap, failures);
        expect_extras(!snap.extras.resume_offer, "ResumeDismiss clears the offer", failures);
    }

    println!("[extras] walk complete: 14 deterministic steps; no live request, file, notice or device event.");
}

fn expect_stub(ok: bool, message: &str, failures: &mut i32) {
    if !ok {
        eprintln!("[stub] FAIL {message}");
        *failures += 1;
    }
}

/// Issue #23: walk both honest stubs deterministically. Kept in its own
/// function so debug builds do not add large AppState/FrameSnapshot locals to
/// `self_test`'s stack frame (the render host / D3D11 device needs headroom).
fn self_test_stubs(failures: &mut i32) {
    println!("------------------------------------------------------------");
    println!("[self-test] Honest stubs: Deck and Calls (no phone bridge, device list, calls or speaker test)");

    let grid = panels::grid_labels();
    expect_stub(
        grid.get(12) == Some(&"Deck") && grid.get(13) == Some(&"Calls"),
        "Deck/Calls must stay in the exact working-tree grid order",
        failures,
    );
    expect_stub(
        panels::TABS.iter().any(|id| *id == PanelId::Deck)
            && panels::TABS.iter().any(|id| *id == PanelId::Calls),
        "Deck/Calls must stay in the tab registry",
        failures,
    );

    for (index, id) in stubs::STUBS.iter().copied().enumerate() {
        let mut state = AppState::with_fixture(
            GeometrySettings::default(),
            DETERMINISTIC_MONITOR,
            1.0,
            vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
        );
        state.apply(Intent::Open(OpenSource::Click));
        state.apply(Intent::SelectTab(PanelId::Panels));
        state.apply(Intent::SelectTab(id));
        let snapshot = state.snapshot();

        let label = format!("{:02} {}", index + 1, id.token());
        println!("[stub {}] {}", label, snapshot.state_line());
        println!("[stub {}] {}", label, snapshot.geometry_line());
        let s = stubs::strings_for(id);
        println!(
            "[stub {}] token={} tab={} grid={} status={} active={} actions={} copy='{}' working_tree='{}' source={}",
            label, s.token, s.tab_label, s.grid_label, s.native_status, s.active,
            s.action_count, s.native_copy, s.working_tree_copy, s.source_pointer
        );

        let expanded = snapshot.expanded.as_ref().expect("stub walked in Expanded Mode");
        expect_stub(expanded.active_tab == id, "active tab must be the requested stub", failures);
        expect_stub(
            expanded.persisted_last_tab == id,
            "stub persists as lastTab like any other real tab",
            failures,
        );
        expect_stub(
            expanded.active_status == "STUB",
            "stub must report STUB, never active",
            failures,
        );
        expect_stub(
            expanded.active_stub == s.native_copy,
            "rendered stub copy must be exact",
            failures,
        );
        expect_stub(
            expanded.visible_tabs.iter().all(|t| !stubs::is_stub(*t)),
            "Deck/Calls stay grid-only, not pinned to the default tab strip",
            failures,
        );
        expect_stub(
            s.native_status == "STUB" && !s.active && s.action_count == 0,
            "stub view must be inactive with no actions",
            failures,
        );
        expect_stub(
            !s.working_tree_copy.is_empty() && !s.source_pointer.is_empty(),
            "exact working-tree copy and source pointer must be recorded",
            failures,
        );

        // Drawing the stub emits no intents: no fake contact, call, deck,
        // notification or speaker-test result can reach canonical state.
        let ctx = egui::Context::default();
        let result = expanded_ui::draw(&ctx, &snapshot, &[]);
        expect_stub(
            result.intents.is_empty(),
            "stub surface must not fabricate an action or success result",
            failures,
        );
        let unknown = format!("StubAction({})", id.token());
        expect_stub(
            Intent::parse(&unknown).is_none(),
            "unknown stub actions must be rejected, not silently accepted",
            failures,
        );
    }
    expect_stub(
        Intent::parse("SpeakerTest").is_none(),
        "no speaker-test intent may fabricate a test result",
        failures,
    );

    let fp = stubs::fingerprint();
    for line in &fp {
        println!("[stub fingerprint] {line}");
    }
    expect_stub(
        fp.len() == 3
            && fp[2].contains("fabricated_success=0")
            && fp[2].contains("contacts=0")
            && fp[2].contains("calls=0")
            && fp[2].contains("speaker_test_results=0"),
        "stub fingerprint must prove no fabricated success",
        failures,
    );
    println!("[stub] walk complete: 2 deterministic stubs; no fabricated contacts, calls, decks, notices or speaker tests.");
}

/// Issue #27: deterministic DPI/rotation geometry proofs. Calls only the
/// pure `geometry` module. No Win32 DPI or display-rotation query is made and
/// no live OS state is claimed. Kept in a helper so `self_test` stays shallow.
fn self_test_dpi_rotation(failures: &mut i32) {
    use geometry::{logical_to_physical, rotated_physical_rect, LogicalRect, PhysicalRect};

    println!("------------------------------------------------------------");
    println!("[self-test] DPI/rotation: deterministic geometry proofs, NOT live Windows verification");
    let monitor = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };
    let rect = LogicalRect { x: 885, y: 4, width: 150, height: 36 };

    let dpi_cases: [(f64, PhysicalRect); 2] = [
        (1.25, PhysicalRect { x: 1106, y: 5, width: 188, height: 45 }),
        (1.5, PhysicalRect { x: 1328, y: 6, width: 225, height: 54 }),
    ];
    for (dpi, expected) in dpi_cases {
        let got = logical_to_physical(rect, dpi);
        if got != expected {
            eprintln!("[geometry] dpi={dpi}: expected {expected:?}, got {got:?}");
            *failures += 1;
        } else {
            println!("[geometry] dpi={dpi}: exact logical->physical {got:?}");
        }
    }

    let rotation_cases: [(i32, PhysicalRect); 3] = [
        (0, PhysicalRect { x: 885, y: 4, width: 150, height: 36 }),
        (90, PhysicalRect { x: 885, y: 4, width: 36, height: 150 }),
        (270, PhysicalRect { x: 885, y: 4, width: 36, height: 150 }),
    ];
    for (degrees, expected) in rotation_cases {
        let got = rotated_physical_rect(rect, monitor, 1.0, degrees);
        if got != expected {
            eprintln!("[geometry] rotation={degrees}: expected {expected:?}, got {got:?}");
            *failures += 1;
        } else {
            println!("[geometry] rotation={degrees}: exact physical rect {got:?}");
        }
    }

    // Secondary monitor with a negative origin and an off-screen drag offset:
    // prove the rotated physical clamp uses the swapped monitor extent.
    let secondary = MonitorRect { x: -1920, y: 0, width: 1920, height: 1080 };
    let clamped_logical = geometry::pill_bounds(
        &GeometrySettings { offset_x: 10_000, offset_y: -10_000, ..GeometrySettings::default() },
        secondary,
    );
    let clamped = rotated_physical_rect(clamped_logical, secondary, 1.25, 90);
    let expected = PhysicalRect { x: -1095, y: 0, width: 45, height: 188 };
    if clamped != expected {
        eprintln!("[geometry] rotated clamp: expected {expected:?}, got {clamped:?}");
        *failures += 1;
    } else {
        println!("[geometry] rotated monitor clamp: exact {clamped:?} (logical {clamped_logical:?})");
    }
}

fn self_test(frames: u32) -> i32 {
    print_shader_hashes();
    if env!("AEOLIA_SHADER_STATUS") != "COMPILED" {
        eprintln!("[FAIL] glass shader is not COMPILED DXBC");
        return 1;
    }

    shell::set_dpi_awareness();

    // Deterministic initial window geometry: default settings on a 1920x1080
    // monitor at 100% DPI -> logical/physical Pill 150x36 at (885, 4).
    let initial_logical = geometry::pill_bounds(&GeometrySettings::default(), DETERMINISTIC_MONITOR);
    let initial_physical = geometry::logical_to_physical(initial_logical, 1.0);
    println!("[geometry] initial logical  {:?}", initial_logical);
    println!("[geometry] initial physical {:?}", initial_physical);

    let hwnd = match shell::create_window(initial_physical.width, initial_physical.height, false) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[FAIL] HWND creation failed: {e}");
            return 2;
        }
    };
    if let Err(e) = shell::apply_mode_style(hwnd, IslandMode::Pill)
        .and_then(|_| shell::apply_physical_bounds(hwnd, initial_physical))
    {
        eprintln!("[FAIL] applying Pill window style/bounds failed: {e}");
        return 2;
    }
    let window = match shell::inspect(hwnd) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("[FAIL] window inspection failed: {e}");
            return 2;
        }
    };
    println!(
        "[window] HWND=0x{:x} client={}x{} ex_style=0x{:08x} style=0x{:08x}",
        window.hwnd, window.client_width, window.client_height, window.ex_style, window.style
    );
    println!(
        "[window] topmost={} layered={} click_through={} no_activate={} tool_window={} thick_frame={}",
        window.topmost, window.layered, window.transparent, window.no_activate,
        window.tool_window, window.thick_frame
    );

    // Hard gates. Pill keeps mouse events: layered but NOT transparent.
    // WS_THICKFRAME is absent, so Windows' 39 px SM_CYMINTRACK clamp does not
    // apply; the requested 36 px client height is the real proof.
    if !(window.topmost && window.layered && !window.transparent) {
        eprintln!("[FAIL] Pill HWND must be topmost + layered but NOT click-through");
        return 2;
    }
    if window.thick_frame || window.client_height != initial_physical.height as i32 {
        eprintln!(
            "[FAIL] 36 px Pill unproven: thick_frame={} client_height={} (expected {})",
            window.thick_frame, window.client_height, initial_physical.height
        );
        return 2;
    }

    let egui_ctx = egui::Context::default();
    let (mut render_host, report) = match RenderHost::new(hwnd, initial_physical, egui_ctx, false) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[FAIL] render host creation failed: {e}");
            return 3;
        }
    };
    println!("[device] driver={} feature_level={:#x}", report.driver, report.feature_level);
    println!("[glass] live={} note={}", report.glass_live, report.glass_note);
    println!("[device] D3D11 device={:#x} context={:#x} swapchain={:#x}", report.device, report.context, report.swapchain);
    println!("[device] D2D device={:#x} context={:#x} DWrite factory={:#x}", report.d2d_device, report.d2d_context, report.dwrite_factory);
    println!("[device] egui renderer initialized={} (input/draw only in Expanded Mode)", report.egui_renderer);
    println!("[device] glass shader={} | {}", report.glass_shader, render_host.summary());

    let mut failures = 0;

    // Golden Matrix probe: exact strings + geometry + state outcomes, including
    // all four original PILL-CLOCK rows and the eight Expanded rows.
    let matrix = golden::load();
    let results = golden::evaluate_all(&matrix);
    println!("------------------------------------------------------------");
    println!("[golden] Golden Matrix rows (machine-readable fixture):");
    for (row, result) in matrix.rows.iter().zip(results.iter()) {
        if result.passed() {
            println!("[golden] PASS {} | clock={} date={} | expected geometry OK", result.id, row.expected.clock_text, row.expected.date_text);
        } else {
            eprintln!("[golden] FAIL {} | {:?}", result.id, result.failures);
            failures += 1;
        }
    }

    // Deterministic Pill frames, one per requested row fixture. The original
    // self-test rendered the four PILL-CLOCK rows here; that behavior is kept.
    let frame_rows: Vec<&golden::GoldenRow> = matrix.rows.iter().take(frames as usize).collect();
    println!("------------------------------------------------------------");
    println!("[self-test] {} deterministic Pill frame(s) from fixture rows", frame_rows.len());
    for (index, row) in frame_rows.iter().enumerate() {
        let clock: ClockSnapshot = row.fixture.clock.into();
        let monitor: MonitorRect = row.fixture.monitor.into();
        let mut state = AppState::with_fixture(
            fixture_settings(row),
            monitor,
            row.fixture.dpi_scale,
            vec![clock],
        );
        state.frame = index as u32;
        state.advance();
        match render_and_apply(hwnd, &mut render_host, &mut state) {
            Ok(frame) => {
                if frame.egui_draw != "SKIPPED (egui only in Expanded Mode)" {
                    eprintln!("[frame {}] egui must be skipped outside Expanded Mode", index + 1);
                    failures += 1;
                }
                if frame.present_hr < 0 {
                    eprintln!("[frame {}] Present failed", index + 1);
                    failures += 1;
                }
            }
            Err(e) => {
                eprintln!("[frame {}] render failed: {e}", index + 1);
                failures += 1;
            }
        }
    }

    // ---- Issue #16: deterministic Pill content fidelity -----------------
    // Every step prints the full immutable Pill view (content_line + marks +
    // state_line) and asserts exact facts. No OS, wall-clock or network state.
    println!("------------------------------------------------------------");
    println!("[self-test] Pill content: 22 deterministic battery/mode/greeting/media/mic/cam/meeting steps");
    const LONG_TITLE: &str = "Lagu Panjang - Artis";
    const LONG_TRACK: &str = "Lagu Panjang - Artis   ·   Lagu Panjang - Artis   ·   ";
    const DEFAULT_LINE: &str = "content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat] battery=AC/ok greeting=true cat=center/right mic=off/false cam=unverified media=short/plain meeting=-";
    const DEFAULT_MARKS: &str = "cat=center|mic=off|meeting=|battery=AC|tokens=clock,cat";
    const ZOOM_TITLES: &str = r#"{"meeting":{"titles":[{"process":"zoom","title":"Zoom Meeting"}]}}"#;
    use golden::PillExpected as PE;

    // 1-3: greeting armed on launch, ended, re-armed (greetingSeen ignored).
    let s = pill_self_test_state("{}", &[]);
    check_pill_step("01 launch", &s.snapshot(), &PE {
        greeting: Some(true), cat_pos: Some("center".into()),
        tokens: Some(vec!["clock".into(), "cat".into()]),
        battery_text: Some("AC".into()), battery_expression: Some("ok".into()),
        content_line: Some(DEFAULT_LINE.into()), marks: Some(DEFAULT_MARKS.into()),
        ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state("{}", &["GreetingEnd"]);
    check_pill_step("02 greeting-end", &s.snapshot(), &PE {
        greeting: Some(false), cat_pos: Some("right".into()), ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state("{}", &["Launch", "GreetingEnd", "Launch"]);
    check_pill_step("03 relaunch", &s.snapshot(), &PE {
        greeting: Some(true), cat_pos: Some("center".into()), ..PE::default()
    }, &mut failures);

    // 4-6: battery text + expression from the same branch as root.dataset.battery.
    let s = pill_self_test_state(r#"{"battery":{"percent":8,"charging":false}}"#, &[]);
    check_pill_step("04 battery low", &s.snapshot(), &PE {
        battery_text: Some("8%".into()), battery_expression: Some("low".into()),
        marks: Some("cat=center|mic=off|meeting=|battery=8%|tokens=clock,cat".into()),
        ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state(r#"{"battery":{"percent":8,"charging":true}}"#, &[]);
    check_pill_step("05 battery low charging", &s.snapshot(), &PE {
        battery_text: Some("8%".into()), battery_expression: Some("ok".into()), ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state(r#"{"battery":{"percent":96,"charging":false}}"#, &[]);
    check_pill_step("06 battery full", &s.snapshot(), &PE {
        battery_text: Some("96%".into()), battery_expression: Some("full".into()), ..PE::default()
    }, &mut failures);

    // 7-10: islandContent modes + saved bar order (hidden tokens keep rank).
    let s = pill_self_test_state("{}", &["SetText(islandContent,clock-battery)"]);
    check_pill_step("07 mode clock-battery", &s.snapshot(), &PE {
        island_content: Some("clock-battery".into()),
        tokens: Some(vec!["clock".into(), "battery".into()]),
        cat_rail: Some("none".into()),
        content_line: Some("content=clock-battery bar=[clock>cat>battery>media>mic] tokens=[clock>battery] battery=AC/ok greeting=true cat=center/none mic=off/false cam=unverified media=short/plain meeting=-".into()),
        ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state("{}", &["SetText(islandContent,robot-only)"]);
    check_pill_step("08 mode robot-only", &s.snapshot(), &PE {
        island_content: Some("robot-only".into()),
        tokens: Some(vec!["cat".into()]), cat_rail: Some("left".into()),
        ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state("{}", &["SetText(islandContent,robot-only)", "SetText(islandContent,clock-robot)"]);
    check_pill_step("09 mode restored", &s.snapshot(), &PE {
        island_content: Some("clock-robot".into()),
        tokens: Some(vec!["clock".into(), "cat".into()]),
        cat_rail: Some("right".into()), ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state("{}", &["SetList(barOrder,cat,clock,battery,media,mic)"]);
    check_pill_step("10 bar cat-first", &s.snapshot(), &PE {
        bar_order: Some(vec!["cat".into(), "clock".into(), "battery".into(), "media".into(), "mic".into()]),
        tokens: Some(vec!["cat".into(), "clock".into()]), cat_rail: Some("left".into()),
        ..PE::default()
    }, &mut failures);

    // 11-13: media marquee duplicates only on real overflow; no SMTC claim.
    let over = format!(
        r#"{{"media":{{"title":"{LONG_TITLE}","playing":true,"track_width":500,"viewport_width":120,"duplicated_width":1000}}}}"#
    );
    let s = pill_self_test_state(&over, &[]);
    check_pill_step("11 media long", &s.snapshot(), &PE {
        media_track_text: Some(LONG_TRACK.into()), media_duplicated: Some(true),
        media_speed: Some("long".into()),
        tokens: Some(vec!["clock".into(), "cat".into(), "media".into()]),
        cat_rail: Some("left".into()),
        content_line: Some("content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat>media] battery=AC/ok greeting=true cat=center/left mic=off/false cam=unverified media=long/dup meeting=-".into()),
        marks: Some("cat=center|mic=off|meeting=|battery=AC|tokens=clock,cat,media".into()),
        ..PE::default()
    }, &mut failures);

    let medium = format!(
        r#"{{"media":{{"title":"{LONG_TITLE}","playing":true,"track_width":500,"viewport_width":120,"duplicated_width":600}}}}"#
    );
    let s = pill_self_test_state(&medium, &[]);
    check_pill_step("12 media medium", &s.snapshot(), &PE {
        media_duplicated: Some(true), media_speed: Some("medium".into()), ..PE::default()
    }, &mut failures);

    let plain = r#"{"media":{"title":"Lagu Pendek","playing":true,"track_width":100,"viewport_width":120}}"#;
    let s = pill_self_test_state(plain, &[]);
    check_pill_step("13 media plain", &s.snapshot(), &PE {
        media_track_text: Some("Lagu Pendek".into()), media_duplicated: Some(false),
        media_speed: Some("short".into()), ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state(r#"{"media":{"title":"","playing":false}}"#, &[]);
    check_pill_step("14 media fallback", &s.snapshot(), &PE {
        media_track_text: Some(String::new()),
        media_fallback_title: Some("Tidak ada lagu".into()),
        media_duplicated: Some(false), ..PE::default()
    }, &mut failures);

    // 15-18: mic joining/on/unknown/toggle and the unverified camera capsule.
    let s = pill_self_test_state(ZOOM_TITLES, &[]);
    check_pill_step("15 mic joining", &s.snapshot(), &PE {
        meeting_app: Some("zoom".into()), meeting_active: Some(true),
        mic_phase: Some("joining".into()), mic_visible: Some(true),
        mic_title: Some("Bisukan mikrofon".into()),
        tokens: Some(vec!["clock".into(), "cat".into(), "mic".into()]),
        content_line: Some("content=clock-robot bar=[clock>cat>battery>media>mic] tokens=[clock>cat>mic] battery=AC/ok greeting=true cat=center/right mic=joining/false cam=unverified media=short/plain meeting=zoom".into()),
        marks: Some("cat=center|mic=joining|meeting=zoom|battery=AC|tokens=clock,cat,mic".into()),
        ..PE::default()
    }, &mut failures);

    let muted = r#"{"meeting":{"titles":[{"process":"zoom","title":"Zoom Meeting"}]},"mic":{"muted":true}}"#;
    let s = pill_self_test_state(muted, &["MicJoinEnd"]);
    check_pill_step("16 mic on muted", &s.snapshot(), &PE {
        mic_phase: Some("on".into()), mic_muted_dataset: Some("true".into()),
        mic_aria_pressed: Some("true".into()),
        mic_title: Some("Buka bisukan mikrofon".into()), ..PE::default()
    }, &mut failures);

    let unknown = r#"{"meeting":{"titles":[{"process":"zoom","title":"Zoom Meeting"}]},"mic":{"muted":null,"error_hint":"Core Audio menolak akses ke mikrofon (COM error)"}}"#;
    let s = pill_self_test_state(unknown, &[]);
    check_pill_step("17 mic unknown", &s.snapshot(), &PE {
        mic_muted_dataset: Some("unknown".into()), mic_aria_pressed: Some("mixed".into()),
        mic_title: Some("Mikrofon tidak bisa dikontrol · cek izin aplikasi".into()),
        ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state(ZOOM_TITLES, &["MicToggle"]);
    check_pill_step("18 mic toggle", &s.snapshot(), &PE {
        mic_muted_dataset: Some("true".into()),
        mic_title: Some("Buka bisukan mikrofon".into()), ..PE::default()
    }, &mut failures);

    let s = pill_self_test_state(r#"{"cam":{"app":"zoom","code":"unverified-shortcut","hint":""}}"#, &["CamToggle"]);
    check_pill_step("19 cam unverified", &s.snapshot(), &PE {
        cam_state: Some("unverified".into()), cam_verified: Some(false),
        cam_enabled_null: Some(true), ..PE::default()
    }, &mut failures);

    // 20-22: meeting detection, 15 s chat grace and no bare-word false positive.
    let grace = r#"{"meeting":{"captures":["discord"],"foreground_process":"discord","previous_app":"discord","grace_until_ms":25000,"now_ms":10000,"corroborated":true}}"#;
    let s = pill_self_test_state(grace, &[]);
    check_pill_step("20 meeting chat grace", &s.snapshot(), &PE {
        meeting_app: Some("discord".into()), meeting_active: Some(true),
        mic_phase: Some("joining".into()), mic_visible: Some(true),
        ..PE::default()
    }, &mut failures);

    let expired = r#"{"meeting":{"captures":["discord"],"previous_app":"discord","grace_until_ms":20000,"now_ms":25000,"corroborated":false}}"#;
    let s = pill_self_test_state(expired, &[]);
    check_pill_step("21 meeting expired", &s.snapshot(), &PE {
        meeting_app: Some(String::new()), meeting_active: Some(false),
        mic_phase: Some("off".into()), mic_visible: Some(false),
        content_line: Some(DEFAULT_LINE.into()), ..PE::default()
    }, &mut failures);

    let bare = r#"{"meeting":{"titles":[{"process":"chrome","title":"rapat mingguan"}]}}"#;
    let s = pill_self_test_state(bare, &[]);
    check_pill_step("22 meeting no false positive", &s.snapshot(), &PE {
        meeting_app: Some(String::new()), meeting_active: Some(false),
        mic_visible: Some(false), tokens: Some(vec!["clock".into(), "cat".into()]),
        ..PE::default()
    }, &mut failures);

    // ADR-0007 is unchanged: Pill stays 150x36, non-click-through, egui skipped.
    let pill_rect = geometry::pill_bounds(&s.geometry(), DETERMINISTIC_MONITOR);
    if (pill_rect.width, pill_rect.height) != (150, 36)
        || IslandMode::Pill.click_through()
        || s.snapshot().mode.egui_input()
    {
        eprintln!("[pill 23 geometry] ADR-0007 drift: rect={pill_rect:?}");
        failures += 1;
    } else {
        println!("[pill 23 geometry] 150x36, click_through=false, egui=SKIPPED (ADR-0007 intact)");
    }

    // End-to-end deterministic transition sequence: no human input, no
    // wall-clock, no live network. Every step prints full canonical state.
    println!("------------------------------------------------------------");
    println!("[self-test] Pill -> Expanded -> tab switch -> All-panels -> Pill -> reopen(hover)");
    let mut state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    shell::set_mode(state.mode);

    let steps: [(&str, Option<Intent>); 6] = [
        ("01 PILL (initial)", None),
        ("02 OPEN(click)", Some(Intent::Open(OpenSource::Click))),
        ("03 TAB(today)", Some(Intent::SelectTab(PanelId::Today))),
        ("04 ALL-PANELS", Some(Intent::SelectTab(PanelId::Panels))),
        ("05 CLOSE", Some(Intent::Close)),
        ("06 REOPEN(hover)", Some(Intent::Open(OpenSource::HoverTimer))),
    ];
    for (label, intent) in steps {
        if let Some(i) = intent {
            state.apply(i);
        }
        let snapshot = state.snapshot();
        println!("[step {}] {}", label, snapshot.state_line());
        println!("[step {}] {}", label, snapshot.geometry_line());
        // egui gating: input/draw only while Expanded.
        let expected_egui = if snapshot.mode.egui_input() {
            "MOUNTED"
        } else {
            "SKIPPED (egui only in Expanded Mode)"
        };
        match render_and_apply(hwnd, &mut render_host, &mut state) {
            Ok(frame) => {
                if frame.egui_draw != expected_egui {
                    eprintln!("[step {}] egui mismatch: expected '{expected_egui}', got '{}'", label, frame.egui_draw);
                    failures += 1;
                }
                if frame.present_hr < 0 {
                    eprintln!("[step {}] Present failed", label);
                    failures += 1;
                }
            }
            Err(e) => {
                eprintln!("[step {}] render failed: {e}", label);
                failures += 1;
                continue;
            }
        }
        if snapshot.expanded.is_none() && snapshot.mode == IslandMode::Expanded {
            eprintln!("[step {}] Expanded frame has no immutable expanded snapshot", label);
            failures += 1;
        }
        if snapshot.expanded.is_some() && snapshot.mode == IslandMode::Pill {
            eprintln!("[step {}] Pill frame must not expose egui state", label);
            failures += 1;
        }
        let (active_token, last_token) = snapshot
            .expanded
            .as_ref()
            .map_or(("-", "-"), |e| (e.active_tab.token(), e.persisted_last_tab.token()));
        println!("[step {}] egui_expected={} mode={} active_tab={} last_tab={}",
            label, expected_egui, snapshot.mode.label(), active_token, last_token);
    }

    // lastTab restore is the critical end-to-end assertion: Today was the last
    // real tab before Panels (pinned) and Close; reopening must restore it.
    if state.mode != IslandMode::Expanded {
        eprintln!("[FAIL] final state must be Expanded after reopen");
        failures += 1;
    }
    if state.active_tab != PanelId::Today || state.persisted_last_tab != PanelId::Today {
        eprintln!(
            "[FAIL] lastTab restore: active={} last={} (expected today/today)",
            state.active_tab.token(), state.persisted_last_tab.token()
        );
        failures += 1;
    }
    if state.last_open_source != OpenSource::HoverTimer {
        eprintln!("[FAIL] hover-timer open source was not recorded");
        failures += 1;
    }

    // ---- Settings foundation (issue #14), deterministic and HOME-free ----
    println!("------------------------------------------------------------");
    println!("[self-test] Settings: open -> read -> change -> reapply -> save -> load");
    let store = settings::MemorySettingsStore::default();
    let mut settings_state = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    settings_state.replace_core(store.load()); // empty store -> honest defaults
    println!("[settings] store={} defaults cardWidth={} position={}",
        store.describe(), settings_state.core.cardWidth, settings_state.core.islandPosition);

    // Route: Expanded Mode gear -> OpenSettings. Still one process, egui gated.
    settings_state.apply(Intent::Open(OpenSource::Click));
    settings_state.apply(Intent::Setting(settings::SettingIntent::OpenSettings));
    let snap = settings_state.snapshot();
    if !snap.settings.open || snap.settings.active_page != settings::SettingsPage::General {
        eprintln!("[settings] open route failed: open={} page={}",
            snap.settings.open, snap.settings.active_page.token());
        failures += 1;
    }
    if snap.mode != IslandMode::Expanded || snap.expanded.is_none() {
        eprintln!("[settings] Settings must stay inside Expanded Mode with egui mounted");
        failures += 1;
    }
    println!("[settings] {} | page={} | shell='{}' '{}' '{}'",
        snap.state_line().split(" clock=").next().unwrap_or(""),
        snap.settings.active_page.token(),
        snap.settings.header, snap.settings.search_placeholder, snap.settings.footer);

    // Read: exact General labels/descriptions/default control states.
    let general = snap.settings.general.fingerprint();
    for expected in [
        "page|General",
        "Startup|Run at startup|Daftarkan Aeolia ke login Windows.|toggle|off",
        "Startup|Poll interval|Seberapa sering jendela aktif diperiksa.|slider|500 ms",
        "Behaviour|When the island opens|Tab yang dibuka saat kartu muncul.|segment|Last tab",
    ] {
        if !general.iter().any(|line| line == expected) {
            eprintln!("[settings] missing General exact string: '{expected}'");
            failures += 1;
        }
    }
    // Read: exact Appearance labels/default control states after page switch.
    settings_state.apply(Intent::Setting(settings::SettingIntent::SelectPage(settings::SettingsPage::Appearance)));
    let appearance = settings_state.snapshot().settings.appearance.fingerprint();
    for expected in [
        "page|Appearance",
        "Island style|Dynamic|A floating pill with a shadow.|choice|on",
        "Theme|Black||swatch|on",
        "Size|Medium||segment|on",
        "Ukuran island|Otomatis|Ukuran island mengikuti lebar layar.|toggle|on",
    ] {
        if !appearance.iter().any(|line| line == expected) {
            eprintln!("[settings] missing Appearance exact string: '{expected}'");
            failures += 1;
        }
    }
    println!("[settings] read: {} General strings, {} Appearance strings verified",
        general.len(), appearance.len());

    // Change + immediate re-application: cardWidth re-anchors the Expanded
    // card on the very next frame; position changes the anchor too. Pill keeps
    // 150x36 and is never click-through (ADR-0007, no 39px floor).
    let before = settings_state.snapshot().logical_rect;
    settings_state.apply(Intent::Setting(settings::SettingIntent::SetCardWidth(520)));
    let after_width = settings_state.snapshot().logical_rect;
    if (before.width, after_width.width) != (360, 520) || after_width.x != 700 {
        eprintln!("[settings] cardWidth re-apply failed: before={before:?} after={after_width:?}");
        failures += 1;
    }
    match render_and_apply(hwnd, &mut render_host, &mut settings_state) {
        Ok(frame) if frame.egui_draw.starts_with("MOUNTED") && frame.present_hr >= 0 => {
            println!("[settings] cardWidth=520 re-applied: {}", settings_state.snapshot().geometry_line());
        }
        Ok(frame) => {
            eprintln!("[settings] Settings frame invalid: egui={} present={}", frame.egui_draw, frame.present_hr);
            failures += 1;
        }
        Err(e) => {
            eprintln!("[settings] Settings frame failed: {e}");
            failures += 1;
        }
    }
    settings_state.apply(Intent::Setting(settings::SettingIntent::SetPosition(IslandPosition::Left)));
    let after_position = settings_state.snapshot().logical_rect;
    if after_position.x != 4 || settings_state.core.islandPosition != "left" {
        eprintln!("[settings] position re-apply failed: rect={after_position:?}");
        failures += 1;
    }
    if IslandMode::Pill.click_through() {
        eprintln!("[settings] Pill must remain non-click-through (ADR-0007)");
        failures += 1;
    }
    let pill = geometry::pill_bounds(&settings_state.geometry(), DETERMINISTIC_MONITOR);
    if (pill.width, pill.height) != (150, 36) {
        eprintln!("[settings] Pill geometry drifted after Settings edits: {pill:?}");
        failures += 1;
    }

    // Save -> load through the in-memory adapter (no real HOME write).
    if let Err(e) = store.save(&settings_state.core) {
        eprintln!("[settings] save failed: {e}");
        failures += 1;
    }
    let mut reloaded = AppState::with_fixture(
        GeometrySettings::default(),
        DETERMINISTIC_MONITOR,
        1.0,
        vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
    );
    reloaded.replace_core(store.load());
    let restored = reloaded.geometry();
    if restored.card_width != 520 || restored.position != IslandPosition::Left {
        eprintln!("[settings] load round-trip failed: cardWidth={} position={:?}",
            restored.card_width, restored.position);
        failures += 1;
    }
    reloaded.apply(Intent::Setting(settings::SettingIntent::CloseSettings));
    if reloaded.settings_open {
        eprintln!("[settings] CloseSettings did not close the surface");
        failures += 1;
    }
    println!("[settings] save/load round-trip: cardWidth={} position={:?} ({} save(s))",
        restored.card_width, restored.position, store.save_count());

    // ---- Issue #15: walk all twelve pages deterministically ----
    // Each page is opened from a fresh canonical state, its exact default
    // strings are read, a representative real control is applied through the
    // SettingIntent -> AppState::apply seam, the changed value is persisted
    // and reloaded through the in-memory store, and the post-change page
    // fingerprint is compared to the committed Golden Matrix row.
    println!("------------------------------------------------------------");
    println!("[self-test] Settings: walk all 12 pages (read -> change -> persist -> reload)");
    let fixture_clock = ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 };
    let page_store = settings::MemorySettingsStore::default();
    let all_implemented = settings_state.snapshot().settings.pages.iter().all(|p| p.implemented);
    if SettingsPage::General.implemented() && all_implemented {
        println!("[settings] registry: 12/12 pages implemented");
    } else {
        eprintln!("[settings] registry still reports stub Settings pages");
        failures += 1;
    }
    for page in SETTINGS_PAGES {
        let mut page_state = AppState::with_fixture(
            GeometrySettings::default(),
            DETERMINISTIC_MONITOR,
            1.0,
            vec![fixture_clock],
        );
        page_state.apply(Intent::Open(OpenSource::Click));
        page_state.apply(Intent::Setting(SettingIntent::OpenSettings));
        page_state.apply(Intent::Setting(SettingIntent::SelectPage(page)));
        let view = page_state.snapshot().settings;
        if !view.open || view.active_page != page {
            eprintln!("[settings] page route failed for {}", page.token());
            failures += 1;
        }
        let default_lines = view.content(page).fingerprint();
        let title_line = format!("page|{}", page.token());
        if default_lines.first().map(String::as_str) != Some(title_line.as_str()) {
            eprintln!("[settings] missing page title for {}", page.token());
            failures += 1;
        }
        if !default_lines.iter().any(|line| line == default_page_string(page)) {
            eprintln!("[settings] missing default string for {}: '{}'", page.token(), default_page_string(page));
            failures += 1;
        }
        // General/Appearance still assert their #14 default fingerprints.
        let default_expected: Option<&Vec<String>> = match page {
            SettingsPage::General => matrix.rows.iter()
                .find(|r| r.id == "SETTINGS-GENERAL-002")
                .and_then(|r| r.expected.settings_general.as_ref()),
            SettingsPage::Appearance => matrix.rows.iter()
                .find(|r| r.id == "SETTINGS-APPEARANCE-003")
                .and_then(|r| r.expected.settings_appearance.as_ref()),
            _ => None,
        };
        if let Some(expected) = default_expected {
            if &default_lines != expected {
                eprintln!("[settings] default fingerprint drift on {}", page.token());
                failures += 1;
            }
        }

        if let Some((intent, key, expected_value)) = page_change(page) {
            page_state.apply(Intent::Setting(intent));
            let changed_value = core_json_value(&page_state.core, key);
            if changed_value != expected_value {
                eprintln!("[settings] {} change failed: {key} expected {expected_value}, got {changed_value}", page.token());
                failures += 1;
            }
            if let Err(e) = page_store.save(&page_state.core) {
                eprintln!("[settings] {} save failed: {e}", page.token());
                failures += 1;
            }
            let mut reloaded = AppState::with_fixture(
                GeometrySettings::default(),
                DETERMINISTIC_MONITOR,
                1.0,
                vec![fixture_clock],
            );
            reloaded.replace_core(page_store.load());
            let restored_value = core_json_value(&reloaded.core, key);
            if restored_value != expected_value {
                eprintln!("[settings] {} reload failed: {key} expected {expected_value}, got {restored_value}", page.token());
                failures += 1;
            }
            let changed_lines = reloaded.snapshot().settings.content(page).fingerprint();
            let matrix_expected: Option<&Vec<String>> = matrix.rows.iter()
                .find_map(|r| r.expected.settings_page_content.as_ref()
                    .filter(|p| p.page == page.token())
                    .map(|p| &p.lines));
            if let Some(expected_lines) = matrix_expected {
                if &changed_lines != expected_lines {
                    eprintln!("[settings] {} post-change fingerprint differs from Golden Matrix row", page.token());
                    failures += 1;
                }
            }
            println!("[settings] {:<11} default={} changed {}={} (persist+reload OK)",
                page.token(), default_lines.len(), key, changed_value);
        } else {
            // About is informational: navigating to it is the state change.
            println!("[settings] {:<11} default={} informational (no editable controls)",
                page.token(), default_lines.len());
        }
    }

    // Kept out of this function: a monolithic self_test held ~90 large
    // AppState/FrameSnapshot locals, giving debug builds a ~918 KB stack frame
    // that overflowed before RenderHost::new could create the D3D11 device.
    self_test_os_panels(&mut failures);
    self_test_controls(&mut failures);
    self_test_extras(&mut failures);
    self_test_stubs(&mut failures);
    self_test_dpi_rotation(&mut failures);
    println!("------------------------------------------------------------");
    if failures == 0 {
        println!("[PASS] self-test complete: {} Pill frames + 23 Pill content + 6 transitions + 12 Settings pages + 12 notifications + 14 media steps + 15 utility steps + 12 capture steps + 9 Controls steps + 14 Extras steps + 2 honest stubs + open/read/change/reapply/save/load.", frame_rows.len());
        println!("[PASS] Pill -> Expanded -> tab switch -> All-panels -> Pill -> hover reopen verified.");
        println!("[PASS] egui input/draw only in Expanded Mode; Pill remains non-click-through at 150x36 (ADR-0007).");
        println!("[PASS] Golden Matrix: exact strings, geometry and state outcomes ({} rows).", matrix.rows.len());
        println!("[PASS] DPI/rotation: exact 125%/150% and rotated-monitor geometry proofs (deterministic, not live OS verification).");
        println!("[PASS] Each Settings page: exact default strings, real intent change, persist/reload, post-change fingerprint.");
        println!("[PASS] Pill content: battery, modes, bar order, greeting, media marquee, mic/cam, meeting + chat grace.");
        println!("[PASS] Notifications: FIFO 4.2 s banner, BANNER_EXTRA widening, mini wake/return, service bar, toast parse, hint/dismissal, notice panel; notices never held in a meeting.");
        println!("[NOTE] Unsupported OS capabilities stay honest: no SMTC media source, no lrclib/iTunes live calls, no WebAudio/file adhan playback, camera state unverified, mic/cam/meeting are fixture adapters; hotkey conflicts, media keys, DDC/CI and Clean RAM are reported by adapters and stay fixture-backed in the gates.");
        println!("[NOTE] Notifications: no live wpndatabase.db, no OS notification permission, no verified foreground focus, no inline reply, no clipboard write and no protocol auto-paste in the native build.");
        println!("[PASS] Utility panels A: exact Web/Shelf/Clipboard/Timer/Reminders/Water strings, intent-only controls and fixture-day reset; no OS state fabricated.");
        println!("[NOTE] Utility: no embedded browser or network request, no real desktop file, no real clipboard write or Ctrl+V auto-paste, no OS notification and no WebAudio/740 Hz playback in the native build.");
        println!("[PASS] Capture: full/area/window wrote real, signature-checked PNGs; cancel/protected/denied/blank/no-window stay honest with no file; glass seam is raw RGBA with no base64; record is an honest NO-GO.");
        println!("[NOTE] Capture: matrix/self-test use deterministic fixture pixels, not live desktop pixels; live GDI capture and the D3D11 glass seam only run in the interactive Windows shell. No MP4/WebM encoder exists and no PNG sequence is ever renamed as a video.");
        println!("[PASS] Controls: exact panel/Keys strings, registered hotkeys and conflicts, relative media keys, DDC/CI success/unsupported, Clean RAM success/failure, CPU/RAM strip and intent-only tiles; no real OS capability is claimed in the gates.");
        println!("[NOTE] Controls: matrix/self-test use fixture adapters; no real RegisterHotKey, keybd_event, GetMonitorBrightness/SetMonitorBrightness or EmptyWorkingSet call is made in the gates. Unsupported monitors report unsupported and failed Clean RAM reports zero freed bytes.");
        println!("[PASS] External extras: exact weather/iCal/download/resume strings and recorded request/parse contracts; success, empty/loading and failure states are honest with no fabricated response, file, notice or device event.");
        println!("[NOTE] Extras: no live Open-Meteo or iCal request, no real Downloads watcher, no OS notification and no device lock event in the gates; notice lines are exact recorded strings, and nondeterministic V8 JSON syntax text becomes the honest native string 'invalid JSON response'.");
        println!("[PASS] Honest stubs: Deck and Calls stay reachable in the exact grid order with STUB status and exact native copy; both draw zero actions.");
        println!("[NOTE] Stubs: no phone bridge, deck store, COM audio device list, call state, notification or speaker test tone; no action fabricates success, and unknown stub actions are rejected.");
    } else {
        println!("[FAIL] self-test finished with {failures} failed check(s).");
    }
    println!("============================================================");
    if failures > 0 { 4 } else { 0 }
}

/// Grab one live desktop sample and feed it into the D3D11 glass texture.
/// Raw RGBA bytes stay inside the render host; AppState records only honest
/// provenance metadata so the snapshot can never claim more than happened.
fn refresh_live_glass(hwnd: HWND, host: &mut RenderHost, state: &mut AppState) {
    let monitor = shell::monitor_dip(hwnd);
    let physical = geometry::logical_to_physical(
        geometry::LogicalRect {
            x: 0,
            y: 0,
            width: monitor.width.max(1) as u32,
            height: monitor.height.max(1) as u32,
        },
        shell::dpi_scale(hwnd),
    );
    let sample = match capture::live_glass_sample(physical) {
        Ok(s) => s,
        Err(e) => {
            state.capture.record_live_glass(capture::GlassSample::empty(&e));
            return;
        }
    };
    if let Err(e) = host.refresh_glass(&sample) {
        state.capture.record_live_glass(capture::GlassSample::empty(&e));
        return;
    }
    state.capture.record_live_glass(sample);
}

/// Interactive-only persistence: save after a render if egui emitted a
/// setting intent that changed canonical settings. The self-test uses the
/// in-memory store instead, so this never writes to HOME during verification.
fn persist_if_changed(
    store: &settings::FileSettingsStore,
    last_saved: &mut settings::CoreSettings,
    core: &settings::CoreSettings,
) {
    if last_saved != core {
        match store.save(core) {
            Ok(()) => *last_saved = core.clone(),
            Err(e) => eprintln!("[settings] could not persist: {e}"),
        }
    }
}

fn run_interactive() -> i32 {
    shell::set_dpi_awareness();
    // Interactive mode uses the real local JSON store; the self-test never
    // touches HOME. A missing or invalid file falls back to working-tree
    // defaults through `FileSettingsStore::load`.
    let store = settings::FileSettingsStore::default_path();
    let persisted = store.load();
    let mut last_saved = persisted.clone();
    println!("[settings] persistence file: {}", store.path().display());
    let initial = geometry::pill_bounds(&persisted.to_geometry(), DETERMINISTIC_MONITOR);
    let physical = geometry::logical_to_physical(initial, 1.0);
    let hwnd = match shell::create_window(physical.width, physical.height, true) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[FAIL] HWND creation failed: {e}");
            return 2;
        }
    };
    // Re-anchor using the live monitor + DPI after the HWND exists.
    let live_monitor = shell::monitor_dip(hwnd);
    let live_scale = shell::dpi_scale(hwnd);
    let settings = persisted.to_geometry();
    let rect = geometry::logical_to_physical(
        geometry::pill_bounds(&settings, live_monitor),
        live_scale,
    );
    if let Err(e) = shell::apply_mode_style(hwnd, IslandMode::Pill)
        .and_then(|_| shell::apply_physical_bounds(hwnd, rect))
    {
        eprintln!("[FAIL] applying Pill window style/bounds failed: {e}");
        return 2;
    }
    println!("[shell] native island running: click Pill or rest the cursor to open; Escape, close button or mouse-leave to return.");

    let egui_ctx = egui::Context::default();
    let (mut render_host, report) = match RenderHost::new(hwnd, rect, egui_ctx, true) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[FAIL] render host creation failed: {e}");
            return 3;
        }
    };
    println!("[device] driver={} feature_level={:#x} glass={}", report.driver, report.feature_level, report.glass_shader);
    println!("[glass] live={} note={}", report.glass_live, report.glass_note);

    let mut state = AppState::default();
    state.replace_core(persisted);
    state.monitor = live_monitor;
    state.dpi_scale = live_scale;
    refresh_live_glass(hwnd, &mut render_host, &mut state);
    shell::set_mode(state.mode);
    unsafe {
        SetTimer(Some(hwnd), CLOCK_TIMER_ID as usize, 1000, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                WM_TIMER if msg.wParam.0 == CLOCK_TIMER_ID as usize => {
                    state.advance();
                    refresh_live_glass(hwnd, &mut render_host, &mut state);
                    let rendered = render_and_apply(hwnd, &mut render_host, &mut state);
                    persist_if_changed(&store, &mut last_saved, &state.core);
                    if let Err(e) = rendered {
                        eprintln!("[frame {}] render failed: {e}", state.frame);
                    }
                }
                shell::WM_APP_OPEN_CLICK => {
                    // The click that opened the island is a Pill interaction;
                    // it must not become an egui click in the Expanded card.
                    let _ = shell::drain_input();
                    state.apply(Intent::Open(OpenSource::Click));
                    let rendered = render_and_apply(hwnd, &mut render_host, &mut state);
                    persist_if_changed(&store, &mut last_saved, &state.core);
                    if let Err(e) = rendered {
                        eprintln!("[open/click] render failed: {e}");
                    }
                }
                shell::WM_APP_HOVER_OPEN => {
                    let _ = shell::drain_input();
                    state.apply(Intent::Open(OpenSource::HoverTimer));
                    let rendered = render_and_apply(hwnd, &mut render_host, &mut state);
                    persist_if_changed(&store, &mut last_saved, &state.core);
                    if let Err(e) = rendered {
                        eprintln!("[open/hover] render failed: {e}");
                    }
                }
                shell::WM_APP_CLOSE => {
                    state.apply(Intent::Close);
                    let rendered = render_and_apply(hwnd, &mut render_host, &mut state);
                    persist_if_changed(&store, &mut last_saved, &state.core);
                    if let Err(e) = rendered {
                        eprintln!("[close] render failed: {e}");
                    }
                }
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
    0
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Release a temporary window created by a bounded CLI probe. The window
/// proc posts WM_QUIT on destroy; no message loop is running in these paths,
/// so the queued quit message is simply discarded with the thread.
fn destroy_probe_window(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

/// Emit a report in the requested machine-readable / human form. Returns false
/// if a requested file could not be written. With `--json`, stdout is kept
/// pure JSON: status chatter goes to stderr instead.
fn emit_report(report: &golden::MatrixReport, args: &[String]) -> bool {
    let json_requested = args.iter().any(|a| a == "--json");
    let mut ok = true;
    if let Some(path) = arg_value(args, "--json-out") {
        match std::fs::write(&path, golden::to_json(report)) {
            Ok(_) => eprintln!("[golden] JSON report written to {path}"),
            Err(e) => {
                eprintln!("[golden] cannot write JSON report to {path}: {e}");
                ok = false;
            }
        }
    }
    if json_requested {
        println!("{}", golden::to_json(report));
    } else {
        println!(
            "[golden] schema={} fixture={} rows={} passed={} failed={} ok={}",
            report.schema, report.fixture, report.total_rows, report.passed_rows,
            report.failed_rows, report.ok
        );
        if let Some(e) = &report.error {
            eprintln!("[golden] error: {e}");
        }
        for row in &report.rows {
            if row.passed {
                println!("[golden] PASS {}", row.id);
            } else {
                eprintln!("[golden] FAIL {} | {:?}", row.id, row.failures);
            }
        }
    }
    ok
}

/// Pure Golden Matrix probe (issue #12/#13). No HWND, no render host, no network.
fn matrix_probe(args: &[String]) -> i32 {
    let fixture_path = arg_value(args, "--fixture");
    let json = match &fixture_path {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                let mut report = golden::report_from_json("", &format!("{path} (unreadable)"));
                report.error = Some(format!("cannot read fixture '{path}': {e}"));
                let _ = emit_report(&report, args);
                return 1;
            }
        },
        None => golden::EMBEDDED_FIXTURE_JSON.to_string(),
    };
    let label = fixture_path.unwrap_or_else(|| "embedded".to_string());
    let report = golden::report_from_json(&json, &label);
    let emitted = emit_report(&report, args);
    if !emitted || !report.ok { 1 } else { 0 }
}

/// Bounded advisory screenshot path (issue #27). Creates the real island
/// window and D3D11 device, renders N real frames, copies the composed back
/// buffer through a CPU-readable staging texture and writes a real PNG with
/// the existing encoder in `capture.rs`.
///
/// ADVISORY EVIDENCE ONLY: no pixel gate, no Golden Matrix assertion, no
/// parity claim. A mapping/content failure exits nonzero and writes no file.
/// The window is created hidden so the command never flashes UI; the D3D11
/// frame is real regardless of window visibility.
fn run_screenshot(args: &[String]) -> i32 {
    let path = match arg_value(args, "--screenshot") {
        Some(value) if !value.trim().is_empty() => std::path::PathBuf::from(value),
        _ => {
            eprintln!("[screenshot] usage: --screenshot <path> [--frames N]");
            return 64;
        }
    };
    let frames = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|i| args.get(i + 1))
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|n| *n >= 1 && *n <= 16)
        .unwrap_or(1);

    shell::set_dpi_awareness();
    let settings = GeometrySettings::default();
    let rect = geometry::logical_to_physical(
        geometry::pill_bounds(&settings, DETERMINISTIC_MONITOR),
        1.0,
    );
    let hwnd = match shell::create_window(rect.width, rect.height, false) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[screenshot] island window creation failed: {e}");
            return 2;
        }
    };
    if let Err(e) = shell::apply_mode_style(hwnd, IslandMode::Pill)
        .and_then(|_| shell::apply_physical_bounds(hwnd, rect))
    {
        eprintln!("[screenshot] island style/bounds failed: {e}");
        destroy_probe_window(hwnd);
        return 2;
    }
    let (mut host, report) = match RenderHost::new(hwnd, rect, egui::Context::default(), false) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[screenshot] render host creation failed: {e}");
            destroy_probe_window(hwnd);
            return 3;
        }
    };
    println!(
        "[screenshot] ADVISORY ONLY | driver={} feature_level={:#x} frames={} size={}x{}",
        report.driver, report.feature_level, frames, rect.width, rect.height
    );

    let mut state = AppState::default();
    state.monitor = DETERMINISTIC_MONITOR;
    state.dpi_scale = 1.0;
    shell::set_mode(state.mode);
    for index in 0..frames {
        state.frame = index;
        state.advance();
        // Capture on the final frame only; the readback happens before
        // Present, while the swap-chain contents are still defined.
        if index + 1 == frames {
            host.request_back_buffer_capture();
        }
        if let Err(e) = render_and_apply(hwnd, &mut host, &mut state) {
            eprintln!("[screenshot] real frame {} failed: {e}", index + 1);
            destroy_probe_window(hwnd);
            return 4;
        }
    }

    let captured = match host.take_back_buffer_capture() {
        Some(Ok(c)) => c,
        Some(Err(e)) => {
            eprintln!("[screenshot] advisory D3D11 readback failed: {e}; no PNG written");
            destroy_probe_window(hwnd);
            return 5;
        }
        None => {
            eprintln!("[screenshot] no frame was rendered; no PNG written");
            destroy_probe_window(hwnd);
            return 5;
        }
    };
    destroy_probe_window(hwnd);

    match capture::write_png_rgba(&path, &captured.rgba, captured.width, captured.height) {
        Ok(written) => match capture::inspect_png(std::path::Path::new(&written)) {
            Ok((width, height)) => {
                let bytes = std::fs::read(&written).unwrap_or_default();
                println!(
                    "[screenshot] real D3D11 back-buffer PNG (advisory, not a pixel gate) | path={} size={}x{} bytes={} fnv1a64={} source={}",
                    written, width, height, bytes.len(), capture::sample_hash(&bytes), captured.source
                );
                0
            }
            Err(e) => {
                eprintln!("[screenshot] written file failed PNG inspection: {e}");
                6
            }
        },
        Err(e) => {
            eprintln!("[screenshot] PNG write failed: {e}; no PNG written");
            6
        }
    }
}

/// Bounded OS adapter diagnostics (issue #27). Reports only what was really
/// observed; unsupported/unavailable states stay honest. Never a gate.
fn run_diagnose(args: &[String]) -> i32 {
    let report = diagnose::probe_all();
    if args.iter().any(|a| a == "--json") {
        println!("{}", diagnose::to_json(&report));
    } else {
        println!("{}", diagnose::render_human(&report));
        println!("[diagnose] bounded probes only: media keys were NOT sent, DDC/CI was read-only, Clean RAM trimmed only this process, and the hotkey was immediately unregistered.");
        println!("[diagnose] advisory diagnostics only: this report never feeds the Golden Matrix, a pixel gate or a support claim about an unobserved state.");
    }
    0
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let diagnose_mode = args.iter().any(|a| a == "--diagnose-os");
    let screenshot_mode = args.iter().any(|a| a == "--screenshot");
    // `--json` alone still means matrix for backward compatibility, but it
    // must not steal the new bounded CLI paths.
    let matrix_mode = !diagnose_mode
        && !screenshot_mode
        && args.iter().any(|a| {
            matches!(a.as_str(), "--matrix" | "--json" | "--json-out" | "--fixture")
        });
    // Keep stdout clean for machine-readable consumers. Bounded CLI paths
    // print their own concise, labelled lines instead of the launch banner.
    if !matrix_mode && !diagnose_mode && !screenshot_mode {
        print_banner();
    }
    let code = if diagnose_mode {
        run_diagnose(&args)
    } else if screenshot_mode {
        run_screenshot(&args)
    } else if matrix_mode {
        matrix_probe(&args)
    } else {
        let self_test_flag = args.iter().any(|a| a == "--self-test");
        let frames = args
            .iter()
            .position(|a| a == "--frames")
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(4)
            .max(1);
        if self_test_flag { self_test(frames) } else { run_interactive() }
    };
    if code != 0 {
        std::process::exit(code);
    }
}
