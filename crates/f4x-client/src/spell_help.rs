//! The spell help (task 595): a right-click on a spell in a book opens a scroll (the help
//! pop-up's) with its name and picture, what the wizard can know about it
//! (`World::spell_facts`) and the text of its help topic.

use crate::gfx::draw_texture_ex;
use crate::spell_art::Role;
use f4x_core::spell::facts::{SpellAimedAt, SpellFacts, SpellKind, SpellLearn};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{Rarity, SpellId, SpellTarget, UnitKind};
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::text::Args;
use crate::view::{App, HUMAN};

/// The box of the picture on the scroll, in the original's pixels.
pub(crate) const FIGURE: (f32, f32) = (48.0, 48.0);
/// Frames of a spell's animation shown each second.
const FRAMES_PER_SECOND: f64 = 8.0;

/// A spell listed on a screen, under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SpellHit {
    pub spell: SpellId,
    /// Its place on the screen: left, top, width, height.
    pub area: (f32, f32, f32, f32),
    /// What it costs the caster of the combat book here and now.
    pub cost_here: Option<i32>,
}

/// The picture that stands for a spell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpellPicture {
    /// The creature it summons.
    Unit { row: usize },
    /// A picture of the spell itself or of its realm; its frames play in turn.
    Frames { lbx: String, entry: usize },
}

fn rarity_key(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Common => "picks.common",
        Rarity::Uncommon => "picks.uncommon",
        Rarity::Rare => "picks.rare",
        Rarity::VeryRare => "picks.very_rare",
    }
}

fn unit_kind_key(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Normal => "spellhelp.kind_normal",
        UnitKind::Hero => "spellhelp.kind_hero",
        UnitKind::Summoned => "spellhelp.kind_summoned",
        UnitKind::Construct => "spellhelp.kind_construct",
        UnitKind::Ship => "spellhelp.kind_ship",
        UnitKind::Undead => "spellhelp.kind_undead",
    }
}

fn kind_key(kind: SpellKind) -> &'static str {
    match kind {
        SpellKind::Battle => "spellhelp.kind_battle",
        SpellKind::Overland => "spellhelp.kind_overland",
        SpellKind::OverlandAndBattle => "spellhelp.kind_both",
        SpellKind::Enchantment => "spellhelp.kind_enchantment",
        SpellKind::Summon => "spellhelp.kind_summon",
    }
}

fn target_key(aimed_at: SpellAimedAt) -> &'static str {
    let SpellAimedAt::Target(target) = aimed_at else {
        return "spellhelp.target_circle";
    };
    match target {
        SpellTarget::None => "spellhelp.target_none",
        SpellTarget::OwnUnit => "spellhelp.target_own_unit",
        SpellTarget::EnemyUnit => "spellhelp.target_enemy_unit",
        SpellTarget::AnyUnit => "spellhelp.target_any_unit",
        SpellTarget::OwnCity => "spellhelp.target_own_city",
        SpellTarget::EnemyCity => "spellhelp.target_enemy_city",
        SpellTarget::Tile => "spellhelp.target_tile",
        SpellTarget::Battlefield => "spellhelp.target_battlefield",
        SpellTarget::Wizard => "spellhelp.target_wizard",
        SpellTarget::EnemyWizard => "spellhelp.target_enemy_wizard",
        SpellTarget::GlobalEnchantment => "spellhelp.target_global",
    }
}

impl App {
    /// The lines of facts on the spell's scroll, one paragraph each.
    pub(crate) fn spell_fact_lines(&self, spell: SpellId, cost_here: Option<i32>) -> Vec<String> {
        let Some(facts) = self.game.spell_facts(HUMAN, spell) else {
            return Vec::new();
        };
        let def = self.game.content().rules.spells.get(spell);
        let realm = self.names.realm_term(facts.realm);
        let realm_args = Args::new().term("realm", realm);
        let rarity = self.text(rarity_key(facts.rarity));
        let mut lines = vec![
            self.text_with(
                "spellhelp.realm",
                &realm_args.clone().text("rarity", rarity),
            ),
            self.text(kind_key(facts.kind)),
        ];
        let mut target = self.text(target_key(facts.aimed_at));
        if !def.unit_only.is_empty() {
            let kinds = def
                .unit_only
                .iter()
                .map(|&k| self.text(unit_kind_key(k)))
                .collect::<Vec<_>>();
            target = self.text_with(
                "spellhelp.only_kinds",
                &Args::new().text("target", target).list("kinds", kinds),
            );
        }
        if !def.only_against.is_empty() {
            let realms = def
                .only_against
                .iter()
                .map(|&r| self.names.realm(r).to_string())
                .collect::<Vec<_>>();
            target = self.text_with(
                "spellhelp.only_against",
                &Args::new().text("target", target).list("realms", realms),
            );
        }
        lines.push(self.text_with("spellhelp.target", &Args::new().text("target", target)));
        lines.extend(self.spell_cost_lines(&facts, cost_here));
        let amount = |n: HalfInt| Args::new().text("n", self.texts.half_amount(n));
        if let Some(upkeep) = facts.upkeep {
            lines.push(self.text_with("spellhelp.upkeep", &amount(upkeep)));
        }
        if let Some(upkeep) = facts.creature_upkeep {
            lines.push(self.text_with("spellhelp.upkeep_creature", &amount(upkeep)));
        }
        lines.push(self.text_with(
            "spellhelp.research_cost",
            &Args::new().count("n", facts.research_cost),
        ));
        lines.push(match facts.learn {
            SpellLearn::Known => self.text("spellhelp.known"),
            SpellLearn::Research => self.text("spellhelp.learn_research"),
            SpellLearn::FindOnly => self.text("spellhelp.learn_find"),
            SpellLearn::NoBooks => self.text_with("spellhelp.learn_no_books", &realm_args),
            SpellLearn::TooFewBooks => self.text_with("spellhelp.learn_few_books", &realm_args),
            SpellLearn::Mastery => self.text("spellhelp.learn_last"),
            SpellLearn::NotInGame => self.text("spellhelp.learn_not_in_game"),
        });
        lines
    }

    /// What casting costs: one line, or one with both prices when the map and battle differ, and
    /// the combat book's price when it is another.
    fn spell_cost_lines(&self, facts: &SpellFacts, cost_here: Option<i32>) -> Vec<String> {
        let mut lines = Vec::new();
        if facts.priced_by_item {
            lines.push(self.text("spellhelp.cost_by_item"));
        }
        match (facts.overland_cost, facts.battle_cost) {
            (Some(map), Some(battle)) if map != battle => lines.push(self.text_with(
                "spellhelp.cost_both",
                &Args::new().count("map", map).count("battle", battle),
            )),
            (map, battle) => {
                if let Some(cost) = map.or(battle) {
                    lines.push(self.text_with("spellhelp.cost", &Args::new().count("n", cost)));
                }
            }
        }
        if let Some(here) = cost_here.filter(|&c| c > 0 && Some(c) != facts.battle_cost) {
            lines.push(self.text_with("spellhelp.cost_here", &Args::new().count("n", here)));
        }
        lines
    }

    /// The picture of a spell: the creature it summons, else its own, else its realm's.
    pub(crate) fn spell_figure(&self, spell: SpellId) -> Option<SpellPicture> {
        let rules = &self.game.content().rules;
        let def = rules.spells.get(spell);
        let creature = def.effects.iter().find_map(|r| match r.effect {
            Effect::Summon { unit, .. } => self.art.unit_row(rules.units.get(unit).num),
            _ => None,
        });
        if let Some(row) = creature {
            return Some(SpellPicture::Unit { row });
        }
        self.art
            .spell_picture(def.num, &Role::Global)
            .or_else(|| self.art.spell_picture(def.num, &Role::Cast))
            .or_else(|| {
                let realm = self.realm_alias(def.realm);
                self.art.shared_picture(&Role::Realm(realm))
            })
            .map(|(lbx, entry)| SpellPicture::Frames { lbx, entry })
    }

    /// Draw `picture` in the box at `(x, y)` of the scroll, `age` seconds after it opened. Nothing
    /// is drawn without the art.
    pub(crate) fn draw_spell_figure(
        &mut self,
        lay: &Layout,
        picture: &SpellPicture,
        (x, y): (f32, f32),
        age: f64,
    ) {
        let (texture, most) = match picture {
            SpellPicture::Unit { row } => {
                let banner = self
                    .banner_index(HUMAN.0)
                    .min(f4x_core::player::NEUTRAL_BANNER);
                // A unit's picture is small: it may be shown twice its size.
                (self.art.unit_picture(*row, banner).cloned(), 2.0)
            }
            SpellPicture::Frames { lbx, entry } => {
                let frames = self.art.frames(lbx, *entry).max(1);
                let frame = (age * FRAMES_PER_SECOND) as usize % frames;
                (self.art_picture(lbx, *entry, frame), 1.0)
            }
        };
        let Some(texture) = texture else {
            return;
        };
        let size = crate::resolution::logical_size(&texture);
        let size = size * (FIGURE.0 / size.x).min(FIGURE.1 / size.y).min(most);
        let at = lay.point(x + (FIGURE.0 - size.x) / 2.0, y + (FIGURE.1 - size.y) / 2.0);
        draw_texture_ex(
            &texture,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size * lay.scale),
                ..Default::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every spell of the shipped content has its facts in words: no key is left unwritten.
    #[test]
    fn every_spell_has_a_scroll_of_written_facts() {
        let app = App::for_test();
        for (id, def) in app.game.content().rules.spells.iter() {
            let facts = app.game.spell_facts(HUMAN, id).expect("a wizard");
            let lines = app.spell_fact_lines(id, None);
            let upkeeps =
                usize::from(facts.upkeep.is_some()) + usize::from(facts.creature_upkeep.is_some());
            assert_eq!(lines.len(), 6 + upkeeps, "{}: {lines:?}", def.id);
            for line in &lines {
                assert!(
                    !line.contains('{') && !line.contains("spellhelp.") && !line.contains("picks."),
                    "{}: {line}",
                    def.id
                );
            }
            assert!(app.spell_figure(id).is_some(), "{}: no picture", def.id);
        }
    }

    #[test]
    fn the_combat_books_price_is_said_when_it_is_another() {
        let app = App::for_test();
        let (id, facts) = app
            .game
            .content()
            .rules
            .spells
            .iter()
            .filter_map(|(id, _)| Some((id, app.game.spell_facts(HUMAN, id)?)))
            .find(|(_, f)| f.battle_cost.is_some())
            .expect("a battle spell");
        let cost = facts.battle_cost.expect("a price in battle");
        let plain = app.spell_fact_lines(id, None);
        assert_eq!(app.spell_fact_lines(id, Some(cost)), plain);
        assert_eq!(
            app.spell_fact_lines(id, Some(cost + 1)).len(),
            plain.len() + 1
        );
    }
}
