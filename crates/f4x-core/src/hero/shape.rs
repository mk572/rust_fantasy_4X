//! A hero shaped by the wizard it serves (`f4x_def::rules::Maker`).

use crate::hero::{Hero, HeroAbilities, Shape};
use crate::player::PlayerId;
use crate::rules::{MakerGive, MakerNeed, Realm};
use crate::world::World;

/// The realms in the order that breaks a tie for the primary one.
fn primary(books: impl Fn(Realm) -> i32) -> Option<Realm> {
    let mut best: Option<(Realm, i32)> = None;
    for realm in Realm::ALL {
        let n = books(realm);
        if n > 0 && best.is_none_or(|(_, b)| n > b) {
            best = Some((realm, n));
        }
    }
    best.map(|(r, _)| r)
}

impl World {
    /// The help entries that say on a hero's sheet what it is to the wizard it serves.
    pub fn maker_notes(&self, hero: hecs::Entity) -> Vec<u16> {
        let Ok((kind, of)) = self.ecs.get::<&Hero>(hero).map(|h| (h.kind, h.of)) else {
            return Vec::new();
        };
        let template = self.content.rules.hero_templates.get(kind);
        let maker = template.and_then(|t| t.maker.as_ref());
        let (Some(maker), Some(wizard)) = (maker, of.and_then(|p| self.wizard(p))) else {
            return Vec::new();
        };
        let strayed = (maker.strayed.as_ref()).filter(|s| !wizard.has(s.without));
        let ascended = maker.ascension.is_some_and(|(s, _)| wizard.knows(s));
        (strayed.map_or(maker.note, |s| s.note).into_iter())
            .chain(maker.ascended_note.filter(|_| ascended))
            .collect()
    }

    /// Gives each hero of the player's own what its wizard is now.
    pub(crate) fn shape_own_heroes(&mut self, player: PlayerId) {
        for hero in self.units().all_heroes() {
            if self
                .ecs
                .get::<&Hero>(hero)
                .is_ok_and(|h| h.of == Some(player))
            {
                self.shape_hero(hero);
            }
        }
    }

    pub(crate) fn shape_hero(&mut self, entity: hecs::Entity) {
        let Ok((kind, of)) = self.ecs.get::<&Hero>(entity).map(|h| (h.kind, h.of)) else {
            return;
        };
        let rules = &self.content.rules;
        let Some((template, maker)) = rules
            .hero_templates
            .get(kind)
            .and_then(|t| t.maker.as_ref().map(|m| (t, m)))
        else {
            return;
        };
        let Some(wizard) = of.and_then(|p| self.wizard(p)) else {
            return;
        };
        let books = |r: Realm| wizard.books_in(r);
        let first = primary(books);
        let met = |need: &MakerNeed| match *need {
            MakerNeed::Primary(r) => first == Some(r),
            MakerNeed::Books(r, n) => books(r) >= i32::from(n),
            MakerNeed::Retort(r) => wizard.retorts().contains(&r),
            MakerNeed::Knows(s) => wizard.knows(s),
            MakerNeed::Lacks(s) => !wizard.knows(s),
            // What only the gifts of a summoned unit ask.
            MakerNeed::Global(_)
            | MakerNeed::FortressBuilding(_)
            | MakerNeed::WorksBuilding(_)
            | MakerNeed::FortressSpell(_)
            | MakerNeed::FortressOre(_)
            | MakerNeed::Ground(_)
            | MakerNeed::SiteOre(_)
            | MakerNeed::Chance(_) => false,
        };
        let skill = crate::wizard::magic::base_casting_skill(wizard.skill_points(), 0);
        let strayed = maker
            .strayed
            .as_ref()
            .filter(|s| !wizard.retorts().contains(&s.without));
        let (gifts, per_skill) = match strayed {
            Some(s) => (&s.gifts, &[][..]),
            None => (&maker.gifts, &maker.per_skill[..]),
        };
        let mut shape = Shape {
            stats: per_skill
                .iter()
                .map(|&(stat, per)| (stat, skill / per.max(1)))
                .filter(|&(_, n)| n != 0)
                .collect(),
            ..Shape::default()
        };
        let mut hero_abilities = template.abilities.clone();
        let mut spell = None;
        let mut enchantments = Vec::new();
        for gift in gifts.iter().filter(|g| g.needs.iter().all(met)) {
            match gift.give {
                MakerGive::Ability(a) if HeroAbilities::is_hero_ability(a) => {
                    hero_abilities.push(a)
                }
                MakerGive::Ability(a) if !shape.abilities.contains(&a) => shape.abilities.push(a),
                MakerGive::Ability(_) => {}
                MakerGive::Stat(stat, n) => shape.stats.push((stat, n)),
                MakerGive::Cast(s) => spell = Some(s),
                MakerGive::Enchant(s) => enchantments.push(s),
                MakerGive::Percent(..)
                | MakerGive::FortressArms
                | MakerGive::FortressTraining(_)
                | MakerGive::Undead
                | MakerGive::Channel
                | MakerGive::ChannelAll
                | MakerGive::Weapons(_) => {}
                MakerGive::SkillMana(per) => shape.mana += skill / per.max(1),
            }
        }
        let base = match maker.ascension {
            Some((s, base)) if wizard.knows(s) => base,
            _ => maker.charge_base,
        };
        let more = first.map_or(0, |r| {
            books(r).max(0) as u32 / maker.books_per_charge.max(1)
        });
        shape.cast = spell.map(|s| (s, (base + more).max(1)));
        if let Ok(mut h) = self.ecs.get::<&mut Hero>(entity) {
            h.abilities = HeroAbilities::from_ids(&hero_abilities);
            h.shape = shape;
        }
        if let Some(player) = of {
            let has: Vec<_> = self
                .units()
                .unit_enchantments(entity)
                .iter()
                .map(|&(s, _)| s)
                .collect();
            if self.units().unit_position(entity).is_some() {
                for s in enchantments.into_iter().filter(|s| !has.contains(s)) {
                    self.attach_enchantment(crate::rules::exec::Target::Unit(entity), s, player);
                }
            }
        }
        crate::unit::kept::clear();
    }
}
