//! What the AI makes of the other overland spells, read from their effects.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::city::gate::{ASTRAL_GATE, EARTH_GATE, GATE};
use f4x_core::diplomacy::Treaty;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::rules::exec::Target;
use f4x_core::spell::global_enchantment::GlobalEffect;
use f4x_core::spell::terraform::TerrainEffect;
use f4x_core::spell::unit_effect::UnitEffect;
use f4x_core::spell::wizard::WorldKill;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::{Effect, TargetSel};
use f4x_def::rules::Rules;
use f4x_def::rules::{Duration, Realm, SpellDef, SpellId, SpellTarget, Stat, UnitKind};

use crate::view::{fighting_strength, is_fighter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalUse<'r> {
    Boon,
    Realm,
    War,
    Against(&'r [Realm], &'r [Realm]),
    Never,
}

pub(crate) fn global_effect(def: &SpellDef) -> Option<GlobalEffect> {
    GlobalEffect::NAMES
        .iter()
        .filter_map(|n| GlobalEffect::named(n))
        .find(|e| e.is_in(def))
}

pub(crate) fn global_use<'r>(
    rules: &'r Rules,
    def: &'r SpellDef,
    effect: GlobalEffect,
) -> GlobalUse<'r> {
    use GlobalEffect as E;
    let realms = &rules.config.spell_effects;
    match effect {
        E::NatureAwareness
        | E::HerbMastery
        | E::WindMastery
        | E::AuraOfMajesty
        | E::JustCause
        | E::HolyArms
        | E::Crusade
        | E::CharmOfLife
        | E::DetectMagic
        | E::Awareness
        | E::AetherBinding
        | E::SeismicMastery
        | E::FairyRing
        | E::PowerLink
        | E::DivineOrder
        | E::Enlightenment
        | E::BuildingTree
        | E::Clairvoyance
        | E::RuneArray => GlobalUse::Boon,
        E::ChaosSurge | E::DoomMastery | E::ZombieMastery | E::EternalNight => GlobalUse::Realm,
        E::TimeStop
        | E::MeteorStorm
        | E::GreatWasting
        | E::Armageddon
        | E::Doomsday
        | E::RootsOfGenesis
        | E::SuppressMagic => GlobalUse::War,
        E::NaturesWrath => GlobalUse::Against(&realms.natures_wrath_realms, &[]),
        // In some versions it feeds its caster's cities instead of holding down a realm.
        E::LifeForce if realms.changes.life_force_power_a_citizen > 0 => GlobalUse::Boon,
        E::LifeForce | E::Tranquility => GlobalUse::Against(&def.suppresses, &[]),
        E::EvilOmens => GlobalUse::Against(&realms.evil_omens_realms, &realms.evil_omens_realms),
        E::PlanarSeal => GlobalUse::Never,
    }
}

pub(crate) fn global_use_of<'r>(rules: &'r Rules, def: &'r SpellDef) -> Option<GlobalUse<'r>> {
    if let Some(effect) = global_effect(def) {
        return Some(global_use(rules, def, effect));
    }
    let kill = WorldKill::NAMES
        .iter()
        .filter_map(|n| WorldKill::named(n))
        .any(|k| k.is_in(def));
    if kill {
        return Some(GlobalUse::War);
    }
    let strengthens = def.duration == Duration::Permanent
        && !def.effects.is_empty()
        && def.effects.iter().all(|r| {
            matches!(r.effect, Effect::Modify { stat, value, .. }
                if gain_when_added(stat, value >= HalfInt::ZERO))
        });
    if strengthens {
        return Some(GlobalUse::Boon);
    }
    if def.duration != Duration::Permanent {
        return None;
    }
    let aims = |targets: &[TargetSel]| {
        def.effects
            .iter()
            .chain(&def.once)
            .any(|r| targets.contains(&r.target))
    };
    if !def.scaled.is_empty()
        || !def.trained.is_empty()
        || def.node_power > 0
        || def.wild.is_some()
        || aims(&[TargetSel::AllOwnUnits, TargetSel::AllOwnCities])
    {
        return Some(GlobalUse::Boon);
    }
    let harms = fights_along(def)
        || !def.enemy_scaled.is_empty()
        || aims(&[TargetSel::AllEnemyUnits, TargetSel::AllEnemyCities]);
    harms.then_some(GlobalUse::War)
}

/// Whether the global enchantment acts in its wizard's battles: a change of the battlefield, or a
/// spell cast in each of them.
pub(crate) fn fights_along(def: &SpellDef) -> bool {
    def.target == SpellTarget::None
        && def.duration == Duration::Permanent
        && (!def.war_spells.is_empty()
            || def
                .effects
                .iter()
                .any(|r| matches!(&r.effect, Effect::Custom { name, .. } if name == "battlefield")))
}

/// Whether the spell acts by more than its effects: by what a city has, on what it trains.
pub(crate) fn acts_otherwise(def: &SpellDef) -> bool {
    !def.scaled.is_empty()
        || !def.enemy_scaled.is_empty()
        || !def.trained.is_empty()
        || !def.once.is_empty()
        || def.by_relations.is_some()
        || def.builds.is_some()
        || def.node_power > 0
        || def.wild.is_some()
}

fn leans_to(view: &PlayerView, realm: Realm) -> bool {
    view.wizard().is_some_and(|w| {
        let share = view.levers().magic.lean_share_pct;
        w.books_in(realm) * 100 >= w.total_books().max(1) * share && w.books_in(realm) > 0
    })
}

pub(crate) fn global_wanted(view: &PlayerView, def: &SpellDef) -> bool {
    let Some(kind) = global_use_of(&view.content().rules, def) else {
        return false;
    };
    match kind {
        GlobalUse::Boon => true,
        GlobalUse::Realm => leans_to(view, def.realm),
        GlobalUse::War => !view.foes_at_war().is_empty() && !hurts_own_creatures(view, def),
        GlobalUse::Against(victims, spare) => {
            view.rival_at_war_has_books(victims)
                && !view
                    .wizard()
                    .is_some_and(|w| spare.iter().any(|&r| w.books_in(r) > 0))
        }
        GlobalUse::Never => false,
    }
}

fn hurts_own_creatures(view: &PlayerView, def: &SpellDef) -> bool {
    WorldKill::GreatUnsummoning.is_in(def)
        && view.my_units().into_iter().any(|u| {
            view.unit_def(u)
                .is_some_and(|d| d.kind == UnitKind::Summoned)
        })
}

pub(crate) fn gain_when_added(stat: Stat, value_is_up: bool) -> bool {
    match stat {
        Stat::CityUnrest | Stat::CityUnrestPercent => !value_is_up,
        _ => value_is_up,
    }
}

pub(crate) fn is_stack_strike(def: &SpellDef) -> bool {
    def.target == SpellTarget::Tile
        && (def.effects.iter().any(|r| {
            matches!(r.effect, Effect::Damage { .. }) && r.target == TargetSel::UnitsOnChosenSquare
        }) || UnitEffect::of(def) == Some(UnitEffect::BlackWind))
}

pub(crate) fn is_land_curse(def: &SpellDef) -> bool {
    TerrainEffect::Corruption.is_in(def) || TerrainEffect::WarpNode.is_in(def)
}

pub(crate) fn is_land_boost(def: &SpellDef) -> bool {
    TerrainEffect::RaiseVolcano.is_in(def)
}

pub(crate) fn is_astral_gate(def: &SpellDef) -> bool {
    def.has_hook_arg(GATE, ASTRAL_GATE)
}

pub(crate) fn is_earth_gate(def: &SpellDef) -> bool {
    def.has_hook_arg(GATE, EARTH_GATE)
}

pub(crate) fn strike_square(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let mut best: Option<(f32, Position)> = None;
    for (_, city) in view.my_cities() {
        let held: Vec<_> = view
            .garrison(city)
            .into_iter()
            .filter(|&u| is_fighter(view, u))
            .collect();
        let held = fighting_strength(view, &held);
        for (square, units) in view.foes_near(city, view.levers().shared.near_city_radius) {
            let strength = fighting_strength(view, &units);
            if strength < held * view.levers().attack.strike_share || strength <= 0.0 {
                continue;
            }
            let target = Target::Tile(square);
            let worth = crate::spellhelper::strike_worth(view, spell, Some(target));
            if worth > 0.0
                && best.is_none_or(|(b, _)| worth > b)
                && view.can_aim(spell, Some(target))
            {
                best = Some((worth, square));
            }
        }
    }
    best.map(|(_, square)| Target::Tile(square))
}

fn worked_land(view: &PlayerView, city: Position) -> Vec<Position> {
    let mut land = crate::change_terrain::worked(view, city);
    land.retain(|&at| at != city);
    land
}

pub(crate) fn land_curse_target(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let def = view.spell(spell);
    if TerrainEffect::WarpNode.is_in(def) {
        let at_war = view.foes_at_war();
        return view
            .nodes()
            .into_iter()
            .filter(|n| n.owner.is_some_and(|o| at_war.contains(&o)))
            .map(|n| n.pos)
            .map(Target::Tile)
            .find(|&t| view.can_aim(spell, Some(t)));
    }
    let mut cities: Vec<(u32, hecs::Entity, Position)> = view
        .known_cities()
        .into_iter()
        .filter(|&(_, owner, _)| view.is_diplomat(owner) && view.treaty_with(owner) == Treaty::War)
        .filter_map(|(c, _, p)| view.city_report(c).map(|r| (r.figures, c, p)))
        .collect();
    cities.sort_by_key(|&(n, c, _)| (std::cmp::Reverse(n), view.serial_of(c)));
    cities.into_iter().find_map(|(_, _, city)| {
        worked_land(view, city)
            .into_iter()
            .map(Target::Tile)
            .find(|&t| view.can_aim(spell, Some(t)))
    })
}

pub(crate) fn land_boost_target(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let fortress = view.fortress();
    let mut cities = view.my_cities();
    cities.sort_by_key(|&(c, p)| (Some(p) != fortress, view.serial_of(c)));
    cities.into_iter().find_map(|(_, city)| {
        let mut aimed: Vec<(f32, Target)> = worked_land(view, city)
            .into_iter()
            .map(Target::Tile)
            .filter(|&t| view.can_aim(spell, Some(t)))
            .map(|t| (crate::spellhelper::land_worth(view, spell, t), t))
            .collect();
        aimed.sort_by(|a, b| b.0.rank_cmp(&a.0));
        aimed.first().map(|&(_, t)| t)
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{
        at, game, game_rival_across, shipped, spawn, COAST_CITY, ENEMY_CITY, P0, P1,
    };
    use f4x_core::city::economy::works;
    use f4x_core::diplomacy::DiplomacyCommand;
    use f4x_core::map::{Grid, Plane};
    use f4x_core::world::{Command, World};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn spell(num: u16) -> Result<SpellId, String> {
        shipped()
            .rules
            .spells
            .id_numbered(num)
            .ok_or(format!("spell {num} is shipped"))
    }

    fn war(w: &mut Game) {
        w.make_contact(P0, P1);
        w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
            player: P0,
            on: P1,
        }));
    }

    fn books(w: &mut Game, player: f4x_core::player::PlayerId, books: &[(Realm, u8)]) {
        if let Some(mut wizard) = w.wizard_mut(player) {
            wizard.found(&shipped().rules, books, &[]);
        }
    }

    fn wanted(w: &World, num: u16) -> Result<bool, String> {
        let id = spell(num)?;
        Ok(global_wanted(
            &PlayerView::new(w, P0),
            w.content().rules.spells.get(id),
        ))
    }

    #[test]
    fn a_lasting_spell_that_only_strengthens_units_is_a_boon_without_a_hook() -> TestResult {
        let rules = &shipped().rules;
        let mut def = rules.spells.get(spell(115 /* chaos_surge */)?).clone();
        def.effects
            .retain(|r| matches!(r.effect, Effect::Modify { .. }));
        assert!(matches!(global_use_of(rules, &def), Some(GlobalUse::Boon)));
        Ok(())
    }

    #[test]
    fn every_global_spell_has_a_use_read_from_its_effect() {
        let uses: Vec<(String, GlobalUse)> = shipped()
            .rules
            .spells
            .defs()
            .iter()
            .filter_map(|d| global_use_of(&shipped().rules, d).map(|u| (d.id.clone(), u)))
            .collect();
        let of = |name: &str| uses.iter().find(|(id, _)| id == name).map(|(_, u)| *u);
        for name in [
            "nature_awareness",
            "just_cause",
            "aura_of_majesty",
            "wind_mastery",
        ] {
            assert_eq!(of(name), Some(GlobalUse::Boon), "{name}");
        }
        for name in [
            "chaos_surge",
            "doom_mastery",
            "zombie_mastery",
            "eternal_night",
        ] {
            assert_eq!(of(name), Some(GlobalUse::Realm), "{name}");
        }
        for name in [
            "time_stop",
            "armageddon",
            "suppress_magic",
            "death_wish",
            "great_unsummoning",
        ] {
            assert_eq!(of(name), Some(GlobalUse::War), "{name}");
        }
        assert!(matches!(of("natures_wrath"), Some(GlobalUse::Against(..))));
        assert!(matches!(of("evil_omens"), Some(GlobalUse::Against(..))));
        assert_eq!(of("planar_seal"), Some(GlobalUse::Never));
    }

    #[test]
    fn a_boon_is_wanted_at_peace_a_realm_spell_by_a_wizard_of_the_realm_a_strike_at_war(
    ) -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        assert!(wanted(&w, 33 /* nature_awareness */)?, "a boon, at peace");
        assert!(!wanted(&w, 198 /* death_wish */)?, "a strike needs a war");
        books(&mut w, P0, &[(Realm::Life, 5)]);
        assert!(
            !wanted(&w, 115 /* chaos_surge */)?,
            "a life wizard has no use for it"
        );
        books(&mut w, P0, &[(Realm::Chaos, 5)]);
        assert!(wanted(&w, 115 /* chaos_surge */)?, "a chaos wizard does");
        war(&mut w);
        assert!(wanted(&w, 198 /* death_wish */)?, "at war");
        assert!(!wanted(&w, 134 /* planar_seal */)?, "never");
        Ok(())
    }

    #[test]
    fn a_spell_against_a_realm_needs_an_enemy_with_its_books_and_a_caster_it_does_not_hurt(
    ) -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        war(&mut w);
        books(&mut w, P1, &[(Realm::Life, 5)]);
        assert!(
            !wanted(&w, 155 /* life_force */)?,
            "no death books on the other side"
        );
        assert!(
            wanted(&w, 197 /* evil_omens */)?,
            "life books on the other side"
        );
        books(&mut w, P0, &[(Realm::Nature, 3)]);
        assert!(
            !wanted(&w, 197 /* evil_omens */)?,
            "it would cost the caster's own nature spells as well"
        );
        books(&mut w, P1, &[(Realm::Death, 5)]);
        assert!(
            wanted(&w, 155 /* life_force */)?,
            "death books on the other side"
        );
        Ok(())
    }

    #[test]
    fn life_force_is_wanted_at_peace_where_it_feeds_the_casters_cities() -> TestResult {
        let id = spell(155 /* life_force */)?;
        let mut feeding = 0;
        for version in std::fs::read_dir(f4x_def::testdir::mods_dir())? {
            let dir = version?.path();
            let layers = f4x_def::testdir::content_layers_of(&dir);
            let layers: Vec<_> = layers.iter().map(|d| d.as_path()).collect();
            let content = f4x_def::load::load_content_layers(&layers)?;
            let rules = &content.rules;
            if rules
                .config
                .spell_effects
                .changes
                .life_force_power_a_citizen
                <= 0
                || rules.spells.is_off(id.num())
            {
                continue;
            }
            feeding += 1;
            let mut w = game(COAST_CITY, 8 /* high_men */);
            w.set_content(content);
            let view = PlayerView::new(&w, P0);
            assert!(global_wanted(&view, view.spell(id)), "{dir:?}: at peace");
            let worth = crate::spellhelper::worth_at(
                &view,
                id,
                crate::wizardry::Kind::GlobalBuff,
                None,
                &[],
            );
            assert!(worth > 0.0, "{dir:?}: worth {worth}");
        }
        assert!(feeding > 0, "no version has it feed the cities");
        Ok(())
    }

    #[test]
    fn great_unsummoning_is_not_cast_while_the_wizard_has_creatures_of_its_own() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        war(&mut w);
        assert!(wanted(&w, 74 /* great_unsummoning */)?);
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            179, /* war_bears */
            1,
        );
        assert!(
            !wanted(&w, 74 /* great_unsummoning */)?,
            "it would banish the bears too"
        );
        Ok(())
    }

    #[test]
    fn a_storm_goes_to_an_enemy_stack_by_a_city_and_only_at_war() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let storm = spell(24 /* ice_storm */)?;
        spawn(
            &mut w,
            P1,
            at(COAST_CITY.0 + 1, COAST_CITY.1),
            104, /* high_men_spearmen */
            4,
        );
        w.reveal_map(P0);
        assert_eq!(
            strike_square(&PlayerView::new(&w, P0), storm),
            None,
            "at peace"
        );
        war(&mut w);
        assert_eq!(
            strike_square(&PlayerView::new(&w, P0), storm),
            Some(Target::Tile(at(COAST_CITY.0 + 1, COAST_CITY.1)))
        );
        Ok(())
    }

    fn change_worked_land(
        w: &mut Game,
        city: Position,
        change: impl Fn(&mut Grid, u32, u32),
    ) -> TestResult {
        let squares = worked_land(&PlayerView::new(w, P0), city);
        let mut map = w.map().ok_or("the game has a map")?.clone();
        for square in squares {
            change(map.plane_mut(square.plane), square.x, square.y);
        }
        w.set_map(map);
        Ok(())
    }

    #[test]
    fn corruption_goes_to_a_square_an_enemy_city_at_war_works() -> TestResult {
        let mut w = game_rival_across(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        w.reveal_map(P0);
        let corruption = spell(84 /* corruption */)?;
        assert_eq!(
            land_curse_target(&PlayerView::new(&w, P0), corruption),
            None,
            "at peace"
        );
        war(&mut w);
        let Some(Target::Tile(square)) = land_curse_target(&PlayerView::new(&w, P0), corruption)
        else {
            return Err("no square for Corruption".into());
        };
        let enemy = Position {
            plane: Plane::Myrror,
            ..at(ENEMY_CITY.0, ENEMY_CITY.1)
        };
        let width = w.map().ok_or("the game has a map")?.width();
        assert!(
            square != enemy
                && works(
                    w.content().rules.config.city.area_radius,
                    width,
                    enemy,
                    square
                )
        );
        change_worked_land(&mut w, enemy, |grid, x, y| grid.set_corrupted(x, y, true))?;
        assert_eq!(
            land_curse_target(&PlayerView::new(&w, P0), corruption),
            None,
            "the corners are not the city's land"
        );
        Ok(())
    }

    #[test]
    fn a_volcano_goes_to_a_free_square_an_own_city_works() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let volcano = spell(97 /* raise_volcano */)?;
        let Some(Target::Tile(square)) = land_boost_target(&PlayerView::new(&w, P0), volcano)
        else {
            return Err("no square for a volcano".into());
        };
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let width = w.map().ok_or("the game has a map")?.width();
        assert!(
            square != city
                && works(
                    w.content().rules.config.city.area_radius,
                    width,
                    city,
                    square
                )
        );
        let mountains = w
            .content()
            .terrains
            .id_numbered(6 /* mountains */)
            .ok_or("mountains are shipped")?;
        change_worked_land(&mut w, city, |grid, x, y| grid.set(x, y, mountains))?;
        assert_eq!(
            land_boost_target(&PlayerView::new(&w, P0), volcano),
            None,
            "the corners are not the city's land"
        );
        Ok(())
    }
}
