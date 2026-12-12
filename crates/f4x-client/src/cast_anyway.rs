//! The question before a spell is cast that would do nothing: the target has its effect already.
//! The game refuses such a cast (`MagicError::is_pointless`); the player may go on anyway, which
//! sends the same command wrapped in `Command::Anyway`. The AI never does.

use crate::frame::Layout;
use crate::input::Input;
use crate::modal::{keep, kind, Modal};
use crate::spellbook::Targeting;
use crate::text::Args;
use crate::view::{App, HUMAN};
use f4x_core::world::{Command, Event, Rejection};

/// The spell cast on a target that has its effect: the command waits for the answer.
pub(crate) struct CastAnyway {
    command: Command,
    spell_name: f4x_lang::text::Term,
    /// The targeting to go back to when the answer is No.
    again: Option<Targeting>,
}

impl Modal for CastAnyway {
    fn kind(&self) -> &'static str {
        kind::CAST_ANYWAY
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let text = app.text_with(
            "spell.cast_anyway",
            &Args::new().term("spell", self.spell_name.clone()),
        );
        let answer = app.confirmation_box(&Layout::new(), &text, input);
        match answer {
            Some(true) => {
                let events = app
                    .game
                    .apply(HUMAN, Command::Anyway(Box::new(self.command)));
                app.note(events);
                None
            }
            Some(false) => {
                app.targeting = self.again;
                None
            }
            None => keep(Some(*self)),
        }
    }
}

impl App {
    /// Whether the events refuse a cast only because it would do nothing.
    pub(crate) fn refused_as_pointless(events: &[Event]) -> bool {
        events
            .iter()
            .any(|e| matches!(e, Event::Rejected(Rejection::Magic(why)) if why.is_pointless()))
    }

    /// Ask whether to cast anyway; `again` is the targeting to resume on No.
    pub(crate) fn ask_cast_anyway(
        &mut self,
        command: Command,
        spell: f4x_def::rules::SpellId,
        again: Option<Targeting>,
    ) {
        let spell_name = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        self.modals.open(CastAnyway {
            command,
            spell_name,
            again,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    use macroquad::prelude::KeyCode;

    #[test]
    fn only_a_pointless_cast_is_offered_to_go_on() {
        assert!(!App::refused_as_pointless(&[]));
        assert!(!App::refused_as_pointless(&[Event::Rejected(
            Rejection::GameOver
        )]));
        assert!(!App::refused_as_pointless(&[Event::Rejected(
            Rejection::NotYourTurn
        )]));
    }

    fn asked() -> App {
        let mut app = App::for_test();
        let spell = app.game.content().rules.spells.defs()[0].num;
        let id = app
            .game
            .content()
            .rules
            .spells
            .id_numbered(spell)
            .expect("a spell");
        app.ask_cast_anyway(Command::BalanceFarmers { player: HUMAN }, id, None);
        app
    }

    #[test]
    fn the_question_waits_for_an_answer_and_no_leaves_the_game_alone() {
        let mut app = asked();
        assert!(app.modals.has(kind::CAST_ANYWAY));
        app.frame(&Input::default());
        assert!(app.modals.has(kind::CAST_ANYWAY), "no answer, no change");
        let revision = app.game.revision();
        app.frame(&Input::key(KeyCode::N));
        assert!(!app.modals.has(kind::CAST_ANYWAY));
        assert_eq!(app.game.revision(), revision, "No sends nothing");
        assert!(app.targeting.is_none());
    }

    #[test]
    fn yes_sends_the_command_wrapped_as_anyway_and_closes() {
        let mut app = asked();
        app.frame(&Input::default());
        app.frame(&Input::key(KeyCode::Y));
        assert!(!app.modals.has(kind::CAST_ANYWAY));
    }
}
