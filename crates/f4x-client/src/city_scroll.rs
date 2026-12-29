//! The scroll of a city spell (`Cast_Spell_City_Enchantment_Animation_1`, `Spells137.c`): the
//! city's cityscape in a framed window, "<size> of <city>" above it and "You cast <spell>" (or
//! "<wizard> casts <spell>") below it, with its own piece of music or the realm's good or bad one.

use crate::audio::Track;
use crate::font::{rgb, Effect, Style};
use crate::frame::Layout;
use crate::gfx::get_time;
use crate::input::Input;
use crate::modal::{keep, kind, Modal};
use crate::preferences::Pref;
use crate::spell_art::Show;
use crate::text::Args;
use crate::view::{App, HUMAN};
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_def::rules::{Realm, SpellId, SpellTarget};
use macroquad::prelude::*;

const FRAME: (f32, f32) = (53.0, 38.0);
const CITYSCAPE: (f32, f32) = (58.0, 65.0);
const STAGE: f64 = 0.11;
const STAGES_ANIMATED: usize = 40;
const STAGES_PLAIN: usize = 12;
const GOOD_MUSIC: &[u16] = &[0, 1, 2, 3, 4, 5];
const BAD_OFFSET: u16 = 6;

#[derive(Debug, Clone)]
pub(crate) struct CityScroll {
    player: PlayerId,
    spell: SpellId,
    city: hecs::Entity,
    music: Track,
    shakes: bool,
    appears: Option<crate::cityscape::Cell>,
    started: Option<f64>,
}

const APPEAR_AFTER: usize = 8;

impl Modal for CityScroll {
    fn kind(&self) -> &'static str {
        kind::CITY_SCROLL
    }
    fn music(&self) -> Option<Track> {
        Some(self.music)
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.city_scroll_frame(*self, input))
    }
}

fn realm_slot(realm: Option<Realm>) -> usize {
    match realm {
        Some(Realm::Chaos) => 1,
        Some(Realm::Death) => 2,
        Some(Realm::Life) => 3,
        Some(Realm::Nature) => 4,
        Some(Realm::Sorcery) => 5,
        _ => 0,
    }
}

impl App {
    fn appearing_building(&self, spell: u16) -> Option<crate::cityscape::Cell> {
        use crate::cityscape::Cell;
        self.art
            .spells()
            .city
            .iter()
            .filter(|c| c.spell == spell)
            .find_map(|c| match c.show {
                Show::SummoningCircle(entry) => Some(Cell::Circle(entry)),
                Show::Fortress(entry) => Some(Cell::Fortress(entry)),
                Show::Building { entry, .. } => Some(Cell::Magic(entry)),
                Show::Picture { .. } => Some(Cell::Spell(c.spell)),
                _ => None,
            })
    }

    pub(crate) fn announce_city_spell(&mut self, player: PlayerId, spell: SpellId, at: Position) {
        if !self.prefs.get(Pref::CitySpellEvents) {
            return;
        }
        let Some(city) = self.game.economy().city_at(at) else {
            return;
        };
        let own = self.game.economy().city_owner(city) == Some(HUMAN);
        if player != HUMAN && !own && !self.rival_spell_seen(player, Some(at), false) {
            return;
        }
        if let Some(scroll) = self.city_scroll_for(player, spell, city, None) {
            self.modals.enqueue(scroll);
        }
    }

    fn city_scroll_for(
        &self,
        player: PlayerId,
        spell: SpellId,
        city: hecs::Entity,
        started: Option<f64>,
    ) -> Option<CityScroll> {
        let def = self.game.content().rules.spells.get(spell);
        if !matches!(def.target, SpellTarget::OwnCity | SpellTarget::EnemyCity) {
            return None;
        }
        let bad = if def.target == SpellTarget::EnemyCity {
            BAD_OFFSET
        } else {
            0
        };
        Some(CityScroll {
            player,
            spell,
            city,
            music: match self.audio.table.global_music.get(&def.num) {
                Some(file) => Track::piece_file(file),
                None => Track::piece(GOOD_MUSIC[realm_slot(Some(def.realm))] + bad),
            },
            shakes: f4x_core::spell::wizard::CityStrike::Earthquake.is_in(def),
            appears: self.appearing_building(def.num),
            started,
        })
    }

    pub fn open_test_city_scroll(&mut self, id: u16, by: u8, seconds: f64) {
        let Some(spell) = self.game.content().rules.spells.id_numbered(id) else {
            eprintln!("unknown spell {id}");
            return;
        };
        let Some(city) = self.game.economy().cities().first().map(|c| c.0) else {
            return;
        };
        match self.city_scroll_for(PlayerId(by), spell, city, Some(get_time() - seconds)) {
            Some(scroll) => self.modals.enqueue(scroll),
            None => eprintln!("{id} is not a city spell"),
        }
    }

    pub(crate) fn city_scroll_frame(
        &mut self,
        mut scroll: CityScroll,
        input: &Input,
    ) -> Option<CityScroll> {
        let animated = self.prefs.get(Pref::SpellAnimations);
        let started = *scroll.started.get_or_insert_with(get_time);
        let stage = ((get_time() - started) / STAGE) as usize;
        let stages = if animated {
            STAGES_ANIMATED
        } else {
            STAGES_PLAIN
        };
        if stage >= stages || input.dismisses() {
            return None;
        }
        let mut lay = Layout::new();
        if scroll.shakes && animated && stage < 30 {
            let reach = (35 - stage) as f32 / 5.0;
            let wobble = |n: f32| ((get_time() as f32 * 97.0 + n).sin() * reach).round();
            lay.origin += vec2(wobble(0.0), wobble(2.0)) * lay.scale;
        }
        if let Some(idx) = scroll.appears.take().filter(|_| animated) {
            self.build_in = Some(crate::built_popup::BuildIn {
                city: scroll.city,
                idx,
                started: Some(started + APPEAR_AFTER as f64 * STAGE),
            });
        }
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (x, y) = FRAME;
        self.draw_pic(&lay, "spellscr", 73, 0, x, y);
        let size = self.city_size_term(scroll.city);
        let name = self.city_name(scroll.city);
        let title = self.text_with(
            "spell.city_scroll_title",
            &Args::new().term("size", size).text("city", name),
        );
        self.draw_styled(
            view,
            &Style::set(5, 0)
                .effect(Effect::Outline)
                .edge(rgb(0, 0, 0))
                .center(),
            &title,
            160.0,
            44.0,
        );
        let spell_name_term = self.names.spell_term(scroll.spell.num());
        let line = if scroll.player == HUMAN {
            self.text_with(
                "spell.you_cast",
                &Args::new().term("spell", spell_name_term),
            )
        } else {
            let args = self
                .wizard_arg(Args::new(), "wizard", scroll.player)
                .term("spell", spell_name_term);
            self.text_with("spell.rival_casts", &args)
        };
        self.draw_styled(view, &Style::outlined(4).center(), &line, 160.0, 164.0);
        self.clipped((CITYSCAPE.0, CITYSCAPE.1, 205.0, 96.0), |app| {
            let city_lay = crate::city_screen::Layout {
                ox: lay.origin.x,
                oy: lay.origin.y,
                scale: lay.scale,
            };
            app.draw_city_buildings_at(scroll.city, city_lay, CITYSCAPE.0, CITYSCAPE.1, input);
        });
        Some(scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_spell_with_a_piece_of_its_own_plays_that_one() {
        let mut app = App::for_test();
        let city = app.game.economy().cities()[0].0;
        let num = 25 /* earthquake */;
        let spell = app.game.content().rules.spells.id_numbered(num);
        let spell = spell.expect("spell");
        let table = &mut app.audio.table.global_music;
        table.insert(num, "own/piece".into());
        let scroll = app.city_scroll_for(HUMAN, spell, city, None);
        assert_eq!(
            scroll.expect("a city spell").music,
            Track::piece_file("own/piece")
        );
    }

    #[test]
    fn a_curse_on_an_enemy_city_gets_the_bad_tune_of_its_realm() {
        let app = App::for_test();
        let city = app
            .game
            .economy()
            .cities()
            .first()
            .map(|c| c.0)
            .expect("the new game has a city");
        let spells = &app.game.content().rules.spells;
        let scroll = |id: u16| {
            app.city_scroll_for(HUMAN, spells.id_numbered(id).expect("spell"), city, None)
        };
        let good = scroll(11 /* natures_eye */).expect("a city spell");
        let realm = spells
            .get(spells.id_numbered(11 /* natures_eye */).expect("spell"))
            .realm;
        assert_eq!(
            good.music,
            Track::piece(GOOD_MUSIC[realm_slot(Some(realm))])
        );
        assert!(
            scroll(6 /* stone_skin */).is_none(),
            "a unit spell has no scroll"
        );
        let curse = scroll(25 /* earthquake */).expect("a city spell");
        assert!(curse.shakes);
        assert_eq!(good.appears, None);
        let gate = scroll(36 /* earth_gate */).expect("a city spell");
        assert!(matches!(
            gate.appears,
            Some(crate::cityscape::Cell::Magic(_))
        ));
        assert!(curse.music.entry >= BAD_OFFSET);
    }
}
