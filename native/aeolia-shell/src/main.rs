//! Native shell and clock Pill (issues #11/#12).
//!
//!   cargo run -- --self-test [--frames N]   # deterministic Pill self-test
//!   cargo run -- --matrix                    # pure Golden Matrix probe, no window
//!   cargo run -- --matrix --json             # machine-readable report on stdout
//!   cargo run -- --matrix --json-out <path>  # machine-readable report to file
//!   cargo run -- --matrix --fixture <path>   # probe an alternate fixture
//!   cargo run                                # live Pill with a message loop
//!
//! No Electron, WebView2, or Tauri runtime is linked or started. One process
//! owns one AppState; the render host receives immutable frame snapshots.
//! The `--matrix` path touches no Win32/GPU/network resource: it evaluates the
//! fixture against the same pure modules and exits nonzero on any mismatch.

mod app_state;
mod clock;
mod geometry;
mod golden;
mod host;
mod shell;

use app_state::{AppState, IslandMode};
use clock::ClockSnapshot;
use geometry::{GeometrySettings, IslandPosition, IslandScale, IslandStyle, MonitorRect};
use host::RenderHost;
use std::env;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, SetTimer, TranslateMessage, WM_TIMER,
};

const DETERMINISTIC_MONITOR: MonitorRect = MonitorRect { x: 0, y: 0, width: 1920, height: 1080 };

fn print_banner() {
    println!("============================================================");
    println!(" A E O L I A  -  NATIVE SHELL + CLOCK PILL (issue #11)");
    println!();
    println!(" Pure native Rust/Win32/D3D11. No Electron, WebView2 or Tauri.");
    println!(" One canonical AppState; renderers get immutable snapshots.");
    println!(" Frame order: HLSL glass -> D2D/DirectWrite clock+date -> egui (Pill: skipped) -> Present.");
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
    }
    .clamped()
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
    println!(
        "[window] live monitor=({},{}) {}x{} dpi={:.2} (self-test geometry uses deterministic 1920x1080 @ 1.00)",
        window.monitor.x, window.monitor.y, window.monitor.width, window.monitor.height, window.dpi_scale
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
    let (mut render_host, report) = match RenderHost::new(hwnd, initial_physical, egui_ctx) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[FAIL] render host creation failed: {e}");
            return 3;
        }
    };
    println!("[device] driver={} feature_level={:#x}", report.driver, report.feature_level);
    println!("[device] D3D11 device={:#x} context={:#x} swapchain={:#x}", report.device, report.context, report.swapchain);
    println!("[device] D2D device={:#x} context={:#x} DWrite factory={:#x}", report.d2d_device, report.d2d_context, report.dwrite_factory);
    println!("[device] egui renderer initialized={} (Pill skips egui draw/input)", report.egui_renderer);
    println!("[device] glass shader={} | {}", report.glass_shader, render_host.summary());

    // Golden Matrix probe: exact strings + geometry + state outcomes.
    let matrix = golden::load();
    let results = golden::evaluate_all(&matrix);
    let mut failures = 0;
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

    // Deterministic Pill frames, one per Golden Matrix row fixture. The window
    // keeps its initial 150x36 swap chain; alternate geometry outcomes are
    // verified by the pure probe above (no resize gate in this ticket).
    let frame_rows: Vec<&golden::GoldenRow> = matrix.rows.iter().take(frames as usize).collect();
    println!("------------------------------------------------------------");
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
        let snapshot = state.snapshot();
        match render_host.render_frame(&snapshot) {
            Ok(frame) => {
                println!(
                    "[frame {:<2}] {} | clock={} date={} | glass={} d2d={} egui={} | Present(hr=0x{:08x})",
                    frame.frame,
                    frame.state_line.split(" clock=").next().unwrap_or(&frame.state_line),
                    frame.clock_text,
                    frame.date_text,
                    frame.glass_draw,
                    frame.d2d_draw,
                    frame.egui_draw,
                    frame.present_hr as u32
                );
                println!("[frame {:<2}] geometry {}", frame.frame, snapshot.geometry_line());
                if frame.present_hr < 0 {
                    failures += 1;
                }
                if frame.egui_draw != "SKIPPED (egui only in Expanded Mode)" {
                    eprintln!("[frame {}] egui must be skipped outside Expanded Mode", frame.frame);
                    failures += 1;
                }
            }
            Err(e) => {
                eprintln!("[frame {}] render failed: {e}", index + 1);
                failures += 1;
            }
        }
    }

    println!("------------------------------------------------------------");
    if failures == 0 {
        println!("[PASS] self-test complete: {} deterministic Pill frames, all stages executed.", frame_rows.len());
        println!("[PASS] shared D3D11 device validated for glass + D2D/DW + egui resources.");
        println!("[PASS] Golden Matrix rows: exact strings, geometry and state outcomes.");
        println!("[NOTE] egui resources are initialized but only Expanded Mode draws/feeds egui (ticket #03).");
    } else {
        println!("[FAIL] self-test finished with {failures} failed check(s).");
    }
    println!("============================================================");
    if failures > 0 { 4 } else { 0 }
}

fn run_interactive() -> i32 {
    shell::set_dpi_awareness();
    let initial = geometry::pill_bounds(&GeometrySettings::default(), DETERMINISTIC_MONITOR);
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
    let settings = GeometrySettings::default();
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
    println!("[shell] native Pill running (topmost, layered, receives mouse events). Ctrl+C or close to exit.");

    let egui_ctx = egui::Context::default();
    let (mut render_host, report) = match RenderHost::new(hwnd, rect, egui_ctx) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[FAIL] render host creation failed: {e}");
            return 3;
        }
    };
    println!("[device] driver={} feature_level={:#x} glass={}", report.driver, report.feature_level, report.glass_shader);

    let mut state = AppState::default();
    state.monitor = live_monitor;
    state.dpi_scale = live_scale;
    unsafe {
        SetTimer(Some(hwnd), 1, 1000, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                state.advance();
                match render_host.render_frame(&state.snapshot()) {
                    Ok(frame) => println!(
                        "[frame {}] {} clock={} date={} Present(hr=0x{:08x})",
                        frame.frame, frame.state_line.split(" clock=").next().unwrap_or(""),
                        frame.clock_text, frame.date_text, frame.present_hr as u32
                    ),
                    Err(e) => eprintln!("[frame {}] render failed: {e}", state.frame),
                }
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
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

/// Pure Golden Matrix probe (issue #12). No HWND, no render host, no network.
/// Loads the committed fixture (or `--fixture <path>`), evaluates every row
/// against the pure native modules and exits nonzero on any mismatch or
/// malformed fixture.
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

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let matrix_mode = args.iter().any(|a| {
        matches!(a.as_str(), "--matrix" | "--json" | "--json-out" | "--fixture")
    });
    // Keep stdout clean for machine-readable consumers.
    if !matrix_mode {
        print_banner();
    }
    let code = if matrix_mode {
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
