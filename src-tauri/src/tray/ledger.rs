//! What each tray icon should currently show. Drawing happens outside the controller lock, so
//! this is what tells whether a finished drawing is still wanted and whether anything changed.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Slot {
    Primary,
    #[cfg(target_os = "linux")]
    Extra(String),
    #[cfg(target_os = "linux")]
    Monitor(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// The picture changed and has to be drawn again.
    Draw,
    /// Only the tooltip changed.
    Tooltip,
    Nothing,
}

#[derive(Default)]
pub(super) struct Ledger {
    wanted: HashMap<Slot, (u64, String)>,
}

impl Ledger {
    pub(super) fn request(&mut self, slot: &Slot, image: u64, tooltip: &str) -> Change {
        let change = match self.wanted.get(slot) {
            Some((wanted, text)) if *wanted == image && text == tooltip => return Change::Nothing,
            Some((wanted, _)) if *wanted == image => Change::Tooltip,
            _ => Change::Draw,
        };
        self.wanted
            .insert(slot.clone(), (image, tooltip.to_owned()));
        change
    }

    /// The latest tooltip of `slot`, only while `image` is still the picture wanted there.
    pub(super) fn current(&self, slot: &Slot, image: u64) -> Option<&str> {
        self.wanted
            .get(slot)
            .filter(|(wanted, _)| *wanted == image)
            .map(|(_, tooltip)| tooltip.as_str())
    }

    pub(super) fn forget(&mut self, slot: &Slot) {
        self.wanted.remove(slot);
    }
}

/// Identity of a picture, from the inputs that change its pixels.
pub(super) fn image_key<T: std::fmt::Debug>(inputs: &T) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{inputs:?}").hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_to_draw_only_when_the_picture_changes() {
        let mut ledger = Ledger::default();
        assert_eq!(ledger.request(&Slot::Primary, 1, "a"), Change::Draw);
        assert_eq!(ledger.request(&Slot::Primary, 1, "a"), Change::Nothing);
        assert_eq!(ledger.request(&Slot::Primary, 1, "b"), Change::Tooltip);
        assert_eq!(ledger.request(&Slot::Primary, 2, "b"), Change::Draw);
    }

    #[test]
    fn a_superseded_or_removed_drawing_is_not_published() {
        let mut ledger = Ledger::default();
        ledger.request(&Slot::Primary, 1, "a");
        ledger.request(&Slot::Primary, 1, "newer");
        assert_eq!(ledger.current(&Slot::Primary, 1), Some("newer"));
        ledger.request(&Slot::Primary, 2, "newer");
        assert_eq!(ledger.current(&Slot::Primary, 1), None);
        ledger.forget(&Slot::Primary);
        assert_eq!(ledger.current(&Slot::Primary, 2), None);
        assert_eq!(ledger.request(&Slot::Primary, 2, "newer"), Change::Draw);
    }
}
