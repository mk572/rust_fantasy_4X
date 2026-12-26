//! The random events as the player sees them: the box that announces an event, the name of the
//! running world event under the minimap and the plague and boom marks on the city screen.

use crate::event_message::compose;
use crate::font::Style;
use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::spell_art::Role;
use crate::text::{Args, Term};
use f4x_core::world::DispelSite;
use f4x_core::world_event::EventKind;
use f4x_def::rules::Realm;
use macroquad::prelude::*;

use crate::audio::{music, Track};
use crate::frame::Layout;
use crate::modal::{keep, kind, Modal};
use crate::view::{App, HUMAN};

const MASCOT: &[(f32, f32)] = &[
    (-2.0, 2.0),
    (0.0, -20.0),
    (-22.0, -4.0),
    (8.0, -12.0),
    (2.0, -3.0),
];
const TEXT_X: &[f32] = &[70.0, 73.0, 62.0, 68.0, 70.0];
const REALMS: &[Realm] = &[
    Realm::Chaos,
    Realm::Death,
    Realm::Life,
    Realm::Nature,
    Realm::Sorcery,
];
const WIDTH: f32 = 175.0;
const TOP: f32 = 70.0;
pub(crate) const GREEN: usize = 40;
const RED: usize = 43;
const FIZZLE_TOP: f32 = 80.0;

#[derive(Debug, Clone)]
pub(crate) struct SpellNotice {
    text: String,
    strip: usize,
    top: f32,
    picture: Role,
    shift: f32,
    drop: f32,
}

impl SpellNotice {
    pub(crate) fn fizzled(&self) -> bool {
        self.strip == RED
    }
}

pub(crate) struct EventBox(pub(crate) f4x_core::world_event::EventNotice);

fn mascot_of(books: &[i32]) -> usize {
    let mut best = 2;
    for next in [0, 1, 3, 4] {
        if books[best] < books[next] {
            best = next;
        }
    }
    best
}

fn strip_at(realm: usize, widest: f32) -> (f32, f32) {
    let mascot_x = MASCOT[realm].0;
    let x = if mascot_x < 0.0 { 6.0 - mascot_x } else { 6.0 };
    (x, TEXT_X[realm] + x + widest)
}

impl Modal for EventBox {
    fn kind(&self) -> &'static str {
        kind::EVENT
    }
    fn music(&self) -> Option<Track> {
        Some(Track {
            entry: if self.0.kind.is_good() {
                music::EVENT_GOOD
            } else {
                music::EVENT_BAD
            },
            file: None,
            looped: false,
            event: true,
        })
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.event_popup_frame(*self, input))
    }
}

impl Modal for SpellNotice {
    fn kind(&self) -> &'static str {
        kind::SPELL_NOTICE
    }
    fn music(&self) -> Option<Track> {
        self.fizzled().then(|| Track::piece(music::SPELL_FAILURE))
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.spell_notice_frame(*self, input))
    }
}

impl App {
    pub fn open_test_event(&mut self, kind: &str) {
        let Some(kind) = EventKind::from_id(kind) else {
            eprintln!(
                "unknown event {kind}; one of {}",
                EventKind::all()
                    .map(|k| k.id())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            return;
        };
        let (world, rng) = self.game.world_and_rng();
        match world.cheat_event(kind, HUMAN, rng) {
            Ok(events) => {
                self.note(events);
            }
            Err(why) => eprintln!("{why}"),
        }
    }

    fn mascot_realm(&self) -> usize {
        let books: Vec<i32> = REALMS
            .iter()
            .map(|&r| self.game.wizard(HUMAN).map_or(0, |m| m.books_in(r)))
            .collect();
        mascot_of(&books)
    }

    pub(crate) fn event_popup_frame(
        &mut self,
        EventBox(notice): EventBox,
        input: &Input,
    ) -> Option<EventBox> {
        let gift = self.gift_name(&notice);
        let text = compose(&self.event_texts, &self.texts, &self.names, &notice, &gift)?;
        let lay = Layout::new();
        let shown = match notice.kind {
            EventKind::AetherFlux => EventKind::ManaShort,
            EventKind::StrokeOfGenius => EventKind::Disjunction,
            EventKind::MonsterInvasion => EventKind::Rebellion,
            EventKind::RaisingIsland => EventKind::Earthquake,
            kind => kind,
        };
        let number = shown.number() as usize - 1;
        let closed = self.notify2_box(
            &lay,
            TOP,
            GREEN,
            &text,
            |app, lay, x| {
                app.draw_pic(lay, "events", number, 0, x, TOP + 8.0);
            },
            input,
        );
        (!closed).then_some(EventBox(notice))
    }

    pub(crate) fn notify2_box(
        &mut self,
        lay: &Layout,
        top: f32,
        strip: usize,
        text: &str,
        pictures: impl FnOnce(&mut Self, &Layout, f32),
        input: &Input,
    ) -> bool {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let realm = self.mascot_realm();
        let line = self.art.text_height(4) + 2.0;
        let lines = self.bm_wrap(4, text, WIDTH);
        let widest = lines
            .iter()
            .map(|l| self.art.text_width(4, l))
            .fold(0.0f32, f32::max)
            .ceil();
        let (mascot_x, mascot_y) = MASCOT[realm];
        let (x, right) = strip_at(realm, widest);
        self.clipped(
            (0.0, 0.0, x + right + 12.0, crate::resolution::DESIGN_H),
            |app| {
                app.draw_pic(lay, "resource", strip, 0, x, top);
                app.draw_pic(
                    lay,
                    "resource",
                    51 + realm,
                    0,
                    x + mascot_x - 1.0,
                    top + mascot_y,
                );
            },
        );
        let black = lay.rect((right + 2.0, top, 46.0, 56.0));
        draw_rectangle(black.x, black.y, black.w, black.h, BLACK);
        self.draw_pic(lay, "resource", strip + 2, 0, right + 1.0, top);
        pictures(self, lay, right + 7.0);
        let lines: Vec<(f32, String)> = lines.into_iter().map(|l| (0.0, l)).collect();
        self.draw_box_text(view, &lines, x + TEXT_X[realm], top + 8.0, line);
        input.dismisses()
    }

    pub(crate) fn fizzle_text(
        &self,
        caster: f4x_core::player::PlayerId,
        counter: f4x_core::player::PlayerId,
        spell: Term,
        counter_spell: Term,
    ) -> String {
        let args = Args::new()
            .term("spell", spell)
            .term("counter_spell", counter_spell);
        if counter == HUMAN {
            let args = self.wizard_arg(args, "wizard", caster);
            self.text_with("spell.fizzled_by_you", &args)
        } else {
            let args = self.wizard_arg(args, "wizard", counter);
            self.text_with("spell.fizzled_yours", &args)
        }
    }

    pub(crate) fn spell_notice_frame(
        &mut self,
        notice: SpellNotice,
        input: &Input,
    ) -> Option<SpellNotice> {
        let lay = Layout::new();
        let closed = self.notify2_box(
            &lay,
            notice.top,
            notice.strip,
            &notice.text,
            |app, lay, x| {
                app.draw_shared_pic(
                    lay,
                    &notice.picture,
                    0,
                    x + notice.shift,
                    notice.top + notice.drop,
                );
            },
            input,
        );
        (!closed).then_some(notice)
    }

    pub(crate) fn announce_dispelled(
        &mut self,
        spell: f4x_def::rules::SpellId,
        site: DispelSite,
        count: &mut u32,
    ) {
        if let Some(notice) = self.dispelled_notice(spell, site, count) {
            self.modals.enqueue(notice);
        }
    }

    fn dispelled_notice(
        &self,
        spell: f4x_def::rules::SpellId,
        site: DispelSite,
        count: &mut u32,
    ) -> Option<SpellNotice> {
        let text = match *count {
            0..=3 => self.text_with(
                "spell.dispelled",
                &Args::new().text(
                    "spell",
                    self.names
                        .spell(self.game.content().rules.spells.get(spell).num),
                ),
            ),
            4 => self.text(match site {
                DispelSite::Unit | DispelSite::BattleUnit => "spell.dispelled_on_unit_more",
                DispelSite::City => "spell.dispelled_on_city_more",
                DispelSite::Field => "spell.dispelled_on_field_more",
            }),
            _ => return None,
        };
        let base = if matches!(site, DispelSite::BattleUnit | DispelSite::Field) {
            20.0
        } else {
            40.0
        };
        let top = base + 25.0 * *count as f32;
        *count += 1;
        let (picture, shift) = match site {
            DispelSite::Unit | DispelSite::BattleUnit => (Role::DispelledUnit, 4.0),
            DispelSite::City | DispelSite::Field => (Role::DispelledCity, 0.0),
        };
        Some(SpellNotice {
            text,
            strip: GREEN,
            top,
            picture,
            shift,
            drop: 8.0,
        })
    }

    pub(crate) fn announce_conquest_spells(&mut self, spells: &[f4x_def::rules::SpellId]) {
        let notice = self.conquest_notice(spells);
        self.modals.enqueue(notice);
    }

    fn conquest_notice(&self, spells: &[f4x_def::rules::SpellId]) -> SpellNotice {
        let name = |app: &Self, spell| {
            self.names
                .spell_term(app.game.content().rules.spells.get(spell).num)
        };
        let text = match spells {
            [] => self.text("spell.conquest_none"),
            [one] => {
                let args = Args::new().term("first", name(self, *one));
                self.text_with("spell.conquest_one", &args)
            }
            [first, second, ..] => {
                let args = Args::new()
                    .term("first", name(self, *first))
                    .term("second", name(self, *second));
                self.text_with("spell.conquest_two", &args)
            }
        };
        SpellNotice {
            text,
            strip: GREEN,
            top: 40.0,
            picture: Role::Learned,
            shift: 0.0,
            drop: 9.0,
        }
    }

    pub(crate) fn announce_fizzle(
        &mut self,
        caster: f4x_core::player::PlayerId,
        counter: f4x_core::player::PlayerId,
        spell: f4x_def::rules::SpellId,
        counter_spell: Term,
    ) {
        if let Some(notice) = self.fizzle_notice(caster, counter, spell, counter_spell) {
            self.modals.enqueue(notice);
        }
    }

    fn fizzle_notice(
        &self,
        caster: f4x_core::player::PlayerId,
        counter: f4x_core::player::PlayerId,
        spell: f4x_def::rules::SpellId,
        counter_spell: Term,
    ) -> Option<SpellNotice> {
        if caster != HUMAN && counter != HUMAN {
            return None;
        }
        let name = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        let text = self.fizzle_text(caster, counter, name, counter_spell);
        Some(SpellNotice {
            text,
            strip: RED,
            top: FIZZLE_TOP,
            picture: Role::Fizzle,
            shift: -1.0,
            drop: 7.0,
        })
    }

    pub fn open_test_dispelled(&mut self, site: DispelSite) {
        let spells: Vec<_> = self
            .game
            .content()
            .rules
            .spells
            .defs()
            .iter()
            .filter_map(|s| self.game.content().rules.spells.id_numbered(s.num))
            .take(6)
            .collect();
        let mut count = 0;
        for spell in spells {
            self.announce_dispelled(spell, site, &mut count);
        }
    }

    pub fn open_test_fizzle(&mut self) {
        let rival = self
            .game
            .player_ids()
            .into_iter()
            .find(|&id| id != HUMAN && self.game.is_wizard(id));
        if let Some(rival) = rival {
            let text = self.fizzle_text(
                HUMAN,
                rival,
                Term::plain("Fire Bolt"),
                self.spell_term_of("suppress_magic"),
            );
            self.modals.enqueue(SpellNotice {
                text,
                strip: RED,
                top: FIZZLE_TOP,
                picture: Role::Fizzle,
                shift: -1.0,
                drop: 7.0,
            });
        }
    }

    pub(crate) fn hero_died_warning(&mut self, input: &Input) -> bool {
        let text = self.text("hero.items_to_share");
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        self.draw_map();
        self.draw_bars(input);
        let lay = Layout::new();
        self.warning_box(&lay, &text, input)
    }

    pub(crate) fn draw_world_event(&mut self, lay: &Layout) {
        let Some(kind) = self.game.events().world_event() else {
            return;
        };
        let (name, colour, y) = match kind {
            EventKind::ConjunctionSorcery => ("event.conjunction", "event_sorcery", 157.0),
            EventKind::ConjunctionChaos => ("event.conjunction", "event_chaos", 158.0),
            EventKind::ConjunctionNature => ("event.conjunction", "event_nature", 158.0),
            EventKind::BadMoon => ("event.bad_moon", "event_bad_moon", 158.0),
            EventKind::GoodMoon => ("event.good_moon", "event_good_moon", 158.0),
            EventKind::AetherFlux => ("event.aether_flux", "event_mana_short", 158.0),
            _ => ("event.mana_short", "event_mana_short", 158.0),
        };
        let name = self.text(name);
        let colour = self.art.minimap().named(colour, WHITE);
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let black = Color::new(0.0, 0.0, 0.0, 1.0);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
            self.draw_styled(
                view,
                &Style::nearest(0, black).center(),
                &name,
                280.0 + dx,
                y + dy,
            );
        }
        self.draw_styled(view, &Style::nearest(0, colour).center(), &name, 280.0, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    fn spell(app: &App, id: u16) -> Result<f4x_def::rules::SpellId, String> {
        app.game
            .content()
            .rules
            .spells
            .id_numbered(id)
            .ok_or(format!("{id} is not in the content"))
    }

    #[test]
    fn the_mascot_is_the_realm_of_the_most_books_with_life_first_on_a_tie() {
        assert_eq!(mascot_of(&[0, 0, 0, 0, 0]), 2);
        assert_eq!(mascot_of(&[3, 3, 3, 3, 3]), 2);
        assert_eq!(mascot_of(&[4, 1, 3, 0, 0]), 0);
        assert_eq!(mascot_of(&[4, 4, 3, 0, 0]), 0, "chaos before death");
        assert_eq!(mascot_of(&[0, 0, 1, 2, 2]), 3, "nature before sorcery");
        assert_eq!(mascot_of(&[0, 0, 0, 0, 5]), 4);
    }

    #[test]
    fn a_mascot_that_hangs_out_to_the_left_pushes_the_strip_right() {
        let death = 1;
        let chaos = 0;
        assert_eq!(MASCOT[death].0, 0.0);
        assert_eq!(strip_at(death, 100.0), (6.0, TEXT_X[death] + 6.0 + 100.0));
        let life = 2;
        assert_eq!(MASCOT[life].0, -22.0);
        assert_eq!(strip_at(life, 100.0), (28.0, TEXT_X[life] + 28.0 + 100.0));
        assert_eq!(strip_at(chaos, 0.0).0, 6.0 + 2.0);
    }

    #[test]
    fn a_dispel_announces_four_spells_then_that_the_rest_went_too_then_nothing() -> TestResult {
        let app = App::for_test();
        let fire = spell(&app, 82 /* fire_bolt */)?;
        let mut count = 0;
        for n in 0..4 {
            let notice = app
                .dispelled_notice(fire, DispelSite::City, &mut count)
                .ok_or("a dispelled spell is not announced")?;
            assert_eq!(count, n + 1);
            assert_eq!(notice.top, 40.0 + 25.0 * n as f32);
            assert!(notice.text.contains("Fire Bolt"), "{}", notice.text);
        }
        let more = app
            .dispelled_notice(fire, DispelSite::City, &mut count)
            .ok_or("the rest are not announced")?;
        assert_eq!(more.text, app.text("spell.dispelled_on_city_more"));
        assert!(app
            .dispelled_notice(fire, DispelSite::City, &mut count)
            .is_none());
        assert_eq!(count, 5);
        Ok(())
    }

    #[test]
    fn a_dispel_in_a_battle_sits_higher_and_a_unit_picture_sits_right_of_the_citys() -> TestResult {
        let app = App::for_test();
        let fire = spell(&app, 82 /* fire_bolt */)?;
        let top = |site| -> Result<SpellNotice, &'static str> {
            app.dispelled_notice(fire, site, &mut 0).ok_or("no notice")
        };
        assert_eq!(top(DispelSite::Field)?.top, 20.0);
        assert_eq!(top(DispelSite::BattleUnit)?.top, 20.0);
        assert_eq!(top(DispelSite::Unit)?.top, 40.0);
        assert_eq!(top(DispelSite::Unit)?.shift, 4.0);
        assert_eq!(top(DispelSite::City)?.shift, 0.0);
        Ok(())
    }

    #[test]
    fn the_conquest_box_names_none_one_or_two_of_the_spells_taken() -> TestResult {
        let app = App::for_test();
        let (a, b, c) = (
            spell(&app, 82 /* fire_bolt */)?,
            spell(&app, 95 /* fireball */)?,
            spell(&app, 4 /* web */)?,
        );
        assert_eq!(
            app.conquest_notice(&[]).text,
            app.text("spell.conquest_none")
        );
        let one = app.conquest_notice(&[a]).text;
        assert!(
            one.contains("Fire Bolt") && !one.contains("Fireball"),
            "{one}"
        );
        let two = app.conquest_notice(&[a, b, c]).text;
        assert!(
            two.contains("Fire Bolt") && two.contains("Fireball"),
            "{two}"
        );
        assert!(!two.contains("Web"), "only the first two: {two}");
        Ok(())
    }

    #[test]
    fn a_fizzle_is_told_only_when_the_human_is_one_of_the_two() -> TestResult {
        let app = App::for_test();
        let fire = spell(&app, 82 /* fire_bolt */)?;
        let first = app
            .game
            .player_ids()
            .into_iter()
            .find(|&id| id != HUMAN && app.game.is_wizard(id))
            .ok_or("the game has no rival wizard")?;
        let second = f4x_core::player::MONSTERS;
        let by_you = app
            .fizzle_notice(HUMAN, first, fire, app.spell_term_of("suppress_magic"))
            .ok_or("your spell fizzling is not told")?;
        assert!(by_you.fizzled());
        let yours = app
            .fizzle_notice(first, HUMAN, fire, app.spell_term_of("suppress_magic"))
            .ok_or("your counter spell is not told")?;
        assert_ne!(by_you.text, yours.text);
        assert!(app
            .fizzle_notice(first, second, fire, app.spell_term_of("suppress_magic"))
            .is_none());
        Ok(())
    }
}
