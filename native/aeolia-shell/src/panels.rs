//! Panel registry, exact working-tree panel labels, and fixture-backed Today
//! content (issue #13, ADR-0002/0004).
//!
//! Source of truth is the current working tree, not pixel output:
//!   * default visible tabs: `src/main/settings.ts:127-130`
//!   * canonical TABS order: `src/renderer/renderer.ts:875-879`
//!   * tab-strip accessible labels: `src/renderer/index.html:127-186`
//!   * grid labels (`capitalize`): `src/renderer/renderer.ts:1260-1299`
//!   * Today strings: `src/renderer/index.html:280-305`,
//!     `src/renderer/panels.ts:6-89,780-810`, `src/renderer/renderer.ts:1301-1319`
//!
//! Native Content Parity keeps the labels/order exactly. Today, the grid,
//! Music/Sholat, the six utility panels A (issue #19), Capture (issue #20) and
//! Controls (issue #21) are fixture-backed; the remaining surfaces stay honest
//! stubs. No panel in this module fabricates meeting, media, download,
//! weather, clipboard, file or OS capability data.

use crate::clock::{ClockSnapshot, DAYS_SHORT_ID, MONTHS_ID, MONTHS_SHORT_ID};

/// Stable token for every registered surface. `token()` is the working-tree
/// `data-tab` value and the persisted `lastTab` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelId {
    Web,
    Notifications,
    Shelf,
    Clipboard,
    Music,
    Today,
    Sholat,
    Timer,
    Reminders,
    Water,
    Capture,
    Controls,
    Deck,
    Calls,
    /// Pinned "All panels" grid (working tree `data-tab="panels"`).
    Panels,
    /// Pinned gear: opens the Settings window, never a panel. Ticket #14 owns
    /// Settings, so the native build reports an honest stub here.
    Settings,
}

impl PanelId {
    pub fn parse(token: &str) -> Self {
        match token {
            "web" => Self::Web,
            "notifications" => Self::Notifications,
            "shelf" => Self::Shelf,
            "clipboard" => Self::Clipboard,
            "music" => Self::Music,
            "today" => Self::Today,
            "sholat" => Self::Sholat,
            "timer" => Self::Timer,
            "reminders" => Self::Reminders,
            "water" => Self::Water,
            "capture" => Self::Capture,
            "controls" => Self::Controls,
            "deck" => Self::Deck,
            "calls" => Self::Calls,
            "panels" => Self::Panels,
            "settings" => Self::Settings,
            _ => Self::Web,
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Notifications => "notifications",
            Self::Shelf => "shelf",
            Self::Clipboard => "clipboard",
            Self::Music => "music",
            Self::Today => "today",
            Self::Sholat => "sholat",
            Self::Timer => "timer",
            Self::Reminders => "reminders",
            Self::Water => "water",
            Self::Capture => "capture",
            Self::Controls => "controls",
            Self::Deck => "deck",
            Self::Calls => "calls",
            Self::Panels => "panels",
            Self::Settings => "settings",
        }
    }

    /// Tab-strip accessible label from `src/renderer/index.html:127-186`.
    /// The tab strip is icon-only; `aria-label` is the user-visible name.
    /// Where the grid uses a different word (`Notifications` vs `Notifikasi`)
    /// the tab-strip value is the oracle for the strip and the grid value is
    /// recorded separately in the Golden Matrix.
    pub fn tab_label(self) -> &'static str {
        match self {
            Self::Web => "Web",
            Self::Notifications => "Notifikasi",
            Self::Shelf => "Shelf",
            Self::Clipboard => "Clipboard",
            Self::Music => "Music",
            Self::Today => "Today",
            Self::Sholat => "Sholat",
            Self::Controls => "Controls",
            Self::Timer => "Timer",
            Self::Reminders => "Reminders",
            Self::Water => "Water",
            Self::Capture => "Capture",
            Self::Deck => "Deck",
            Self::Calls => "Calls",
            Self::Panels => "Semua panel",
            Self::Settings => "Settings",
        }
    }

    /// All-panels grid label: `tab.charAt(0).toUpperCase() + tab.slice(1)`
    /// (`src/renderer/renderer.ts:1269`), plus the pinned `Settings` tile.
    pub fn grid_label(self) -> &'static str {
        match self {
            Self::Web => "Web",
            Self::Notifications => "Notifications",
            Self::Shelf => "Shelf",
            Self::Clipboard => "Clipboard",
            Self::Music => "Music",
            Self::Today => "Today",
            Self::Sholat => "Sholat",
            Self::Timer => "Timer",
            Self::Reminders => "Reminders",
            Self::Water => "Water",
            Self::Capture => "Capture",
            Self::Controls => "Controls",
            Self::Deck => "Deck",
            Self::Calls => "Calls",
            Self::Panels => "Panels",
            Self::Settings => "Settings",
        }
    }

    pub fn is_pinned(self) -> bool {
        matches!(self, Self::Panels | Self::Settings)
    }

    /// Real fixture-backed native panels: Today, the All-panels grid, Music
    /// and Sholat (issue #18), plus Web, Shelf, Clipboard, Timer, Reminders and
    /// Water (issue #19). Everything else stays an honest stub; Settings is a
    /// pinned surface owned by ticket #14.
    pub fn native_status(self) -> &'static str {
        match self {
            Self::Today
            | Self::Panels
            | Self::Music
            | Self::Sholat
            | Self::Web
            | Self::Shelf
            | Self::Clipboard
            | Self::Timer
            | Self::Reminders
            | Self::Water
            | Self::Capture
            | Self::Controls => "IMPLEMENTED",
            _ => "STUB",
        }
    }

    /// Deterministic logical content height (pixels, excluding the tab strip
    /// and card padding) used by `geometry::expanded_bounds`. This is content
    /// measurement, not a hardcoded window height: Today reserves six
    /// calendar rows plus six text rows, the grid reserves eight rows, and a
    /// stub reserves three. A later ticket may refine this with live egui
    /// text metrics; the clamp in `geometry.rs` stays the safety net.
    pub fn measured_content_height(self) -> i64 {
        const LINE: i64 = 18;
        const CAL_ROW: i64 = 16;
        match self {
            Self::Today => 6 * CAL_ROW + 6 * LINE, // 204
            Self::Panels => 8 * LINE,              // 144
            // Music: card + lyrics head + four lyric rows + controls + hint.
            Self::Music => 9 * LINE,               // 162
            // Sholat: sky + five prayer rows + city/date + hint.
            Self::Sholat => 7 * LINE,              // 126
            // Issue #19 utility panels: deterministic logical content rows.
            Self::Web => 6 * LINE,                 // 108 (3 sites + add + form)
            Self::Shelf => 5 * LINE,               // 90 (drop zone + rows)
            Self::Clipboard => 6 * LINE,           // 108 (head + hint + rows)
            Self::Timer => 4 * LINE,               // 72 (chips + status)
            Self::Reminders => 9 * LINE,           // 162 (head + chips + actions + countdown)
            Self::Water => 12 * LINE,              // 216 (head + track + schedule + 4 steppers + actions)
            // Issue #20 Capture: four tiles + hint/status row + folder row.
            Self::Capture => 6 * LINE,             // 108
            // Issue #21 Controls: two wells + five tiles + strip + hint.
            Self::Controls => 8 * LINE,            // 144
            _ => 3 * LINE,                         // 54 (honest stub)
        }
    }
}

/// Canonical `TABS` order from `src/renderer/renderer.ts:875-879`.
pub const TABS: [PanelId; 14] = [
    PanelId::Web,
    PanelId::Notifications,
    PanelId::Shelf,
    PanelId::Clipboard,
    PanelId::Music,
    PanelId::Today,
    PanelId::Sholat,
    PanelId::Timer,
    PanelId::Reminders,
    PanelId::Water,
    PanelId::Capture,
    PanelId::Controls,
    PanelId::Deck,
    PanelId::Calls,
];

/// Default visible tabs from `src/main/settings.ts:127-130`, followed by the
/// pinned grid control from `src/renderer/index.html:179-182`. The clock and
/// Settings gear are also pinned but are not selectable panels; they are
/// rendered by the tab-strip UI without entering the panel registry.
pub const DEFAULT_VISIBLE_TABS: [PanelId; 9] = [
    PanelId::Web,
    PanelId::Notifications,
    PanelId::Shelf,
    PanelId::Clipboard,
    PanelId::Music,
    PanelId::Today,
    PanelId::Controls,
    PanelId::Panels,
    PanelId::Settings,
];

/// Grid labels in the exact order `renderPanels()` emits them: the fourteen
/// `TABS` tokens, then the pinned Settings tile.
pub fn grid_labels() -> Vec<&'static str> {
    let mut labels: Vec<&'static str> = TABS.iter().map(|p| p.grid_label()).collect();
    labels.push(PanelId::Settings.grid_label());
    labels
}

/// Tab-strip labels for the initially visible panels, in working-tree order.
pub fn default_tab_labels() -> Vec<&'static str> {
    DEFAULT_VISIBLE_TABS.iter().map(|p| p.tab_label()).collect()
}

/// Honest stub copy. This does not reuse the working-tree panel copy because
/// showing that copy here would imply the native panel works. The original
/// copy stays reachable through each row's `source_pointer` for a later ticket.
pub fn stub_text(id: PanelId) -> String {
    format!("{} - not implemented in the native build yet.", id.grid_label())
}

/// Exact, fixture-backed Today strings. No live network or wall-clock is read:
/// `clock` is the deterministic fixture and the extras stay honestly empty
/// because the working-tree defaults are `weatherEnabled: false` and
/// `calendarIcalUrl: ''` (`src/main/settings.ts:182,184`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodayContent {
    pub cal_date: String,
    pub cal_city: String,
    pub cal_month: String,
    pub week_header: String,
    pub holiday_agenda: String,
    pub tasks_heading: String,
    pub task_count: String,
    pub tasks_empty: String,
    pub task_field_label: String,
    pub task_placeholder: String,
    pub task_add_button: String,
    pub weather: String,
    pub next_event: String,
}

/// JS `getDay()` index (Sunday = 0) from a pure Gregorian date. Howard
/// Hinnant's days-from-civil algorithm; 1970-01-01 was a Thursday (index 4).
pub fn weekday_js(year: i64, month: i64, day: i64) -> usize {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    ((days + 4).rem_euclid(7)) as usize
}

/// Fixed-date national holidays from `src/renderer/panels.ts:19-26`
/// (month is zero-based there). Religious/movable dates are deliberately not
/// guessed; the agenda says so explicitly.
const HOLIDAYS: [(u32, u32, &str); 6] = [
    (1, 1, "Tahun Baru Masehi"),
    (5, 1, "Hari Buruh"),
    (5, 20, "Hari Kebangkitan Nasional"),
    (6, 1, "Hari Lahir Pancasila"),
    (8, 17, "HUT Kemerdekaan RI"),
    (12, 25, "Libur Natal"),
];

fn next_holiday(clock: &ClockSnapshot) -> Option<(u32, u32, &str, i64, usize)> {
    let start_days = days_from_civil(clock.year as i64, clock.month as i64, clock.day as i64);
    let mut best: Option<(u32, u32, &str, i64, usize)> = None;
    for year in [clock.year as i64, clock.year as i64 + 1] {
        for (month, day, name) in HOLIDAYS {
            let days = days_from_civil(year, month as i64, day as i64) - start_days;
            if days >= 0 && best.map_or(true, |b| days < b.3) {
                best = Some((month, day, name, days, weekday_js(year, month as i64, day as i64)));
            }
        }
    }
    best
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

/// Build Today content from a deterministic clock and city. `tasks` is the
/// fixture task count (zero in every committed row), so no task data is
/// invented.
pub fn build_today(clock: &ClockSnapshot, city: &str, tasks: usize) -> TodayContent {
    let weekday = weekday_js(clock.year as i64, clock.month as i64, clock.day as i64);
    let cal_date = format!(
        "{}, {} {} {}",
        DAYS_SHORT_ID[weekday], clock.day, MONTHS_ID[(clock.month - 1) as usize], clock.year
    );
    let cal_month = format!("{} {}", MONTHS_ID[(clock.month - 1) as usize], clock.year);

    let holiday = HOLIDAYS
        .iter()
        .find(|(m, d, _)| *m == clock.month && *d == clock.day)
        .map(|(_, _, name)| *name);
    let mut parts: Vec<String> = Vec::new();
    match holiday {
        Some(name) => parts.push(format!("{name} hari ini.")),
        None => parts.push("Tidak ada acara.".to_string()),
    }
    if let Some((month, day, name, days, wd)) = next_holiday(clock) {
        parts.push(format!(
            "{} - {}, {} {} ({} hari lagi)",
            name,
            DAYS_SHORT_ID[wd],
            day,
            MONTHS_SHORT_ID[(month - 1) as usize],
            days
        ));
    }
    parts.push("Hari libur keagamaan mengikuti kalender resmi.".to_string());

    TodayContent {
        cal_date,
        cal_city: format!("\u{25CF} {city}"),
        cal_month,
        week_header: "Mon Tue Wed Thu Fri Sat Sun".to_string(),
        holiday_agenda: parts.join(" "),
        tasks_heading: "Tasks".to_string(),
        task_count: format!("{tasks} tugas"),
        tasks_empty: if tasks == 0 { "No tasks yet".to_string() } else { String::new() },
        task_field_label: "Tugas".to_string(),
        task_placeholder: "Add a task...".to_string(),
        task_add_button: "Add".to_string(),
        weather: String::new(),
        next_event: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ClockSnapshot {
        ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }
    }

    #[test]
    fn default_tab_labels_match_working_tree_order() {
        assert_eq!(
            default_tab_labels(),
            vec!["Web", "Notifikasi", "Shelf", "Clipboard", "Music", "Today", "Controls", "Semua panel", "Settings"]
        );
    }

    #[test]
    fn grid_labels_match_render_panels() {
        assert_eq!(
            grid_labels(),
            vec![
                "Web", "Notifications", "Shelf", "Clipboard", "Music", "Today", "Sholat",
                "Timer", "Reminders", "Water", "Capture", "Controls", "Deck", "Calls",
                "Settings"
            ]
        );
    }

    #[test]
    fn implemented_panels_include_all_six_utility_panels() {
        for id in TABS {
            let implemented = matches!(
                id,
                PanelId::Today
                    | PanelId::Music
                    | PanelId::Sholat
                    | PanelId::Web
                    | PanelId::Shelf
                    | PanelId::Clipboard
                    | PanelId::Timer
                    | PanelId::Reminders
                    | PanelId::Water
                    | PanelId::Capture
                    | PanelId::Controls
            );
            assert_eq!(
                id.native_status(),
                if implemented { "IMPLEMENTED" } else { "STUB" },
                "status for {}",
                id.token()
            );
        }
        assert_eq!(PanelId::Panels.native_status(), "IMPLEMENTED");
        assert!(stub_text(PanelId::Deck).contains("not implemented in the native build yet"));
    }

    #[test]
    fn deck_and_calls_remain_reachable_honest_stubs() {
        assert_eq!(TABS[12], PanelId::Deck);
        assert_eq!(TABS[13], PanelId::Calls);
        assert_eq!(PanelId::Deck.tab_label(), "Deck");
        assert_eq!(PanelId::Calls.tab_label(), "Calls");
        assert_eq!(PanelId::Deck.grid_label(), "Deck");
        assert_eq!(PanelId::Calls.grid_label(), "Calls");
        assert_eq!(PanelId::Deck.native_status(), "STUB");
        assert_eq!(PanelId::Calls.native_status(), "STUB");
        assert_eq!(stub_text(PanelId::Deck), "Deck - not implemented in the native build yet.");
        assert_eq!(stub_text(PanelId::Calls), "Calls - not implemented in the native build yet.");
        let grid = grid_labels();
        assert_eq!(grid[12], "Deck");
        assert_eq!(grid[13], "Calls");
        // Grid-only: neither stub is pinned to the default tab strip.
        assert!(!DEFAULT_VISIBLE_TABS.contains(&PanelId::Deck));
        assert!(!DEFAULT_VISIBLE_TABS.contains(&PanelId::Calls));
    }

    #[test]
    fn today_strings_are_exact_for_the_fixture() {
        let t = build_today(&fixture(), "Jakarta", 0);
        assert_eq!(t.cal_date, "Sab, 21 November 2026");
        assert_eq!(t.cal_city, "\u{25CF} Jakarta");
        assert_eq!(t.cal_month, "November 2026");
        assert_eq!(t.week_header, "Mon Tue Wed Thu Fri Sat Sun");
        assert_eq!(
            t.holiday_agenda,
            "Tidak ada acara. Libur Natal - Jum, 25 Des (34 hari lagi) Hari libur keagamaan mengikuti kalender resmi."
        );
        assert_eq!(t.task_count, "0 tugas");
        assert_eq!(t.tasks_empty, "No tasks yet");
        assert_eq!(t.task_placeholder, "Add a task...");
        assert!(t.weather.is_empty());
        assert!(t.next_event.is_empty());
    }

    #[test]
    fn weekday_algorithm_matches_js_getday_for_known_dates() {
        assert_eq!(weekday_js(1970, 1, 1), 4); // Thursday
        assert_eq!(weekday_js(2026, 11, 21), 6); // Saturday
        assert_eq!(weekday_js(2026, 12, 25), 5); // Friday
    }

    #[test]
    fn measured_heights_are_content_derived() {
        assert_eq!(PanelId::Today.measured_content_height(), 204);
        assert_eq!(PanelId::Panels.measured_content_height(), 144);
        assert_eq!(PanelId::Music.measured_content_height(), 162);
        assert_eq!(PanelId::Sholat.measured_content_height(), 126);
        assert_eq!(PanelId::Web.measured_content_height(), 108);
        assert_eq!(PanelId::Shelf.measured_content_height(), 90);
        assert_eq!(PanelId::Clipboard.measured_content_height(), 108);
        assert_eq!(PanelId::Timer.measured_content_height(), 72);
        assert_eq!(PanelId::Reminders.measured_content_height(), 162);
        assert_eq!(PanelId::Water.measured_content_height(), 216);
        assert_eq!(PanelId::Deck.measured_content_height(), 54);
    }
}
