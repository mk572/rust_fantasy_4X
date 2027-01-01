//! The animation of a global enchantment being cast, and of a prize from a conquered wizard's books (`WIZ_GlobalSpellAnim`, `OVL_DrawGlobalAnim`,
//! `Spells137.c`): the caster's face in the diplomacy mirror, a swirl clearing the glass, then the
//! face dissolving into the spell's own picture, over the map.

use crate::font::{rgb, Effect, Style};
use crate::gfx::{draw_texture_ex, get_time};
use crate::input::Input;
use crate::spell_art::Role;
use crate::text::Args;
use f4x_core::player::PlayerId;
use f4x_core::rules::Realm;
use f4x_core::wizard::magic::Retort;
use f4x_def::rules::SpellId;
use macroquad::prelude::*;

use crate::audio::Track;
use crate::frame::Layout;
use crate::modal::{keep, kind, Modal};
use crate::preferences::Pref;
use crate::view::App;

const MIRROR: (f32, f32) = (58.0, 28.0);
const STAGE: f64 = 0.11;
const STAGES: usize = 120;

#[derive(Debug, Clone)]
pub(crate) struct GlobalCast {
    player: PlayerId,
    /// What is said over the caster's face, and the name under the picture.
    words: String,
    name: String,
    picture: (String, usize),
    music: Option<Track>,
    started: Option<f64>,
}

impl Modal for GlobalCast {
    fn kind(&self) -> &'static str {
        kind::GLOBAL_CAST
    }
    fn music(&self) -> Option<Track> {
        self.music
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.global_cast_frame(*self, input))
    }
}

impl App {
    pub(crate) fn announce_global_cast(&mut self, player: PlayerId, spell: SpellId) {
        let rival_hidden = player != crate::view::HUMAN && !self.prefs.get(Pref::EnemySpells);
        if rival_hidden || !self.prefs.get(Pref::OverlandSpellEvents) {
            return;
        }
        self.enqueue_global_cast(player, spell, None);
    }

    fn enqueue_global_cast(&mut self, player: PlayerId, spell: SpellId, started: Option<f64>) {
        let num = self.game.content().rules.spells.get(spell).num;
        let Some(picture) = self.art.spell_picture(num, &Role::Global) else {
            return;
        };
        let music = self
            .audio
            .table
            .global_music
            .get(&num)
            .map(|file| Track::piece_file(file));
        let words = if player == crate::view::HUMAN {
            self.text("spell.you_completed")
        } else {
            let args = self.wizard_arg(Args::new(), "wizard", player);
            self.text_with("spell.rival_cast", &args)
        };
        self.modals.enqueue(GlobalCast {
            player,
            words,
            name: self.names.spell(num).to_string(),
            picture,
            music,
            started,
        });
    }

    /// The human player's prize from a wizard's books, where the game has a picture of it.
    pub(crate) fn announce_prize(&mut self, realm: Option<Realm>, retort: Option<Retort>) {
        let (role, name) = match (realm, retort) {
            (Some(realm), _) => {
                let args = Args::new().term("realm", self.names.realm_term(realm));
                (
                    Role::BookWon(self.realm_alias(realm)),
                    self.text_with("spell.book_won", &args),
                )
            }
            (None, Some(retort)) => (Role::RetortWon, self.names.retort(retort.num()).to_string()),
            (None, None) => return,
        };
        let Some(picture) = self.art.shared_picture(&role) else {
            return;
        };
        self.modals.enqueue(GlobalCast {
            player: crate::view::HUMAN,
            words: self.text("spell.prize_won"),
            name,
            picture,
            music: None,
            started: None,
        });
    }

    pub fn open_test_prize(&mut self, kind: &str) {
        let retort = self.game.content().rules.config.renown.book_prize.as_ref();
        let retort = retort.and_then(|p| p.retort);
        match Realm::from_alias(kind) {
            Some(realm) => self.announce_prize(Some(realm), None),
            None => self.announce_prize(None, retort),
        }
    }

    pub fn open_test_global(&mut self, id: u16, by: u8, seconds: f64) {
        let Some(spell) = self.game.content().rules.spells.id_numbered(id) else {
            eprintln!("unknown spell {id}");
            return;
        };
        self.enqueue_global_cast(PlayerId(by), spell, Some(get_time() - seconds));
    }

    pub(crate) fn global_cast_frame(
        &mut self,
        mut cast: GlobalCast,
        input: &Input,
    ) -> Option<GlobalCast> {
        let started = *cast.started.get_or_insert_with(get_time);
        let stage = ((get_time() - started) / STAGE) as usize;
        if stage >= STAGES || input.dismisses() {
            return None;
        }
        let lay = Layout::new();
        let animated = self.prefs.get(Pref::SpellAnimations);
        self.draw_mirror(&lay, &cast, stage, animated);
        Some(cast)
    }

    fn draw_mirror(&mut self, lay: &Layout, cast: &GlobalCast, stage: usize, animated: bool) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (x, y) = MIRROR;
        let slot = self.game.wizard(cast.player).map_or(0, |w| w.portrait());
        let face = self.art.wizard(slot).mirror;
        let (words, name) = (cast.words.clone(), cast.name.clone());
        let line = (x + 62.0, y + 133.0);
        if !animated {
            self.draw_styled(
                view,
                &Style::set(5, 0)
                    .effect(Effect::Outline)
                    .edge(rgb(0, 0, 0))
                    .center(),
                &words,
                line.0,
                line.1,
            );
            self.draw_pic(lay, "backgrnd", 18, 0, x, y);
            self.draw_pic(lay, &cast.picture.0, cast.picture.1, 0, x + 10.0, y + 8.0);
            self.draw_styled(
                view,
                &Style::set(5, 0)
                    .effect(Effect::Outline)
                    .edge(rgb(0, 0, 0))
                    .center(),
                &name,
                line.0,
                line.1 + 20.0,
            );
            return;
        }
        if stage < 34 {
            self.draw_styled(
                view,
                &Style::set(5, 0)
                    .effect(Effect::Outline)
                    .edge(rgb(0, 0, 0))
                    .center(),
                &words,
                line.0,
                line.1,
            );
        }
        let inside = (x + 12.0, y + 12.0);
        if stage < 14 {
            self.draw_pic(lay, &face, 0, 0, inside.0, inside.1);
            let (mask, frame) = if stage < 10 {
                (1, stage)
            } else {
                (2, stage - 10)
            };
            self.draw_masked(lay, "diplomac", 1, mask, frame, inside);
            self.draw_pic(lay, "backgrnd", 18, 0, x, y);
        } else if stage < 20 {
            self.draw_pic(lay, "diplomac", 1, 0, inside.0, inside.1);
            self.draw_pic(lay, &face, 0, 0, inside.0, inside.1);
            self.draw_pic(lay, "backgrnd", 18, 0, x, y);
        } else if stage < 34 {
            self.draw_pic(lay, &cast.picture.0, cast.picture.1, 0, x + 10.0, y + 8.0);
            let frame = if stage < 30 {
                (stage - 20) % 4
            } else {
                stage - 30
            };
            self.draw_masked(lay, &face, 0, 2, frame, inside);
            self.draw_pic(lay, "backgrnd", 18, 0, x, y);
        } else {
            self.draw_pic(lay, "backgrnd", 18, 0, x, y);
            self.draw_pic(lay, &cast.picture.0, cast.picture.1, 0, x + 10.0, y + 8.0);
            self.draw_styled(
                view,
                &Style::set(5, 0)
                    .effect(Effect::Outline)
                    .edge(rgb(0, 0, 0))
                    .center(),
                &name,
                line.0,
                line.1,
            );
        }
    }

    fn draw_masked(
        &mut self,
        lay: &Layout,
        lbx: &str,
        entry: usize,
        mask: u8,
        mask_frame: usize,
        at: (f32, f32),
    ) {
        let Some((mask_lbx, mask_entry)) = self.art.shared_picture(&Role::Mask(mask)) else {
            return;
        };
        let Some(tex) = self
            .art
            .masked_picture(lbx, entry, 0, (&mask_lbx, mask_entry), mask_frame)
            .cloned()
        else {
            return;
        };
        let p = lay.point(at.0, at.1);
        draw_texture_ex(
            &tex,
            p.x,
            p.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::HUMAN;
    use f4x_def::testdir::TestResult;

    fn spell(app: &App) -> Result<SpellId, &'static str> {
        app.game
            .content()
            .rules
            .spells
            .id_numbered(119 /* armageddon */)
            .ok_or("armageddon is not in the content")
    }

    #[test]
    fn the_mirror_shows_a_cast_only_when_the_switches_allow_it() -> TestResult {
        let mut app = App::for_test();
        let spell = spell(&app)?;
        let rival = PlayerId(1);
        app.prefs.set(Pref::OverlandSpellEvents, false);
        app.announce_global_cast(HUMAN, spell);
        assert!(
            !app.modals.has(kind::GLOBAL_CAST),
            "Overland Spell Events off"
        );
        app.prefs.set(Pref::OverlandSpellEvents, true);
        app.prefs.set(Pref::EnemySpells, false);
        app.announce_global_cast(rival, spell);
        assert!(
            !app.modals.has(kind::GLOBAL_CAST),
            "a rival's cast needs Enemy Spells"
        );
        app.announce_global_cast(HUMAN, spell);
        assert!(app.modals.has(kind::GLOBAL_CAST), "your own cast does not");
        Ok(())
    }

    #[test]
    fn a_book_taken_from_a_wizard_has_a_scene_where_there_is_a_picture_of_it() -> TestResult {
        let mut app = App::for_test();
        let retort = app
            .game
            .content()
            .rules
            .retorts
            .iter()
            .next()
            .map(|(id, _)| id);
        for (realm, retort, role) in [
            (
                Some(Realm::Nature),
                None,
                Role::BookWon(Realm::Nature.alias().to_string()),
            ),
            (None, retort, Role::RetortWon),
        ] {
            let pictured = app.art.shared_picture(&role).is_some();
            app.announce_prize(realm, retort);
            assert_eq!(app.modals.has(kind::GLOBAL_CAST), pictured, "{role:?}");
        }
        Ok(())
    }

    #[test]
    fn a_rivals_cast_shows_with_enemy_spells_on() -> TestResult {
        let mut app = App::for_test();
        let spell = spell(&app)?;
        app.prefs.set(Pref::EnemySpells, true);
        app.announce_global_cast(PlayerId(1), spell);
        assert!(app.modals.has(kind::GLOBAL_CAST));
        Ok(())
    }
}
