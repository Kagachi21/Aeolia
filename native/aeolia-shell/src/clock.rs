//! Exact clock and date strings for the Pill (issue #11).
//!
//! Source of truth: `src/renderer/renderer.ts:247,305-312`:
//!   `pad = (n) => String(n).padStart(2, '0')`
//!   clock = `${pad(getHours())}:${pad(getMinutes())}`            -> HH:MM
//!   date  = `${getDate()} ${toLocaleDateString('id-ID',{month:'short'})}` -> d MMM
//!
//! The day is NOT zero-padded (JS `getDate()`), and months use the Indonesian
//! CLDR short names (`Mei`, `Agu`, `Okt` differ from English). Rust std has no
//! ICU locale data, so the current default is reproduced with an explicit
//! table; full locale-data support is the documented gap (see crate README).

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Minimal, locale-free snapshot of the fields the renderer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockSnapshot {
    pub year: u16,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// Read the current local time from Win32 (equivalent to JS `new Date()` with
/// `getHours()/getMinutes()/getDate()`, which are all local time).
pub fn now() -> ClockSnapshot {
    unsafe {
        let st: SYSTEMTIME = GetLocalTime();
        ClockSnapshot {
            year: st.wYear,
            month: st.wMonth as u32,
            day: st.wDay as u32,
            hour: st.wHour as u32,
            minute: st.wMinute as u32,
        }
    }
}

/// Reproduces `toLocaleDateString('id-ID', { month: 'short' })`.
pub fn indonesian_short_month(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "Mei",
        6 => "Jun",
        7 => "Jul",
        8 => "Agu",
        9 => "Sep",
        10 => "Okt",
        11 => "Nov",
        12 => "Des",
        _ => "???",
    }
}

/// `HH:MM` with 24-hour, zero-padded fields (`pad` in renderer.ts:247).
pub fn format_clock(s: &ClockSnapshot) -> String {
    format!("{:02}:{:02}", s.hour, s.minute)
}

/// `d MMM` with an unpadded day (`renderer.ts:312`).
pub fn format_date(s: &ClockSnapshot) -> String {
    format!("{} {}", s.day, indonesian_short_month(s.month))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(month: u32, day: u32, hour: u32, minute: u32) -> ClockSnapshot {
        ClockSnapshot { year: 2026, month, day, hour, minute }
    }

    #[test]
    fn clock_pads_both_fields() {
        assert_eq!(format_clock(&snap(11, 21, 9, 41)), "09:41");
        assert_eq!(format_clock(&snap(11, 21, 23, 59)), "23:59");
        assert_eq!(format_clock(&snap(11, 21, 0, 5)), "00:05");
    }

    #[test]
    fn date_is_unpadded_day_plus_indonesian_short_month() {
        assert_eq!(format_date(&snap(11, 21, 9, 41)), "21 Nov");
        assert_eq!(format_date(&snap(5, 5, 0, 5)), "5 Mei");
        assert_eq!(format_date(&snap(8, 17, 23, 59)), "17 Agu");
        assert_eq!(format_date(&snap(10, 1, 12, 0)), "1 Okt");
    }

    #[test]
    fn all_twelve_months_follow_cldr_id() {
        let expected = [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ];
        for (i, name) in expected.iter().enumerate() {
            assert_eq!(indonesian_short_month(i as u32 + 1), *name);
        }
    }
}
