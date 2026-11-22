//! Bounded, honest OS adapter diagnostics (issue #27).
//!
//! This module is the deliberate opposite of the fixture adapters used by
//! `--matrix` and `--self-test`. Every value printed here comes from a real
//! Win32 call made in this process, or is explicitly marked `observed: false`.
//! Nothing is inferred from a default, a fixture, or a working-tree string.
//!
//! Safety contract:
//!   * DDC/CI is a READ-ONLY `GetMonitorBrightness` query. No brightness write.
//!   * Clean RAM trims ONLY this diagnostic process and is reversible by the
//!     OS paging pages back in. No other process is opened or trimmed.
//!   * Hotkey registration uses a hidden window, one unlikely combo and a
//!     unique id, and is IMMEDIATELY unregistered and destroyed. No key is
//!     sent, so media keys are reported unobserved rather than probed by a
//!     side effect.
//!
//! This is diagnostic evidence only. It never feeds the Golden Matrix, a
//! pixel gate, an installer, or a support claim about a state we did not see.

use serde::Serialize;

/// Stable machine-readable schema for the diagnostic report.
pub const DIAGNOSE_SCHEMA: &str = "aeolia.os-diagnose.v1";

/// One adapter's honest observation. `supported` is `None` whenever no safe
/// observation was possible; `observed: false` is never dressed up as a pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticItem {
    /// Stable adapter key.
    pub adapter: String,
    /// True only when a real OS call was made for this adapter in this run.
    pub observed: bool,
    /// `Some(true/false)` only when observed; `None` when no safe probe exists.
    pub supported: Option<bool>,
    /// Exact failure text. Empty when the observation itself succeeded.
    pub error: String,
    /// What was actually called and returned. Never a guess or a fixture value.
    pub evidence: String,
}

impl DiagnosticItem {
    fn new(adapter: &str) -> Self {
        Self {
            adapter: adapter.to_string(),
            observed: false,
            supported: None,
            error: String::new(),
            evidence: String::new(),
        }
    }

    fn unobserved(adapter: &str, error: &str, evidence: &str) -> Self {
        Self {
            error: error.to_string(),
            evidence: evidence.to_string(),
            ..Self::new(adapter)
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DiagnosticReport {
    pub schema: &'static str,
    /// True when the probe actually ran against Win32 in this process.
    pub observed_on_windows: bool,
    pub items: Vec<DiagnosticItem>,
}

impl DiagnosticReport {
    /// `true` when every adapter was actually observed. Honest `false`
    /// observations still count as observed; unobserved adapters do not.
    pub fn all_observed(&self) -> bool {
        self.items.iter().all(|item| item.observed)
    }
}

/// Bounded hotkey probe. Registers one unlikely combo on a hidden window,
/// unregisters it immediately, then destroys the window.
#[cfg(windows)]
fn probe_hotkey() -> DiagnosticItem {
    const PROBE_ID: i32 = 0x7E0A;
    const PROBE_COMBO: &str = "Ctrl+Alt+Shift+Z";

    let hwnd = match crate::shell::create_window(1, 1, false) {
        Ok(h) => h,
        Err(e) => {
            return DiagnosticItem::unobserved(
                "hotkey-registration",
                &format!("hidden probe window could not be created: {e}"),
                "no RegisterHotKey call was made",
            )
        }
    };
    let registered = crate::controls::register_global_hotkey(hwnd.0 as isize, PROBE_ID, PROBE_COMBO);
    // Reversal is unconditional: a failed registration needs no unregister,
    // but calling it is harmless and proves we never leave state behind.
    crate::controls::unregister_global_hotkey(hwnd.0 as isize, PROBE_ID);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd)
            .map_err(|_| ())
            .ok();
    }
    let mut item = DiagnosticItem::new("hotkey-registration");
    item.observed = true;
    item.supported = Some(registered);
    if !registered {
        item.error = "RegisterHotKey returned false (conflict, reserved combo, or no message loop)"
            .to_string();
    }
    item.evidence = format!(
        "RegisterHotKey(hwnd=0x{:x}, id={PROBE_ID}, combo={PROBE_COMBO}, MOD_NOREPEAT)={registered}; UnregisterHotKey called; hidden window destroyed; no key sent",
        hwnd.0 as usize
    );
    item
}

#[cfg(not(windows))]
fn probe_hotkey() -> DiagnosticItem {
    DiagnosticItem::unobserved(
        "hotkey-registration",
        "hotkey probe is Windows-only",
        "no Win32 call was made",
    )
}

/// Media keys are deliberately NOT probed by sending strokes: doing so would
/// change the user's volume/mute state. The read-only indicators (VK constants
/// and the absence of a query API) are reported honestly as unobserved.
fn probe_media_keys() -> DiagnosticItem {
    DiagnosticItem::unobserved(
        "media-keys",
        "no read-only Win32 media-key capability probe exists; sending VK_VOLUME_* is a side effect and is not performed here",
        &format!(
            "not sent: VK_VOLUME_UP=0x{:02x}, VK_VOLUME_DOWN=0x{:02x}, VK_VOLUME_MUTE=0x{:02x}; controls::send_media_key was NOT called",
            crate::controls::VK_VOLUME_UP,
            crate::controls::VK_VOLUME_DOWN,
            crate::controls::VK_VOLUME_MUTE
        ),
    )
}

/// Read-only DDC/CI brightness query on the primary monitor. No write.
#[cfg(windows)]
fn probe_ddc_ci() -> DiagnosticItem {
    let mut item = DiagnosticItem::new("ddc-ci-brightness");
    item.observed = true;
    match crate::controls::brightness_range_win32() {
        Some((min, current, max)) => {
            item.supported = Some(true);
            item.evidence = format!(
                "GetMonitorBrightness(min={min}, current={current}, max={max}); display_percent={}",
                crate::controls::brightness_percent(current, min, max)
            );
        }
        None => {
            item.supported = Some(false);
            item.error =
                "DDC/CI brightness range was not reported for the primary physical monitor"
                    .to_string();
            item.evidence =
                "brightness_range_win32() returned None; no brightness value was invented; SetMonitorBrightness was NOT called"
                    .to_string();
        }
    }
    item
}

#[cfg(not(windows))]
fn probe_ddc_ci() -> DiagnosticItem {
    DiagnosticItem::unobserved(
        "ddc-ci-brightness",
        "DDC/CI probe is Windows-only",
        "no Win32 call was made",
    )
}

/// Bounded, self-only Clean RAM probe. Reports the real API result plus this
/// process's working set before and after; never a system-wide freed claim.
#[cfg(windows)]
fn probe_clean_ram() -> DiagnosticItem {
    let mut item = DiagnosticItem::new("clean-ram");
    item.observed = true;
    let (ok, before, after) = crate::controls::clean_ram_self_probe();
    item.supported = Some(ok);
    if !ok {
        item.error = "EmptyWorkingSet(current process) returned false".to_string();
    }
    item.evidence = format!(
        "EmptyWorkingSet(GetCurrentProcess())={ok}; self_working_set_mib before={before} after={after}; no other process opened or trimmed"
    );
    item
}

#[cfg(not(windows))]
fn probe_clean_ram() -> DiagnosticItem {
    DiagnosticItem::unobserved(
        "clean-ram",
        "Clean RAM probe is Windows-only",
        "no Win32 call was made",
    )
}

/// Run every bounded probe in a fixed order. Each call is independent: an
/// honest failure in one adapter never masks an observation in another.
pub fn probe_all() -> DiagnosticReport {
    let items = vec![
        probe_hotkey(),
        probe_media_keys(),
        probe_ddc_ci(),
        probe_clean_ram(),
    ];
    DiagnosticReport {
        schema: DIAGNOSE_SCHEMA,
        observed_on_windows: cfg!(windows),
        items,
    }
}

/// Human-readable report. Unobserved adapters print as `unobserved`, never
/// as `supported` or `ok`.
pub fn render_human(report: &DiagnosticReport) -> String {
    let mut lines = Vec::with_capacity(report.items.len() + 2);
    lines.push(format!(
        "[diagnose] schema={} windows={} adapters={}",
        report.schema,
        report.observed_on_windows,
        report.items.len()
    ));
    for item in &report.items {
        let state = match item.supported {
            Some(true) => "supported",
            Some(false) => "unsupported",
            None => "unobserved",
        };
        lines.push(format!(
            "[diagnose] {:<20} observed={} state={} error={} evidence={}",
            item.adapter,
            item.observed,
            state,
            if item.error.is_empty() { "-" } else { &item.error },
            item.evidence
        ));
    }
    lines.join("\n")
}

/// Machine-readable report. Pretty JSON on stdout with no chatter.
pub fn to_json(report: &DiagnosticReport) -> String {
    serde_json::to_string_pretty(report).expect("DiagnosticReport must serialize")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_schema_and_item_shape_are_stable() {
        let item = DiagnosticItem::new("probe");
        assert_eq!(item.adapter, "probe");
        assert!(!item.observed);
        assert_eq!(item.supported, None);
        assert!(item.error.is_empty());
        assert!(item.evidence.is_empty());

        let report = DiagnosticReport {
            schema: DIAGNOSE_SCHEMA,
            observed_on_windows: false,
            items: vec![item],
        };
        assert!(!report.all_observed());
        let json = to_json(&report);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["items"][0]["observed"], serde_json::Value::Bool(false));
        assert!(parsed["items"][0]["supported"].is_null());
        assert!(parsed["items"][0]["evidence"].is_string());
    }

    #[test]
    fn media_keys_are_honestly_unobserved_with_no_keystroke() {
        let item = probe_media_keys();
        assert!(!item.observed);
        assert_eq!(item.supported, None);
        assert!(item.evidence.contains("NOT called"));
    }
}
