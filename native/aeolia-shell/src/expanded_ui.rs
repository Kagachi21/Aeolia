//! egui UI for Expanded Mode (issue #13, ADR-0005).
//!
//! This module is a pure renderer: it receives an immutable `FrameSnapshot`
//! and returns interaction intents. It never owns or writes canonical state;
//! `AppState::apply` is the only mutator. egui is called only while Expanded
//! Mode is active, so Pill click-through/egui gating is untouched.

use crate::app_state::{FrameSnapshot, InputEvent, Intent};
use crate::panels::{self, PanelId};
use crate::settings::{SettingIntent, SettingsPage};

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
        for tab in [PanelId::Panels, PanelId::Web, PanelId::Deck] {
            let result = draw(&ctx, &snapshot(tab), &[]);
            assert!(result.intents.is_empty());
        }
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
