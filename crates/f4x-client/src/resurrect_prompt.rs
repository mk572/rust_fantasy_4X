//! Resurrection: the dead hero to raise is chosen from a list before the spell is cast
//! (`Cast_Resurrection`), like a rival's global enchantment is for Disjunction.

use crate::city_pick::Step;
use crate::input::Input;
use crate::text::Args;
use f4x_core::player::PlayerId;
use f4x_core::world::Command;

use crate::modal::{keep, Modal};
use crate::view::{App, Screen};
use f4x_core::rules::exec::Target;
use f4x_def::rules::SpellId;

pub(crate) struct Resurrect {
    spell: SpellId,
    resolve: bool,
    row: usize,
}

fn raise_command(
    player: PlayerId,
    spell: SpellId,
    resolve: bool,
    hero: usize,
    circle: Option<f4x_core::map::Position>,
) -> Command {
    let target = match circle {
        Some(at) => Target::HeroAt(hero, at),
        None => Target::Hero(hero),
    };
    if resolve {
        Command::ResolveCast { player, target }
    } else {
        Command::CastSpell {
            extra: 0,
            player,
            spell,
            target: Some(target),
        }
    }
}

impl Modal for Resurrect {
    fn kind(&self) -> &'static str {
        "resurrect"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.resurrect_prompt_frame(*self, input))
    }
}

impl App {
    pub(crate) fn open_resurrect(&mut self, spell: SpellId, resolve: bool) {
        self.screen = Screen::Map;
        if self.game.units().raisable_heroes(self.me).is_empty() {
            self.log.push(self.text("spell.no_dead"));
        } else {
            self.modals.open(Resurrect {
                spell,
                resolve,
                row: 0,
            });
        }
    }

    pub(crate) fn resurrect_prompt_frame(
        &mut self,
        resurrect: Resurrect,
        input: &Input,
    ) -> Option<Resurrect> {
        let Resurrect {
            spell,
            resolve,
            row,
        } = resurrect;
        let dead = self.game.units().raisable_heroes(self.me);
        let lines: Vec<String> = dead
            .iter()
            .map(|&kind| self.game.units().hero_type_name(kind).unwrap_or_default())
            .collect();
        let name_term = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        let prompt = self.text_with("spell.choose_dead", &Args::new().term("spell", name_term));
        let (pick, verdict) = self.pick_list(&prompt, &lines, row, input);
        let mut left = None;
        match verdict {
            Step::Cancel => self.log.push(self.text("log.cast_cancelled")),
            Step::Pick if self.game.has_several_circles(self.me) => {
                let (hero, cities) = (dead[pick], self.circle_cities());
                let prompt = self.text("offer.choose_circle");
                self.pick_city(prompt, cities, move |app, city| {
                    match city.and_then(|c| app.circle_position(c)) {
                        Some(at) => {
                            let events = app.game.apply(
                                app.me,
                                raise_command(app.me, spell, resolve, hero, Some(at)),
                            );
                            app.note(events);
                        }
                        None => app.log.push(app.text("log.cast_cancelled")),
                    }
                });
            }
            Step::Pick => {
                let command = raise_command(self.me, spell, resolve, dead[pick], None);
                let events = self.game.apply(self.me, command);
                self.note(events);
            }
            Step::Stay => {
                left = Some(Resurrect {
                    spell,
                    resolve,
                    row: pick,
                });
            }
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    #[test]
    fn the_command_answers_a_waiting_cast_or_starts_one() -> TestResult {
        let app = App::for_test();
        let spell = app
            .game
            .content()
            .rules
            .spells
            .id_numbered(132 /* resurrection */)
            .ok_or("resurrection is not in the content")?;
        assert!(matches!(
            raise_command(PlayerId(1), spell, true, 7, None),
            Command::ResolveCast {
                target: Target::Hero(7),
                ..
            }
        ));
        assert!(matches!(
            raise_command(PlayerId(1), spell, false, 7, None),
            Command::CastSpell {
                extra: 0,
                target: Some(Target::Hero(7)),
                ..
            }
        ));
        Ok(())
    }
}
