//! Canonical `AppState` for the native runtime (issue #11, ADR-0005).
//!
//! One process owns one `AppState`. It is the only module that mutates island
//! state, settings, geometry inputs and the clock. Renderers receive an
//! immutable `FrameSnapshot` and never own canonical state; the render host
//! holds only GPU resources plus its own immutable size.

use crate::clock::{self, ClockSnapshot};
use crate::geometry::{
    logical_to_physical, GeometrySettings, LogicalRect, MonitorRect, PhysicalRect,
};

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
    /// scope for ticket #11, so no implemented mode is click-through.
    pub fn click_through(self) -> bool {
        false
    }

    /// egui is mounted ONLY in Expanded Mode (ADR-0005). Pill does not feed it
    /// input, regardless of click-through.
    pub fn egui_input(self) -> bool {
        matches!(self, IslandMode::Expanded)
    }
}

/// Where the clock reading comes from. Live mode is the production path;
/// fixed fixtures make the self-test and Golden Matrix deterministic.
#[derive(Clone, Debug)]
pub enum ClockSource {
    Live,
    Fixed(Vec<ClockSnapshot>),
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
}

impl FrameSnapshot {
    pub fn state_line(&self) -> String {
        format!(
            "frame={:<2} mode={:<13} click_through={:<5} egui_input={:<5} egui_render={} \
             clock={} date={}",
            self.frame,
            self.mode.label(),
            self.mode.click_through(),
            self.mode.egui_input(),
            if self.mode.egui_input() { "MOUNTED" } else { "SKIPPED" },
            self.clock_text,
            self.date_text,
        )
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
    pub settings: GeometrySettings,
    pub monitor: MonitorRect,
    pub dpi_scale: f64,
    pub clock: ClockSnapshot,
    clock_source: ClockSource,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: IslandMode::Pill,
            frame: 0,
            settings: GeometrySettings::default(),
            monitor: MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            dpi_scale: 1.0,
            clock: clock::now(),
            clock_source: ClockSource::Live,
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
        Self {
            mode: IslandMode::Pill,
            frame: 0,
            settings,
            monitor,
            dpi_scale,
            clock,
            clock_source: ClockSource::Fixed(fixtures),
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

    /// Produce an immutable snapshot. Renderers get only this value.
    pub fn snapshot(&self) -> FrameSnapshot {
        let logical_rect = crate::geometry::pill_bounds(&self.settings, self.monitor);
        let physical_rect = logical_to_physical(logical_rect, self.dpi_scale);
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> ClockSnapshot {
        ClockSnapshot { year: 2026, month: 11, day: 21, hour: 9, minute: 41 }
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
        let state = AppState::with_fixture(
            GeometrySettings::default(),
            MonitorRect { x: 0, y: 0, width: 1920, height: 1080 },
            1.0,
            vec![fixture()],
        );
        assert_eq!(state.mode, IslandMode::Pill);
        assert!(!state.mode.click_through());
        assert!(!state.mode.egui_input());
        assert_eq!(state.snapshot().clock_text, "09:41");
        assert_eq!(state.snapshot().date_text, "21 Nov");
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
}
