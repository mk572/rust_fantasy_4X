//! The modal stack: questions and notices that wait over the screen below until they are answered.

use std::collections::VecDeque;

use crate::audio::Track;
use crate::input::Input;
use crate::view::App;

pub(crate) mod priority {
    pub(crate) const MASTERY: u8 = 20;
}

pub(crate) mod kind {
    pub(crate) const MASTERY: &str = "mastery";
    pub(crate) const UPKEEP: &str = "upkeep";
    pub(crate) const PROPOSAL: &str = "proposal";
    pub(crate) const TRESPASS: &str = "trespass";
    pub(crate) const SITE: &str = "site";
    pub(crate) const LEARNED: &str = "learned";
    pub(crate) const ATTACK: &str = "attack";
    pub(crate) const LEVEL_UP: &str = "level_up";
    pub(crate) const EVENT: &str = "event";
    pub(crate) const GLOBAL_CAST: &str = "global_cast";
    pub(crate) const WRATH_SCENE: &str = "wrath_scene";
    pub(crate) const SUMMON_SCENE: &str = "summon_scene";
    pub(crate) const CITY_SCROLL: &str = "city_scroll";
    pub(crate) const SQUARE_ANIM: &str = "square_anim";
    pub(crate) const PLANE_SHIFT_ANIM: &str = "plane_shift_anim";
    pub(crate) const WIZARD_ANIM: &str = "wizard_anim";
    pub(crate) const SPELL_NOTICE: &str = "spell_notice";
    pub(crate) const OFFER: &str = "offer";
    pub(crate) const BUILT: &str = "built";
    pub(crate) const SELECTION: &str = "selection";
    pub(crate) const VIZIER: &str = "vizier";
    pub(crate) const HELP: &str = "help";
    pub(crate) const COMBAT_RESULT: &str = "combat_result";
    pub(crate) const CHANCELLOR: &str = "chancellor";
    pub(crate) const CAST_ANYWAY: &str = "cast_anyway";
    pub(crate) const SHIP_ASK: &str = "ship_ask";
    pub(crate) const ATTACK_WAR: &str = "attack_war";
    pub(crate) const BREAKDOWN: &str = "breakdown";
}

pub(crate) trait Modal {
    fn kind(&self) -> &'static str;

    fn priority(&self) -> u8 {
        0
    }

    fn blocks_turn(&self) -> bool {
        true
    }

    fn covers_screen(&self) -> bool {
        false
    }

    fn music(&self) -> Option<Track> {
        None
    }

    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>>;
}

pub(crate) fn keep<M: Modal + 'static>(left: Option<M>) -> Option<Box<dyn Modal>> {
    left.map(|m| Box::new(m) as Box<dyn Modal>)
}

#[derive(Default)]
pub(crate) struct ModalStack {
    open: Vec<Box<dyn Modal>>,
    waiting: VecDeque<Box<dyn Modal>>,
}

impl ModalStack {
    pub(crate) fn open(&mut self, modal: impl Modal + 'static) {
        let kind = modal.kind();
        self.open.retain(|m| m.kind() != kind);
        self.open.push(Box::new(modal));
    }

    pub(crate) fn enqueue(&mut self, modal: impl Modal + 'static) {
        let at = self
            .waiting
            .iter()
            .position(|m| m.priority() > modal.priority())
            .unwrap_or(self.waiting.len());
        self.waiting.insert(at, Box::new(modal));
    }

    pub(crate) fn has(&self, kind: &str) -> bool {
        self.open
            .iter()
            .chain(&self.waiting)
            .any(|m| m.kind() == kind)
    }

    pub(crate) fn remove(&mut self, kind: &str) {
        self.open.retain(|m| m.kind() != kind);
        self.waiting.retain(|m| m.kind() != kind);
    }

    pub(crate) fn music(&self) -> Option<Track> {
        self.open
            .iter()
            .rev()
            .chain(&self.waiting)
            .find_map(|m| m.music())
    }

    #[cfg(test)]
    pub(crate) fn kinds(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.open.iter().chain(&self.waiting).map(|m| m.kind())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty() && self.waiting.is_empty()
    }

    pub(crate) fn blocks_turn(&self) -> bool {
        self.open
            .iter()
            .chain(&self.waiting)
            .any(|m| m.blocks_turn())
    }

    pub(crate) fn take_top(&mut self) -> Option<(usize, Box<dyn Modal>)> {
        if self.open.is_empty() {
            let next = self.waiting.pop_front()?;
            self.open.push(next);
        }
        let modal = self.open.pop()?;
        Some((self.open.len(), modal))
    }

    pub(crate) fn restore(&mut self, at: usize, left: Option<Box<dyn Modal>>) {
        if let Some(modal) = left {
            self.open.insert(at.min(self.open.len()), modal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Named(&'static str, u8);

    impl Modal for Named {
        fn kind(&self) -> &'static str {
            self.0
        }
        fn priority(&self) -> u8 {
            self.1
        }
        fn frame(self: Box<Self>, _: &mut App, _: &Input) -> Option<Box<dyn Modal>> {
            None
        }
    }

    fn top_kind(stack: &mut ModalStack) -> Option<&'static str> {
        stack.take_top().map(|(_, m)| m.kind())
    }

    #[test]
    fn a_kind_opened_twice_is_kept_once() {
        let mut stack = ModalStack::default();
        stack.open(Named("resign", 0));
        stack.open(Named("resign", 0));
        assert_eq!(top_kind(&mut stack), Some("resign"));
        assert!(stack.is_empty());
    }

    #[test]
    fn the_newest_opened_modal_is_on_top_and_the_one_below_waits() {
        let mut stack = ModalStack::default();
        stack.open(Named("no_target", 0));
        stack.open(Named("resign", 0));
        let (at, top) = stack.take_top().expect("a modal is open");
        assert_eq!(top.kind(), "resign");
        stack.restore(at, Some(top));
        assert_eq!(top_kind(&mut stack), Some("resign"));
        assert_eq!(top_kind(&mut stack), Some("no_target"));
        assert_eq!(top_kind(&mut stack), None);
    }

    #[test]
    fn a_modal_opened_while_one_runs_ends_up_above_it() {
        let mut stack = ModalStack::default();
        stack.open(Named("resign", 0));
        let (at, running) = stack.take_top().expect("a modal is open");
        stack.open(Named("no_target", 0));
        stack.restore(at, Some(running));
        assert_eq!(top_kind(&mut stack), Some("no_target"));
        assert_eq!(top_kind(&mut stack), Some("resign"));
    }

    #[test]
    fn waiting_notices_run_first_in_first_out_and_a_lower_priority_number_goes_first() {
        let mut stack = ModalStack::default();
        stack.enqueue(Named("event", 5));
        stack.enqueue(Named("site", 3));
        stack.enqueue(Named("event", 5));
        stack.enqueue(Named("level_up", 5));
        let order: Vec<_> = std::iter::from_fn(|| top_kind(&mut stack)).collect();
        assert_eq!(order, ["site", "event", "event", "level_up"]);
    }

    #[test]
    fn an_opened_question_runs_before_the_waiting_notices() {
        let mut stack = ModalStack::default();
        stack.enqueue(Named("event", 5));
        stack.open(Named("no_target", 0));
        assert_eq!(top_kind(&mut stack), Some("no_target"));
        assert_eq!(top_kind(&mut stack), Some("event"));
    }

    #[test]
    fn a_notice_that_does_not_block_the_turn_leaves_it_free() {
        struct Quiet;
        impl Modal for Quiet {
            fn kind(&self) -> &'static str {
                "quiet"
            }
            fn blocks_turn(&self) -> bool {
                false
            }
            fn frame(self: Box<Self>, _: &mut App, _: &Input) -> Option<Box<dyn Modal>> {
                None
            }
        }
        let mut stack = ModalStack::default();
        stack.enqueue(Quiet);
        assert!(!stack.is_empty() && !stack.blocks_turn());
        stack.open(Named("resign", 0));
        assert!(stack.blocks_turn());
    }

    #[test]
    fn a_kind_is_found_open_or_waiting_and_removed_from_both() {
        let mut stack = ModalStack::default();
        assert!(!stack.has("resign"));
        stack.open(Named("resign", 0));
        stack.enqueue(Named("event", 5));
        assert!(stack.has("resign") && stack.has("event") && !stack.has("site"));
        stack.remove("event");
        assert!(!stack.has("event") && stack.has("resign"));
        stack.remove("resign");
        assert!(stack.is_empty() && !stack.has("resign"));
    }

    #[test]
    fn a_plain_modal_has_the_defaults_and_the_stack_reports_no_music() {
        let plain = Named("resign", 0);
        assert!(!plain.covers_screen());
        assert_eq!(plain.music(), None);
        assert_eq!(Named("a", 0).priority(), 0);
        struct Default0;
        impl Modal for Default0 {
            fn kind(&self) -> &'static str {
                "default0"
            }
            fn frame(self: Box<Self>, _: &mut App, _: &Input) -> Option<Box<dyn Modal>> {
                None
            }
        }
        assert_eq!(Default0.priority(), 0);
        let mut stack = ModalStack::default();
        stack.open(Default0);
        assert_eq!(stack.music(), None);
    }

    #[test]
    fn the_music_of_the_modal_on_top_plays_else_the_first_waiting_one() {
        struct Sings(&'static str, Option<Track>);
        impl Modal for Sings {
            fn kind(&self) -> &'static str {
                self.0
            }
            fn music(&self) -> Option<Track> {
                self.1
            }
            fn covers_screen(&self) -> bool {
                true
            }
            fn frame(self: Box<Self>, _: &mut App, _: &Input) -> Option<Box<dyn Modal>> {
                None
            }
        }
        let (a, b) = (Track::looping(1), Track::looping(2));
        let mut stack = ModalStack::default();
        stack.enqueue(Sings("w", Some(b)));
        assert_eq!(stack.music(), Some(b));
        stack.open(Sings("o1", Some(a)));
        stack.open(Sings("o2", None));
        assert_eq!(
            stack.music(),
            Some(a),
            "a quiet modal on top lets the one below play"
        );
        assert!(Sings("x", None).covers_screen());
    }
}
