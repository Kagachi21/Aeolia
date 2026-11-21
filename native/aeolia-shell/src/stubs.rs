//! Honest Deck and Calls stubs (issue #23, ADR-0002/0004/0005).
//!
//! This is a pure module: it records the exact working-tree inactive copy for
//! provenance and derives the native stub copy from the canonical panel
//! registry. It never reads OS state and never owns canonical state.
//!
//! Working-tree source of truth (content parity, not pixel parity):
//!   * tab strip labels: `src/renderer/index.html:169-174`
//!   * canonical TABS order: `src/renderer/renderer.ts:875-879` (deck/calls at 878)
//!   * all-panels grid labels: `src/renderer/renderer.ts:1260-1299`
//!   * Deck panel: `src/renderer/index.html:457-460`
//!   * Calls panel: `src/renderer/index.html:462-468`
//!   * speaker test tone: `src/renderer/renderer.ts:1458-1472`
//!   * About "not active" note: `src/settings/settings.ts:1048`
//!
//! The native build has no phone bridge, no deck store, no COM audio device
//! list, no call state and no speaker test tone. Both surfaces remain reachable
//! from the tab grid but render only the exact existing native stub copy,
//! `panels::stub_text`. No action on either surface yields a success result.

use crate::panels::{self, PanelId};
use serde::{Deserialize, Serialize};

/// The two honest stubs, in canonical `TABS` order.
pub const STUBS: [PanelId; 2] = [PanelId::Deck, PanelId::Calls];

pub const DECK_SOURCE: &str =
    "src/renderer/index.html:169,457-460; src/renderer/renderer.ts:878; src/settings/settings.ts:1048";
pub const CALLS_SOURCE: &str =
    "src/renderer/index.html:172,462-468; src/renderer/renderer.ts:878,1458-1472";

/// Exact working-tree inactive message for Deck (`index.html:458`).
pub const DECK_WORKING_TREE_COPY: &str =
    "Deck belum dibangun: butuh penghubung ponsel. Tombol di bawah membuka pengaturan perangkat seluler Windows.";
/// Exact working-tree inactive message for Calls (`index.html:467`).
pub const CALLS_WORKING_TREE_COPY: &str =
    "Daftar perangkat memerlukan COM audio; untuk sekarang tombol membuka pengaturan suara Windows.";

pub fn is_stub(id: PanelId) -> bool {
    matches!(id, PanelId::Deck | PanelId::Calls)
}

pub fn source_pointer(id: PanelId) -> &'static str {
    match id {
        PanelId::Deck => DECK_SOURCE,
        PanelId::Calls => CALLS_SOURCE,
        _ => "",
    }
}

pub fn working_tree_copy(id: PanelId) -> &'static str {
    match id {
        PanelId::Deck => DECK_WORKING_TREE_COPY,
        PanelId::Calls => CALLS_WORKING_TREE_COPY,
        _ => "",
    }
}

/// Exact, asserted view of one stub surface. Every field is derived from the
/// canonical panel registry plus the native stub copy, never from live state.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct StubStrings {
    pub token: String,
    pub tab_label: String,
    pub grid_label: String,
    /// Exact native copy the user sees (`<name> - not implemented ...`).
    pub native_copy: String,
    /// Exact working-tree inactive message, recorded as provenance only.
    pub working_tree_copy: String,
    pub source_pointer: String,
    pub native_status: String,
    pub active: bool,
    /// The native surfaces have no action buttons, so this is always zero.
    pub action_count: usize,
}

impl StubStrings {
    pub fn line(&self) -> String {
        format!(
            "stub|{}|tab={}|grid={}|status={}|active={}|copy={}|actions={}|working_tree={}|source={}",
            self.token,
            self.tab_label,
            self.grid_label,
            self.native_status,
            self.active,
            self.native_copy,
            self.action_count,
            self.working_tree_copy,
            self.source_pointer
        )
    }
}

pub fn strings_for(id: PanelId) -> StubStrings {
    StubStrings {
        token: id.token().to_string(),
        tab_label: id.tab_label().to_string(),
        grid_label: id.grid_label().to_string(),
        native_copy: panels::stub_text(id),
        working_tree_copy: working_tree_copy(id).to_string(),
        source_pointer: source_pointer(id).to_string(),
        native_status: id.native_status().to_string(),
        active: false,
        action_count: 0,
    }
}

pub fn strings() -> Vec<StubStrings> {
    STUBS.iter().copied().map(strings_for).collect()
}

/// Ordered fingerprint asserted by the Golden Matrix and self-test. Two exact
/// surface lines plus one honesty line: every fabricated-success category is
/// a structural zero, because these stubs have no backing adapter at all.
pub fn fingerprint() -> Vec<String> {
    let mut lines: Vec<String> = strings().into_iter().map(|s| s.line()).collect();
    lines.push(
        "honesty|active_status=0|contacts=0|decks=0|calls=0|notifications=0|speaker_test_results=0|fabricated_success=0|unknown_actions=rejected"
            .to_string(),
    );
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_stubs_keep_exact_labels_order_and_native_copy() {
        let all = strings();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].token, "deck");
        assert_eq!(all[1].token, "calls");
        assert_eq!(all[0].tab_label, "Deck");
        assert_eq!(all[1].tab_label, "Calls");
        assert_eq!(all[0].grid_label, "Deck");
        assert_eq!(all[1].grid_label, "Calls");
        assert_eq!(all[0].native_copy, "Deck - not implemented in the native build yet.");
        assert_eq!(all[1].native_copy, "Calls - not implemented in the native build yet.");
        assert_eq!(all[0].working_tree_copy, DECK_WORKING_TREE_COPY);
        assert_eq!(all[1].working_tree_copy, CALLS_WORKING_TREE_COPY);
        assert_eq!(panels::TABS[12], PanelId::Deck);
        assert_eq!(panels::TABS[13], PanelId::Calls);
    }

    #[test]
    fn stubs_are_inactive_with_no_actions() {
        for s in strings() {
            assert_eq!(s.native_status, "STUB");
            assert!(!s.active);
            assert_eq!(s.action_count, 0);
            assert!(!s.source_pointer.is_empty());
        }
    }

    #[test]
    fn fingerprint_never_claims_fabricated_success() {
        let lines = fingerprint();
        assert_eq!(lines.len(), 3);
        assert!(lines[2].contains("active_status=0"));
        assert!(lines[2].contains("contacts=0"));
        assert!(lines[2].contains("decks=0"));
        assert!(lines[2].contains("calls=0"));
        assert!(lines[2].contains("notifications=0"));
        assert!(lines[2].contains("speaker_test_results=0"));
        assert!(lines[2].contains("fabricated_success=0"));
    }
}
