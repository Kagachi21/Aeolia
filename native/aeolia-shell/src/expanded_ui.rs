//! egui UI for Expanded Mode (issue #13, ADR-0005).
//!
//! This module is a pure renderer: it receives an immutable `FrameSnapshot`
//! and returns interaction intents. It never owns or writes canonical state;
//! `AppState::apply` is the only mutator. egui is called only while Expanded
//! Mode is active, so Pill click-through/egui gating is untouched.

use crate::app_state::{FrameSnapshot, InputEvent, Intent};
use crate::capture::CaptureIntent;
use crate::controls::{ControlsIntent, HotkeyKey};
use crate::panels::{self, PanelId};
use crate::settings::{SettingIntent, SettingsPage};
use crate::utility::UtilityIntent;

pub struct UiResult {
    /// Clicks the user made this frame, in order.
    pub intents: Vec<Intent>,
    /// Content height measured from what was actually laid out. The snapshot
    /// already carries the deterministic content height; this value lets a
    /// later ticket refine it with live egui metrics without changing state
    /// ownership.
    #[allow(dead_code)]
    pub measured_content_height: f32,
    /// Passed to `egui_directx11::split_output` by the render host.
    pub full_output: egui::FullOutput,
}

/// Draw one Expanded Mode frame and collect the intents it produced.
pub fn draw(ctx: &egui::Context, snapshot: &FrameSnapshot, input: &[InputEvent]) -> UiResult {
    let mut intents = Vec::new();
    let raw = raw_input(ctx, snapshot, input);
    let full_output = ctx.run_ui(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if snapshot.settings.open {
                // The Settings surface is an egui panel inside the same native
                // process. It renders an immutable snapshot and only emits
                // intents; AppState remains the sole mutator (ADR-0005).
                draw_settings(ui, snapshot, &mut intents);
                return;
            }
            // Top bar: close control, then the working-tree tab strip.
            ui.horizontal(|ui| {
                if ui.button("\u{2715}").on_hover_text("Tutup").clicked() {
                    intents.push(Intent::Close);
                }
                ui.separator();
                for id in snapshot.expanded.iter().flat_map(|e| e.visible_tabs.iter()) {
                    let active = snapshot
                        .expanded
                        .as_ref()
                        .map_or(false, |e| e.active_tab == *id);
                    let label = id.tab_label();
                    let button = ui.selectable_label(active, label);
                    if button.clicked() {
                        if *id == PanelId::Settings {
                            intents.push(Intent::Setting(SettingIntent::OpenSettings));
                        } else {
                            intents.push(Intent::SelectTab(*id));
                        }
                    }
                }
                ui.separator();
                ui.label(snapshot.clock_text.clone());
            });

            ui.separator();
            let active = snapshot.expanded.as_ref().map(|e| e.active_tab);
            match active {
                Some(PanelId::Today) => draw_today(ui, snapshot),
                Some(PanelId::Panels) => draw_grid(ui, &mut intents),
                Some(PanelId::Music) => draw_music(ui, snapshot),
                Some(PanelId::Sholat) => draw_sholat(ui, snapshot),
                Some(PanelId::Web) => draw_web(ui, snapshot, &mut intents),
                Some(PanelId::Shelf) => draw_shelf(ui, snapshot, &mut intents),
                Some(PanelId::Clipboard) => draw_clipboard(ui, snapshot, &mut intents),
                Some(PanelId::Timer) => draw_timer(ui, snapshot, &mut intents),
                Some(PanelId::Reminders) => draw_reminders(ui, snapshot, &mut intents),
                Some(PanelId::Water) => draw_water(ui, snapshot, &mut intents),
                Some(PanelId::Capture) => draw_capture(ui, snapshot, &mut intents),
                Some(PanelId::Controls) => draw_controls(ui, snapshot, &mut intents),
                Some(_) => draw_stub(ui, snapshot),
                None => {
                    ui.label("Expanded Mode");
                }
            }
            ui.separator();
            ui.small(format!(
                "open={} | native content parity, not pixel parity",
                snapshot
                    .expanded
                    .as_ref()
                    .map_or("click", |e| e.open_source.label())
            ));
        });
    });

    UiResult {
        intents,
        measured_content_height: snapshot
            .expanded
            .as_ref()
            .map_or(0.0, |e| e.measured_content_height as f32),
        full_output,
    }
}

/// Build `RawInput` from the immutable snapshot plus any queued Win32 events.
/// Input is only ever assembled in Expanded Mode; Pill frames skip this path.
fn raw_input(_ctx: &egui::Context, snapshot: &FrameSnapshot, events: &[InputEvent]) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(width_hint(snapshot), height_hint(snapshot)),
        )),
        focused: true,
        ..Default::default()
    };
    for event in events {
        match *event {
            InputEvent::PointerMoved { x, y } => {
                input.events.push(egui::Event::PointerMoved(egui::pos2(x, y)));
            }
            InputEvent::PointerButton { pressed, x, y } => {
                input.events.push(egui::Event::PointerButton {
                    pos: egui::pos2(x, y),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            InputEvent::KeyEscape => {
                input.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
    }
    input
}

fn width_hint(snapshot: &FrameSnapshot) -> f32 {
    // Caller resizes the swap chain to this rect before drawing, so the
    // snapshot's logical width is the egui canvas width at 100% DPI.
    snapshot.logical_rect.width as f32
}

fn height_hint(snapshot: &FrameSnapshot) -> f32 {
    snapshot.logical_rect.height as f32
}

fn draw_today(ui: &mut egui::Ui, snapshot: &FrameSnapshot) {
    let t = match &snapshot.expanded {
        Some(e) => &e.today,
        None => return,
    };
    ui.heading(&t.cal_date);
    ui.horizontal(|ui| {
        ui.label(&t.cal_city);
        ui.label("Today");
    });
    ui.horizontal(|ui| {
        ui.label("\u{2039}");
        ui.strong(&t.cal_month);
        ui.label("\u{203A}");
    });
    // Monday-first week header, exact working-tree labels.
    ui.horizontal(|ui| {
        for day in t.week_header.split_whitespace() {
            ui.label(day);
        }
    });
    draw_calendar_grid(ui, snapshot);
    ui.horizontal(|ui| {
        ui.strong("Hari ini");
        ui.label(&t.holiday_agenda);
    });
    if !t.weather.is_empty() {
        ui.label(&t.weather);
    }
    if !t.next_event.is_empty() {
        ui.label(&t.next_event);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(&t.tasks_heading);
        ui.label(&t.task_count);
    });
    if !t.tasks_empty.is_empty() {
        ui.label(&t.tasks_empty);
    }
    ui.horizontal(|ui| {
        ui.label(&t.task_field_label);
        ui.label(&t.task_placeholder);
        ui.label(&t.task_add_button);
    });
}

/// Lightweight Monday-first 6x7 grid derived from the fixture date. Day
/// numbers come from the same pure clock fields as the exact strings above.
fn draw_calendar_grid(ui: &mut egui::Ui, snapshot: &FrameSnapshot) {
    let clock = snapshot.clock;
    let first = panels::weekday_js(clock.year as i64, clock.month as i64, 1);
    let offset = (first + 6) % 7; // Monday-first
    let dim = days_in_month(clock.year as i64, clock.month as i64);
    egui::Grid::new("today-calendar").num_columns(7).show(ui, |ui| {
        for i in 0..42 {
            let day = i as i64 + 1 - offset as i64;
            if day < 1 || day > dim {
                ui.label("·");
            } else {
                let is_today = day == clock.day as i64;
                let text = day.to_string();
                if is_today {
                    ui.strong(text);
                } else {
                    ui.label(text);
                }
            }
            if i % 7 == 6 {
                ui.end_row();
            }
        }
    });
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

fn draw_grid(ui: &mut egui::Ui, intents: &mut Vec<Intent>) {
    ui.label("Semua panel");
    egui::Grid::new("all-panels").num_columns(2).show(ui, |ui| {
        for id in panels::TABS.iter().copied() {
            if ui.button(id.grid_label()).clicked() {
                intents.push(Intent::SelectTab(id));
            }
            if ui.small_button(id.native_status()).clicked() {
                intents.push(Intent::SelectTab(id));
            }
            ui.end_row();
        }
        if ui.button(PanelId::Settings.grid_label()).clicked() {
            intents.push(Intent::Setting(SettingIntent::OpenSettings));
        }
        ui.end_row();
    });
}

/// Music panel (issue #18). Every string comes from the immutable media
/// snapshot; the transport/lyric controls are honest fixture intents and never
/// claim a real media session or audio playback.
fn draw_music(ui: &mut egui::Ui, snapshot: &FrameSnapshot) {
    let m = match &snapshot.expanded {
        Some(e) => &e.music,
        None => return,
    };
    ui.heading(&m.title);
    ui.label(&m.sub);
    ui.horizontal(|ui| {
        ui.label("Lagu sebelumnya");
        ui.label("Putar atau jeda");
        ui.label("Lagu berikutnya");
    });
    ui.horizontal(|ui| {
        ui.label(&m.time_cur);
        ui.label(&m.time_end);
    });
    if !m.progress_title.is_empty() {
        ui.small(&m.progress_title);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(&m.lyric_heading);
        ui.label(&m.lyric_meta);
        ui.label(&m.lyric_state);
    });
    if m.lyric_meta == crate::media::LYRICS_META_EMPTY {
        ui.label(&m.lyric_empty);
    } else {
        ui.label(snapshot.media.lyric_text.clone());
    }
    ui.horizontal(|ui| {
        ui.label(&m.lyric_play);
        ui.label(&m.lyric_reset);
        ui.label(&m.rate);
    });
    ui.small(&m.hint);
    ui.small(crate::media::AUDIO_NATIVE_NOTE);
}

/// Sholat panel (issue #18). Prayer times are deterministic astronomy, not an
/// official Kemenag schedule; the hint says so and audio support stays honest.
fn draw_sholat(ui: &mut egui::Ui, snapshot: &FrameSnapshot) {
    let s = match &snapshot.expanded {
        Some(e) => &e.sholat,
        None => return,
    };
    ui.heading(&s.next_name);
    ui.horizontal(|ui| {
        ui.strong(&s.next_time);
        ui.label(&s.countdown);
    });
    ui.label(&s.moon);
    for (name, time) in &s.times {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.strong(time);
        });
    }
    ui.horizontal(|ui| {
        ui.label("Lokasi");
        ui.label(&s.city);
        ui.label(&s.date);
    });
    ui.small(&s.hint);
    ui.small(crate::media::AUDIO_NATIVE_NOTE);
}

/// Web panel (issue #19). Default sites and the working-tree add-site form are
/// drawn from the immutable snapshot. Clicking a site records a ShellExecute-
/// style open intent; no browser is embedded and no network call is made.
fn draw_web(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let w = &snapshot.utility.web;
    ui.strong(PanelId::Web.grid_label());
    for ((name, display), full) in w.sites.iter().zip(w.site_urls.iter()) {
        if ui.button(format!("{name} · {display}")).clicked() {
            intents.push(Intent::Utility(UtilityIntent::WebOpen(full.clone())));
        }
    }
    // Text buffers are ephemeral egui UI state, never canonical island state.
    let name_id = egui::Id::new("web-site-name");
    let url_id = egui::Id::new("web-site-url");
    let mut name = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<String>(name_id).clone());
    let mut url = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<String>(url_id).clone());
    ui.horizontal(|ui| {
        ui.label(&w.name_label);
        ui.text_edit_singleline(&mut name).on_hover_text(&w.name_placeholder);
    });
    ui.horizontal(|ui| {
        ui.label(&w.url_label);
        ui.text_edit_singleline(&mut url).on_hover_text(&w.url_placeholder);
    });
    ui.ctx().data_mut(|d| {
        *d.get_temp_mut_or_default::<String>(name_id) = name.clone();
        *d.get_temp_mut_or_default::<String>(url_id) = url.clone();
    });
    if ui.button(&w.save_label).clicked() && !url.trim().is_empty() {
        intents.push(Intent::Utility(UtilityIntent::WebAddSite(
            name.trim().to_string(),
            url.trim().to_string(),
        )));
    }
    ui.small(&w.native_note);
}

/// Shelf panel (issue #19). Rows are fixture-backed; remove/clear emit intents
/// and never touch a real desktop file.
fn draw_shelf(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let s = &snapshot.utility.shelf;
    ui.strong(&s.drop_label);
    if s.rows.is_empty() {
        ui.label(&s.empty_text);
    }
    for row in &s.rows {
        ui.horizontal(|ui| {
            ui.label(&row.name);
            ui.label(&row.size);
            ui.label(&row.time);
            if ui.small_button("\u{00d7}").on_hover_text("Remove").clicked() {
                intents.push(Intent::Utility(UtilityIntent::ShelfRemove(row.id.clone())));
            }
        });
    }
    if ui.small_button("Clear").clicked() {
        intents.push(Intent::Utility(UtilityIntent::ShelfClear));
    }
    ui.small(&s.native_note);
}

/// Clipboard panel (issue #19). Text-only fixture history with exact working-
/// tree Salin/Tempel/Tersalin/Ditempel/Gagal labels. No clipboard write or
/// auto-paste keystroke is performed: both actions are intents only.
fn draw_clipboard(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let c = &snapshot.utility.clipboard;
    ui.horizontal(|ui| {
        ui.strong(&c.count_text);
        if ui.link(&c.clear_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::ClipClear));
        }
    });
    ui.small(&c.hint);
    if c.rows.is_empty() {
        ui.label(&c.empty_text);
    }
    for row in &c.rows {
        ui.horizontal(|ui| {
            ui.label(&row.text);
            ui.label(&row.time);
            let copy = if row.feedback.is_empty() { row.copy_label.as_str() } else { row.feedback.as_str() };
            if ui.small_button(copy).clicked() {
                intents.push(Intent::Utility(UtilityIntent::ClipCopy(row.id.clone())));
            }
            if row.feedback.is_empty() && ui.small_button(&row.paste_label).clicked() {
                intents.push(Intent::Utility(UtilityIntent::ClipPaste(row.id.clone())));
            }
        });
    }
    ui.small(&c.native_note);
}

/// Timer panel (issue #19). Chips and Stop are exact working-tree controls;
/// countdown values come from deterministic fixture seconds.
fn draw_timer(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let t = &snapshot.utility.timer;
    ui.horizontal(|ui| {
        for chip in &t.chips {
            if ui.button(chip).clicked() {
                let mins = chip.trim_end_matches(" min").parse::<u64>().unwrap_or(0);
                intents.push(Intent::Utility(UtilityIntent::TimerStart(mins)));
            }
        }
        if ui.button(&t.stop_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::TimerReset));
        }
    });
    ui.label(&t.text);
}

/// Eye break reminder panel (issue #19). The countdown strings are exact;
/// notifications and the 740 Hz beep are recorded as intents/outcomes only.
fn draw_reminders(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let r = &snapshot.utility.reminders;
    ui.horizontal(|ui| {
        ui.strong(&r.title);
        ui.label(&r.sub);
        ui.label(&r.badge);
    });
    ui.horizontal(|ui| {
        if ui.selectable_label(r.badge == crate::utility::BADGE_ON, &r.toggle).clicked() {
            intents.push(Intent::Utility(UtilityIntent::EyeToggle));
        }
        for (chip, minutes) in r.chips.iter().zip([20u32, 30, 45, 60]) {
            if ui.selectable_label(r.active_min == minutes, chip).clicked() {
                intents.push(Intent::Utility(UtilityIntent::EyeSetMin(minutes)));
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button(&r.alarm_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::EyeTry));
        }
        if ui.link(&r.try_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::EyeTry));
        }
    });
    ui.label(&r.text);
    ui.small(&r.native_note);
}

/// Water reminder panel (issue #19). Every label, stepper value and schedule
/// string comes from the immutable fixture-backed snapshot.
fn draw_water(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let w = &snapshot.utility.water;
    ui.horizontal(|ui| {
        ui.strong(&w.title);
        ui.label(&w.sub);
        ui.label(&w.badge);
    });
    ui.label(&w.now_text);
    if ui.button(&w.add_label).clicked() {
        intents.push(Intent::Utility(UtilityIntent::WaterAdd));
    }
    ui.small(&w.schedule);
    let steppers = [
        (w.stepper_labels[0].as_str(), "goal-", "goal+", w.goal_text.as_str()),
        (w.stepper_labels[1].as_str(), "start-", "start+", w.start_text.as_str()),
        (w.stepper_labels[2].as_str(), "end-", "end+", w.end_text.as_str()),
        (w.stepper_labels[3].as_str(), "every-", "every+", w.every_text.as_str()),
    ];
    ui.horizontal(|ui| {
        for (label, minus, plus, value) in steppers {
            ui.label(label);
            if ui.small_button("\u{2212}").clicked() {
                intents.push(Intent::Utility(UtilityIntent::WaterStep(minus.to_string())));
            }
            ui.strong(value);
            if ui.small_button("+").clicked() {
                intents.push(Intent::Utility(UtilityIntent::WaterStep(plus.to_string())));
            }
        }
    });
    ui.horizontal(|ui| {
        if ui.button(&w.test_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::WaterTest));
        }
        let mut sound = w.sound_on;
        if ui.checkbox(&mut sound, &w.sound_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::WaterSetSound(sound)));
        }
        if ui.link(&w.toggle_label).clicked() {
            intents.push(Intent::Utility(UtilityIntent::WaterSetEnabled(!w.enabled)));
        }
    });
    ui.small(crate::utility::REMINDER_NATIVE_NOTE);
}

/// Capture panel (issue #20). Four exact working-tree tiles, the Ctrl+Shift+S
/// hint, the honest status line and Buka folder. Every tile only emits an
/// intent; the AppState adapter owns the result. Record stays a NO-GO tile.
fn draw_capture(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let c = &snapshot.capture;
    ui.horizontal(|ui| {
        ui.strong(c.title);
        ui.label(c.sub);
        ui.label(c.shortcut_hint);
    });
    ui.horizontal(|ui| {
        if ui.button(c.full_label).clicked() {
            intents.push(Intent::Capture(CaptureIntent::FullScreen));
        }
        if ui.button(c.area_label).clicked() {
            intents.push(Intent::Capture(CaptureIntent::Area));
        }
        if ui.button(c.window_label).clicked() {
            intents.push(Intent::Capture(CaptureIntent::Window));
        }
        if ui.button(c.record_label).on_hover_text(&c.record_note).clicked() {
            intents.push(Intent::Capture(CaptureIntent::RecordScreen));
        }
    });
    ui.label(&c.status_text);
    if ui.small_button(c.folder_label).clicked() {
        intents.push(Intent::Capture(CaptureIntent::OpenFolder));
    }
    ui.small(&c.record_note);
}

/// Draw the Controls panel from the immutable fixture-backed snapshot (issue #21).
/// Every widget emits a `ControlsIntent`; nothing here writes canonical state,
/// claims a real hotkey registration or synthesizes an OS keystroke.
fn draw_controls(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let c = &snapshot.controls;
    ui.strong(&c.tab_label);
    ui.horizontal(|ui| {
        ui.label(&c.brightness_label);
        ui.label(&c.brightness_value);
        if c.brightness_disabled {
            ui.small("DDC/CI unsupported");
        }
    });
    ui.horizontal(|ui| {
        ui.label(&c.volume_label);
        ui.label(&c.volume_value);
        if ui.small_button(&c.mute_label).clicked() {
            intents.push(Intent::Controls(ControlsIntent::Mute));
        }
    });
    ui.horizontal(|ui| {
        for (label, uri) in &c.tiles {
            if uri.is_empty() {
                continue;
            }
            if ui.small_button(label).clicked() {
                intents.push(Intent::Controls(ControlsIntent::SettingsTile(uri.clone())));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(&c.cpu_text);
        ui.label(&c.ram_text);
        if ui.button(&c.clean_ram_label).clicked() {
            intents.push(Intent::Controls(ControlsIntent::CleanRam));
        }
    });
    ui.small(&c.hint);
    ui.separator();
    ui.small(crate::controls::KEYS_SECTION);
    for (key, combo, label, hint) in [
        (
            HotkeyKey::Open,
            &c.hotkey_open,
            crate::controls::HOTKEY_OPEN_LABEL,
            crate::controls::HOTKEY_OPEN_HINT,
        ),
        (
            HotkeyKey::PlayPause,
            &c.hotkey_play,
            crate::controls::HOTKEY_PLAY_LABEL,
            crate::controls::HOTKEY_PLAY_HINT,
        ),
        (
            HotkeyKey::Capture,
            &c.hotkey_capture,
            crate::controls::CAPTURE_ROW_LABEL,
            crate::controls::CAPTURE_ROW_HINT,
        ),
    ] {
        let result = c.hotkey_results.get(key.token()).map(String::as_str).unwrap_or("-");
        let button = ui.small_button(format!("{label} ({combo}) [{result}]"));
        if button.on_hover_text(hint).clicked() {
            intents.push(Intent::Controls(ControlsIntent::HotkeyFire(key)));
        }
    }
    ui.small(crate::controls::SYSTEM_NOTE);
    ui.small(crate::controls::NATIVE_NOTE);
}

fn draw_stub(ui: &mut egui::Ui, snapshot: &FrameSnapshot) {
    if let Some(e) = &snapshot.expanded {
        ui.heading(e.active_tab.grid_label());
        ui.label(&e.active_stub);
        ui.small(format!("source: {}", e.active_tab.token()));
    }
}

/// Draw the native Settings surface from an immutable snapshot. Every control
/// emits an intent; nothing here writes canonical state. Content is the exact
/// working-tree copy for all twelve pages (#15, native content parity, not
/// pixel parity). OS-capability gaps carry an explicit honest value and no
/// action, so the surface never pretends an unsupported control succeeded.
fn draw_settings(ui: &mut egui::Ui, snapshot: &FrameSnapshot, intents: &mut Vec<Intent>) {
    let s = &snapshot.settings;
    ui.horizontal(|ui| {
        if ui.button("\u{2715}").on_hover_text(s.close_label).clicked() {
            intents.push(Intent::Setting(SettingIntent::CloseSettings));
        }
        ui.heading(s.header);
    });
    ui.label(s.search_placeholder);
    ui.separator();

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.strong(s.brand);
            for entry in &s.pages {
                let page = SettingsPage::parse(entry.token);
                let active = s.active_page == page;
                if ui.selectable_label(active, entry.token).clicked() {
                    intents.push(Intent::Setting(SettingIntent::SelectPage(page)));
                }
            }
            ui.small(s.footer);
        });
        ui.separator();
        ui.vertical(|ui| {
            let content = s.active_page_content();
            let mut last_section = "";
            for row in &content.rows {
                if row.section != last_section {
                    ui.strong(row.section);
                    last_section = row.section;
                }
                ui.horizontal(|ui| {
                    if !row.label.is_empty() {
                        ui.label(&row.label);
                    }
                    if !row.description.is_empty() {
                        ui.small(&row.description);
                    }
                    if !row.value.is_empty() {
                        ui.label(&row.value);
                    }
                    // Every actionable row has a real control: activating it
                    // emits a SettingIntent that only AppState::apply mutates.
                    // Geometry keys re-apply immediately; all others update
                    // canonical state and are persisted by the host adapter.
                    if let Some(action) = &row.action {
                        if ui.small_button("set").clicked() {
                            intents.push(Intent::Setting(action.clone()));
                        }
                    }
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_state::{AppState, OpenSource};
    use crate::clock::ClockSnapshot;
    use crate::geometry::{GeometrySettings, MonitorRect};

    fn snapshot(tab: PanelId) -> FrameSnapshot {
        let mut state = AppState::with_fixture(
            GeometrySettings::default(),
            MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            1.0,
            vec![ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }],
        );
        state.apply(Intent::Open(OpenSource::Click));
        state.apply(Intent::SelectTab(tab));
        state.snapshot()
    }

    #[test]
    fn today_ui_reports_no_intents_without_input() {
        let ctx = egui::Context::default();
        let result = draw(&ctx, &snapshot(PanelId::Today), &[]);
        assert!(result.intents.is_empty());
        assert_eq!(result.measured_content_height, 204.0);
    }

    #[test]
    fn grid_and_stub_panels_render_without_panicking() {
        let ctx = egui::Context::default();
        for tab in [PanelId::Panels, PanelId::Deck] {
            let result = draw(&ctx, &snapshot(tab), &[]);
            assert!(result.intents.is_empty());
        }
    }

    #[test]
    fn all_six_utility_panels_render_without_emitting_intents() {
        let ctx = egui::Context::default();
        for tab in [
            PanelId::Web,
            PanelId::Shelf,
            PanelId::Clipboard,
            PanelId::Timer,
            PanelId::Reminders,
            PanelId::Water,
        ] {
            let result = draw(&ctx, &snapshot(tab), &[]);
            assert!(result.intents.is_empty(), "{} must be inert without input", tab.token());
        }
    }

    #[test]
    fn controls_panel_renders_without_emitting_intents() {
        let ctx = egui::Context::default();
        let snap = snapshot(PanelId::Controls);
        assert_eq!(snap.controls.tab_label, "Controls");
        assert_eq!(snap.controls.brightness_value, "50");
        assert_eq!(snap.controls.volume_value, "50");
        assert_eq!(snap.controls.clean_ram_label, "Clear RAM");
        assert!(snap.controls.brightness_disabled);
        let result = draw(&ctx, &snap, &[]);
        assert!(result.intents.is_empty());
    }

    #[test]
    fn escape_input_is_forwarded_to_egui() {
        let ctx = egui::Context::default();
        let raw = raw_input(&ctx, &snapshot(PanelId::Today), &[InputEvent::KeyEscape]);
        assert!(raw.events.iter().any(|e| matches!(
            e,
            egui::Event::Key { key: egui::Key::Escape, .. }
        )));
    }
}
