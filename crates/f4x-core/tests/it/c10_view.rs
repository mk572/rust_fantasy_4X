//! Class 10: a player's view answers what the player may not know (`docs/f4x-core-test-design.md`).
//!
//! Two worlds that differ only in what one player cannot see give that player's view the same answers to every query.

use f4x_core::rules::CityCount;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use f4x_core::city::economy::Supposed;
use f4x_core::city::production::ProductionItem;
use f4x_core::diplomacy::trade::Goods;
use f4x_core::diplomacy::ProposalKind;
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{Realm, SpellId, Stat};
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;
use hecs::Entity;

use crate::support::{mod_worlds, worlds};

/// What the queries are asked about: only what the view itself hands out, and squares and players, which anyone can name.
struct Domain {
    mine: Vec<Entity>,
    units: Vec<Entity>,
    parties: Vec<Vec<Entity>>,
    cities: Vec<Entity>,
    squares: Vec<Position>,
    far: Vec<Position>,
    players: Vec<PlayerId>,
    spells: Vec<SpellId>,
}

/// The first of each few, so that a list of any length costs the same.
fn some<T: Copy>(all: &[T], most: usize) -> Vec<T> {
    let step = all.len().div_ceil(most.max(1)).max(1);
    all.iter().copied().step_by(step).collect()
}

fn tidy(squares: &mut Vec<Position>) {
    squares.sort_by_key(|at| (at.plane.index(), at.y, at.x));
    squares.dedup();
}

impl Domain {
    fn of(w: &Table, me: PlayerId, changed: &[Position]) -> Domain {
        let v = PlayerView::new(w, me);
        let players: Vec<PlayerId> = w.player_ids();
        let mine = some(&v.my_units(), 6);
        let mut units = mine.clone();
        for &p in &players {
            units.extend(some(&v.seen_units_of(p), 3));
        }
        units.sort_by_key(|&u| v.serial_of(u));
        units.dedup();
        let mut homes: Vec<Position> = mine.iter().filter_map(|&u| v.own_position(u)).collect();
        tidy(&mut homes);
        let parties = homes.iter().map(|&at| v.garrison(at)).collect();
        let cities = v.known_cities();
        homes.extend(cities.iter().map(|c| c.2));
        tidy(&mut homes);
        let mut squares = homes.clone();
        for &at in homes.iter().chain(changed) {
            squares.push(at);
            for (dx, dy) in [(1, 0), (0, 1), (-1, -1)] {
                squares.extend(v.shift(at, dx, dy));
            }
        }
        let (width, height) = v.map_size().unwrap_or((0, 0));
        for plane in [Plane::Arcanus, Plane::Myrror] {
            for n in 0..12 {
                let (x, y) = (n * width / 12, (n * 7 + 3) % height.max(1));
                squares.push(Position { x, y, plane });
            }
        }
        tidy(&mut squares);
        let far = homes.iter().chain(changed).copied().collect::<Vec<_>>();
        Domain {
            units,
            parties,
            cities: cities.iter().map(|c| c.0).collect(),
            squares,
            far: some(&far, 8),
            players,
            spells: w.content().rules.spells.iter().map(|(id, _)| id).collect(),
            mine,
        }
    }
}

type Query = fn(&PlayerView, &Domain) -> String;

/// The answers about each of `all`.
fn each<T: Copy + Debug, A: Debug>(all: &[T], ask: impl Fn(T) -> A) -> String {
    let answers: Vec<String> = all
        .iter()
        .map(|&t| format!("{t:?}: {:?}", ask(t)))
        .collect();
    answers.join("\n")
}

fn two<S: Copy + Debug, T: Copy + Debug, A: Debug>(
    a: &[S],
    b: &[T],
    ask: impl Fn(S, T) -> A,
) -> String {
    each(a, |s| each(b, |t| ask(s, t)))
}

/// The same for parties, which are lists.
fn party<A: Debug>(d: &Domain, ask: impl Fn(&[Entity]) -> A) -> String {
    let answers: Vec<String> = d
        .parties
        .iter()
        .map(|p| format!("{p:?}: {:?}", ask(p)))
        .collect();
    answers.join("\n")
}

fn sorted<T: Debug>(all: impl IntoIterator<Item = T>) -> Vec<String> {
    let mut texts: Vec<String> = all.into_iter().map(|t| format!("{t:?}")).collect();
    texts.sort();
    texts
}

macro_rules! ask {
    ($($name:ident: |$v:pat_param, $d:pat_param| $answer:expr),* $(,)?) => {
        &[$((stringify!($name), |$v: &PlayerView, $d: &Domain| -> String { $answer })),*]
    };
}

fn plain(a: impl Debug) -> String {
    format!("{a:?}")
}

fn frozen(v: &PlayerView) -> Supposed {
    let spells = &v.content().rules.spells;
    let global = spells.iter().find(|(_, d)| {
        d.effects
            .iter()
            .any(|_| d.duration == f4x_core::rules::Duration::Permanent)
    });
    Supposed::Global(v.me(), global.expect("a lasting spell").0)
}

fn items(v: &PlayerView) -> Vec<ProductionItem> {
    let units: Vec<_> = v.content().rules.units.iter().map(|(id, _)| id).collect();
    let units = some(&units, 10).into_iter().map(ProductionItem::Unit);
    let buildings = some(&buildings(v), 10)
        .into_iter()
        .map(ProductionItem::Building);
    units
        .chain(buildings)
        .chain([ProductionItem::Housing])
        .collect()
}

fn buildings(v: &PlayerView) -> Vec<f4x_core::rules::BuildingId> {
    v.content()
        .rules
        .buildings
        .iter()
        .map(|(id, _)| id)
        .collect()
}

fn abilities(v: &PlayerView) -> Vec<f4x_core::rules::Ability> {
    let all: Vec<_> = v
        .content()
        .rules
        .abilities
        .iter()
        .map(|(id, _)| id)
        .collect();
    some(&all, 30)
}

fn features(v: &PlayerView) -> Vec<f4x_core::map::FeatureId> {
    v.content().features.iter().map(|(id, _)| id).collect()
}

/// What a city can be counted by: of each sort those the content has.
fn counts(v: &PlayerView) -> Vec<CityCount> {
    use CityCount::*;
    let rules = &v.content().rules;
    let mut counts = vec![
        Farmers,
        Workers,
        Citizens,
        NonFarmers,
        MaxSize,
        WaterSquares,
        ShoreSquares,
        City,
        Volcanoes,
        Rebels,
        ReligiousBuildings,
        ReligiousPower(0),
        ReligiousCalm,
        SurplusFood,
    ];
    counts.extend(features(v).iter().map(|f| Mineral(f.num())));
    counts.extend(rules.buildings.iter().map(|(id, _)| Building(id)));
    counts.extend(rules.retorts.iter().map(|(id, _)| RetortCitizens(id)));
    counts
}

fn goods() -> Vec<Goods> {
    vec![Goods::gold(1), Goods::gold(1000)]
}

const KINDS: [GoodsKind; 4] = [
    GoodsKind::Spell,
    GoodsKind::Item,
    GoodsKind::Unit,
    GoodsKind::Hero,
];

fn targets(d: &Domain) -> Vec<Target> {
    let mut all: Vec<Target> = d.squares.iter().map(|&at| Target::Tile(at)).collect();
    all.extend(d.units.iter().map(|&u| Target::Unit(u)));
    all.extend(d.cities.iter().map(|&c| Target::City(c)));
    some(&all, 12)
}

fn queries() -> &'static [(&'static str, Query)] {
    ask!(
        me: |v, _| plain(v.me()),
        memo: |v, _| plain(v.memo(|| Some(1.0))),
        content: |v, _| plain(v.content().rules.spells.iter().count()),
        city_name_for: |v, _| plain(v.my_race().map(|r| v.city_name_for(r, 0))),
        treasury: |v, _| plain(v.treasury()),
        is_defeated: |v, _| plain(v.is_defeated()),
        out_of_diplomacy: |v, _| plain(v.out_of_diplomacy()),
        offers: |v, _| plain(v.offers()),
        wizard: |v, _| plain(v.wizard().map(|w| (w.name(), w.books(), w.retorts(), w.fame()))),
        budget: |v, _| plain(v.budget()),
        budget_at_tax: |v, _| each(&[0u8, 3], |r| v.budget_at_tax(r)),
        research_choices: |v, _| plain(v.research_choices()),
        casting_cost: |v, d| each(&d.spells, |s| v.casting_cost(s)),
        spell_facts: |v, d| each(&d.spells, |s| v.spell_facts(s)),
        rival_mastery_casters: |v, _| plain(v.rival_mastery_casters()),
        round: |v, _| plain(v.round()),
        mastery_open: |v, _| plain(v.mastery_open()),
        is_rival_wizard: |v, d| each(&d.players, |p| v.is_rival_wizard(p)),
        is_diplomat: |v, d| each(&d.players, |p| v.is_diplomat(p)),
        rival_at_war_has_books: |v, _| each(f4x_core::rules::BOOK_REALMS, |r| v.rival_at_war_has_books(&[r])),
        foes_at_war: |v, _| plain(v.foes_at_war()),
        rivals_at_war: |v, _| plain(v.rivals_at_war()),
        met_by_both: |v, d| each(&d.players, |p| v.met_by_both(p)),
        treaty_with: |v, d| each(&d.players, |p| v.treaty_with(p)),
        peace_period_with: |v, d| each(&d.players, |p| v.peace_period_with(p)),
        income: |v, _| plain(v.income()),
        income_at_split: |v, _| plain(v.income_at_split(50, 25, 25)),
        research_cost: |v, d| each(&d.spells, |s| v.research_cost(s)),
        paid_spell: |v, _| plain(v.paid_spell()),
        spell_needs_target: |v, d| each(&d.spells, |s| v.spell_needs_target(s)),
        can_aim: |v, d| two(&d.spells, &targets(d), |s, t| v.can_aim(s, Some(t))),
        hero_to_summon: |v, d| each(&d.spells, |s| v.hero_to_summon(s)),
        unit_enchantments: |v, d| each(&d.units, |u| v.unit_enchantments(u)),
        city_enchantments: |v, d| each(&d.cities, |c| v.city_enchantments(c)),
        city_curses: |v, d| each(&d.cities, |c| v.city_curses(c)),
        city_works: |v, d| two(&d.far, &d.squares, |c, at| v.city_works(c, at)),
        alchemy_percent: |v, _| plain(v.alchemy_percent()),
        global_attack_strength: |v, d| each(&d.spells, |s| v.global_attack_strength(s, 0)),
        global_attack_certain: |v, d| each(&d.spells, |s| v.global_attack_certain(s)),
        global_difficulty: |v, _| plain(v.globals_of_enemies().iter().map(|g| v.global_difficulty(g.1)).collect::<Vec<_>>()),
        dispel_odds: |v, d| two(&some(&d.spells, 12), &d.players, |s, p| v.dispel_odds(s, s, p)),
        resurrection_pick: |v, _| plain(v.resurrection_pick()),
        expected_unminding: |v, _| plain(v.expected_unminding()),
        expected_drain: |v, _| plain(v.expected_drain()),
        global_caster: |v, _| plain(v.globals_of_enemies().iter().map(|g| v.global_caster(g.1)).collect::<Vec<_>>()),
        casting_of: |v, d| each(&d.players, |p| v.casting_of(p)),
        book_share: |v, d| two(&d.players, f4x_core::rules::BOOK_REALMS, |p, r| v.book_share(p, &[r])),
        city_curses_by: |v, d| each(&d.cities, |c| v.city_curses_by(c)),
        strike_preview_by: |v, d| two(&some(&d.spells, 40), &targets(d), |s, t| v.strike_preview_by(v.me(), s, Some(t))),
        globals_of_enemies: |v, _| plain(v.globals_of_enemies()),
        casting_power: |v, _| plain(v.casting_power()),
        proposals_to_me: |v, _| plain(v.proposals_to_me()),
        my_heroes: |v, _| plain(v.my_heroes()),
        hero_level: |v, d| each(&d.units, |u| v.hero_level(u)),
        hero_can_learn: |v, d| each(&d.units, |u| v.hero_can_learn(u, f4x_core::rules::Ability::new(0 /* armor_piercing */))),
        armory: |v, _| plain(v.armory()),
        hero_free_slots: |v, d| each(&d.units, |u| v.hero_free_slots(u)),
        fortress: |v, _| plain(v.fortress()),
        tasks: |v, _| plain(&*v.tasks()),
        my_units: |v, _| plain(v.my_units()),
        unit_is_hiding: |v, d| each(&d.units, |u| v.unit_is_hiding(u)),
        my_cities: |v, _| plain(v.my_cities()),
        my_unit: |v, d| each(&d.units, |u| v.my_unit(v.serial_of(u))),
        serial_of: |v, d| each(&d.units, |u| v.serial_of(u)),
        sort_by_serial: |v, d| { let mut all = d.units.clone(); v.sort_by_serial(&mut all); plain(all) },
        unit_def: |v, d| each(&d.units, |u| v.unit_def(u).map(|x| x.num)),
        own_position: |v, d| each(&d.units, |u| v.own_position(u)),
        seen_position: |v, d| each(&d.units, |u| v.seen_position(u)),
        unit_stat: |v, d| two(&d.units, &[Stat::Melee, Stat::Defense, Stat::Resistance, Stat::MaxHp], |u, s| v.unit_stat(u, s)),
        unit_max_moves: |v, d| each(&d.units, |u| v.unit_max_moves(u)),
        unit_sight: |v, d| each(&d.units, |u| v.unit_sight(u)),
        unit_moves_left: |v, d| each(&d.units, |u| v.unit_moves_left(u)),
        unit_hits: |v, d| each(&d.units, |u| v.unit_hits(u)),
        is_walker: |v, d| each(&d.units, |u| v.is_walker(u)),
        is_walker_in_stack: |v, d| each(&d.units, |u| v.is_walker_in_stack(u)),
        unit_has_ability: |v, d| two(&d.units, &abilities(v), |u, a| v.unit_has_ability(u, a)),
        unit_can_meld: |v, d| each(&d.units, |u| v.unit_can_meld(u)),
        unit_is_healer: |v, d| each(&d.units, |u| v.unit_is_healer(u)),
        unit_has_flag: |v, d| each(&d.units, |u| v.unit_has_flag(u, f4x_core::rules::unit_flag::UnitFlag::Flies)),
        unit_is_settler: |v, d| each(&d.units, |u| v.unit_is_settler(u)),
        unit_is_ship_or_flier: |v, d| each(&d.units, |u| v.unit_is_ship_or_flier(u)),
        seen_units_of: |v, d| each(&d.players, |p| v.seen_units_of(p)),
        unit_has_magical_weapon: |v, d| each(&d.units, |u| v.unit_has_magical_weapon(u)),
        unit_mobility: |v, d| each(&d.units, |u| v.unit_mobility(u)),
        party_mobility: |v, d| party(d, |p| v.party_mobility(p)),
        unit_power: |v, d| each(&d.units, |u| v.unit_power(u)),
        unit_power_with_spell: |v, d| two(&d.units, &some(&d.spells, 20), |u, s| v.unit_power_with_spell(u, s)),
        global_sway: |v, d| two(&d.units, &some(&d.spells, 40), |u, s| v.global_sway(u, s, v.me())),
        city_ore_veins: |v, d| two(&d.cities, &features(v), |c, f| v.city_ore_veins(c, f)),
        city_ore_halves: |v, d| two(&d.cities, &features(v), |c, f| v.city_ore_halves(c, f)),
        count_in_city: |v, d| two(&d.cities, &counts(v), |c, k| v.count_in_city(c, k)),
        unit_has_order: |v, d| each(&d.units, |u| v.unit_has_order(u)),
        unit_destination: |v, d| each(&d.units, |u| v.unit_destination(u)),
        nodes: |v, _| plain(v.nodes()),
        unit_builds_road: |v, d| each(&d.units, |u| v.unit_builds_road(u)),
        unit_order: |v, d| each(&d.units, |u| v.unit_order(u)),
        road_possible: |v, d| each(&d.squares, |at| v.road_possible(at)),
        has_road: |v, d| each(&d.squares, |at| v.has_road(at)),
        path: |v, d| party(d, |p| each(&d.far, |to| v.path(p, to))),
        way: |v, d| party(d, |p| each(&d.far, |to| p.first().and_then(|&u| v.own_position(u)).and_then(|from| v.way(p, from, to)))),
        passengers_of: |v, d| each(&d.units, |u| v.passengers_of(u)),
        unit_food: |v, d| each(&d.units, |u| v.unit_food(u)),
        food_of: |v, d| party(d, |p| v.food_of(p)),
        city_race: |v, d| each(&d.cities, |c| v.city_race(c)),
        my_race: |v, _| plain(v.my_race()),
        city_buildings: |v, d| each(&d.cities, |c| v.city_buildings(c)),
        city_production: |v, d| each(&d.cities, |c| v.city_production(c)),
        can_build: |v, d| two(&d.cities, &items(v), |c, i| v.can_build(c, i)),
        valid_queue: |v, d| each(&d.cities, |c| v.valid_queue(c, &items(v))),
        city_queue: |v, d| each(&d.cities, |c| v.city_queue(c)),
        item_cost: |v, d| two(&d.cities, &items(v), |c, i| v.item_cost(c, i)),
        city_economy_idle: |v, d| each(&d.cities, |c| v.city_economy_idle(c)),
        city_economy_with_building: |v, d| two(&d.cities, &some(&buildings(v), 8), |c, b| v.city_economy_with_building(c, b)),
        production_remaining: |v, d| each(&d.cities, |c| v.production_remaining(c)),
        buy_cost: |v, d| each(&d.cities, |c| v.buy_cost(c)),
        city_economy: |v, d| each(&d.cities, |c| v.city_economy(c)),
        my_city_output: |v, d| each(&d.cities, |c| v.my_city_output(c)),
        strength: |v, d| each(&d.players, |p| v.strength(p)),
        city_economy_with_spell: |v, d| two(&d.cities, &some(&d.spells, 30), |c, s| v.city_economy_with_spell(c, s)),
        city_starting_xp: |v, d| each(&d.cities, |c| v.city_starting_xp(c, None)),
        city_economy_under: |v, d| two(&d.cities, &some(&d.spells, 30), |c, s| v.city_economy_under(c, s, v.me())),
        city_economy_without: |v, d| two(&d.cities, &some(&d.spells, 30), |c, s| v.city_economy_without(c, s, v.me())),
        farming_headroom: |v, _| plain(v.farming_headroom()),
        garrison: |v, d| each(&d.squares, |at| v.garrison(at)),
        difficulty: |v, _| plain(v.difficulty()),
        war_wish_against: |v, d| each(&d.players, |p| v.war_wish_against(p)),
        diplomacy_is_over: |v, _| plain(v.diplomacy_is_over()),
        may_start_war_on: |v, d| each(&d.players, |p| v.may_start_war_on(p)),
        cities_to_keep_off: |v, _| plain(v.cities_to_keep_off()),
        settings: |v, _| plain(v.settings()),
        land_size: |v, _| plain(v.land_size()),
        city_allowance: |v, _| plain(v.city_allowance()),
        trespassers: |v, _| plain(v.trespassers()),
        diagonal_extra_cost: |v, _| plain(v.diagonal_extra_cost()),
        explored: |v, d| each(&d.squares, |at| v.explored(at)),
        unexplored_near: |v, d| each(&d.squares, |at| v.unexplored_near(at, HalfInt::from_int(2))),
        explored_share: |v, _| each(&[Plane::Arcanus, Plane::Myrror], |p| v.explored_share(p)),
        sees: |v, d| each(&d.squares, |at| v.sees(at)),
        square_change: |v, d| two(&d.spells, &some(&d.squares, 20), |s, at| v.square_change(s, at)),
        fortress_change: |v, d| two(&d.spells, &d.cities, |s, c| v.fortress_change(s, c)),
        city_economy_supposing: |v, d| each(&d.cities, |c| v.city_economy_supposing(c, frozen(v))),
        power_change: |v, _| plain(v.power_change(frozen(v))),
        node_power_after: |v, d| plain(v.nodes().iter().map(|n| {
            d.spells.iter().filter_map(|&s| v.square_change(s, n.pos)).map(|c| v.node_power_after(n, &c)).collect::<Vec<_>>()
        }).collect::<Vec<_>>()),
        roads_to_enchant: |v, d| each(&d.squares, |at| v.roads_to_enchant(at)),
        strike_preview: |v, d| two(&some(&d.spells, 40), &targets(d), |s, t| v.strike_preview(s, Some(t))),
        known_cities: |v, _| plain(v.known_cities()),
        is_fortress_city: |v, d| each(&d.cities, |c| v.is_fortress_city(c)),
        city_at: |v, d| each(&d.squares, |at| v.city_at(at)),
        wild_spares: |v, d| party(d, |p| each(&d.players, |who| v.wild_spares(p, who))),
        city_owner: |v, d| each(&d.cities, |c| v.city_owner(c)),
        city_report: |v, d| each(&d.cities, |c| v.city_report(c)),
        city_specials: |v, d| each(&d.cities, |c| v.city_specials(c)),
        site_specials: |v, d| each(&d.squares, |at| v.site_specials(at)),
        map_size: |v, _| plain(v.map_size()),
        min_city_distance: |v, _| plain(v.min_city_distance()),
        max_city_size: |v, _| plain(v.max_city_size()),
        tile_limit: |v, d| each(&d.squares, |at| v.tile_limit(at)),
        max_tile: |v, _| plain(v.max_tile()),
        is_garrison: |v, d| each(&d.units, |u| v.is_garrison(u)),
        max_battle_side: |v, _| plain(v.max_battle_side()),
        hostile_at: |v, d| each(&d.squares, |at| v.hostile_at(at)),
        enemies_near: |v, d| each(&d.squares, |at| v.enemies_near(at, 4)),
        foes_near: |v, d| each(&d.squares, |at| v.foes_near(at, 4)),
        terrain_class: |v, d| each(&d.squares, |at| v.terrain_class(at)),
        has_river: |v, d| each(&d.squares, |at| v.has_river(at)),
        node_power: |v, _| plain(v.nodes().iter().map(|n| v.node_power(n)).collect::<Vec<_>>()),
        is_corrupted: |v, d| each(&d.squares, |at| v.is_corrupted(at)),
        volcano_owner: |v, d| each(&d.squares, |at| v.volcano_owner(at)),
        change_terrain_result: |v, d| each(&d.squares, |at| v.change_terrain_result(at)),
        transmute_result: |v, d| each(&d.squares, |at| v.transmute_result(at)),
        city_ore_weapons: |v, d| each(&d.cities, |c| v.city_ore_weapons(c)),
        has_enchanted_road: |v, d| each(&d.squares, |at| v.has_enchanted_road(at)),
        in_node: |v, d| each(&d.squares, |at| v.in_node(at)),
        has_lair: |v, d| each(&d.squares, |at| v.has_lair(at)),
        lair_sites: |v, _| plain(v.lair_sites()),
        lair_apparent: |v, d| each(&d.squares, |at| v.lair_apparent(at)),
        towers: |v, _| plain(v.towers()),
        can_shift_plane: |v, d| party(d, |p| v.can_shift_plane(p)),
        vacant_zones: |v, _| plain(v.vacant_zones()),
        lair_guards: |v, d| each(&d.squares, |at| v.lair_guards(at)),
        can_found_city: |v, d| each(&d.squares, |at| v.can_found_city(at)),
        shift: |v, d| each(&d.squares, |at| v.shift(at, 1, 1)),
        distance: |v, d| two(&d.far, &d.squares, |a, b| v.distance(a, b)),
        can_reach: |v, d| party(d, |p| each(&d.far, |to| v.can_reach(p, to))),
        can_plan_to: |v, d| party(d, |p| each(&d.far, |to| v.can_plan_to(p, to))),
        reachable: |v, d| party(d, |p| sorted(v.reachable(p))),
        reachable_from: |v, d| party(d, |p| p.first().and_then(|&u| v.own_position(u)).map(|from| sorted(v.reachable_from(p, from)))),
        reaches_any: |v, d| party(d, |p| v.reaches_any(p, &d.far)),
        unreached_region: |v, d| party(d, |p| v.unreached_region(p, &d.far).map(sorted)),
        reach_signature: |v, d| party(d, |p| v.reach_signature(p)),
        spell: |v, d| each(&d.spells, |s| v.spell(s).num),
        knows: |v, d| each(&d.players, |p| v.knows(p)),
        told: |v, _| plain(v.told(&Event::ShipLanded { player: v.me(), units: 1, at: Position { plane: Plane::Arcanus, x: 0, y: 0 } })),
        wizards_known: |v, _| plain(v.wizards_known()),
        is_wizard: |v, d| each(&d.players, |p| v.is_wizard(p)),
        contacts: |v, _| plain(v.contacts()),
        partners: |v, _| plain(v.partners()),
        strength_of: |v, d| each(&d.players, |p| v.strength_of(p)),
        astrology: |v, _| plain(v.astrology()),
        power_history: |v, d| each(&d.players, |p| v.power_history(p)),
        mirror: |v, d| each(&d.players, |p| v.mirror(p).map(|m| (
            (m.name(), m.portrait(), m.banner(), m.books(), m.books_in(Realm::Life), m.retorts()),
            (m.retort_stat(Stat::Melee, 1), m.fame(), m.personality(), m.objective(), m.treasury(), m.heroes(), m.treaty()),
        ))),
        globals_of: |v, d| each(&d.players, |p| v.globals_of(p)),
        cities_found_of: |v, d| each(&d.players, |p| v.cities_found_of(p)),
        is_banished: |v, d| each(&d.players, |p| v.is_banished(p)),
        treaty_between: |v, d| two(&d.players, &d.players, |a, b| v.treaty_between(a, b)),
        explored_squares: |v, _| plain(v.explored_squares()),
        map_news: |v, d| each(&d.players, |p| v.map_news(p)),
        worth: |v, d| each(&d.players, |p| goods().into_iter().map(|g| v.worth(p, g)).collect::<Vec<_>>()),
        spell_worth: |v, d| two(&d.players, &some(&d.spells, 40), |p, s| v.spell_worth(p, s)),
        can_hand_over: |v, d| two(&d.players, &d.players, |a, b| goods().into_iter().map(|g| v.can_hand_over(a, b, g)).collect::<Vec<_>>()),
        giveable_unit: |v, d| two(&d.players, &d.units, |p, u| v.giveable_unit(p, v.serial_of(u))),
        my_lot_units: |v, d| each(&d.mine, |u| v.lot_of(u).map(|l| v.my_lot_units(l))),
        lot_of: |v, d| each(&d.units, |u| v.lot_of(u)),
        giveable_hero: |v, d| two(&d.players, &d.units, |p, u| v.giveable_hero(p, v.serial_of(u))),
        proposal_allowed: |v, d| two(&d.players, &d.players, |a, b| [ProposalKind::Pact, ProposalKind::Alliance, ProposalKind::Peace].map(|k| v.proposal_allowed(a, b, k))),
        war_age: |v, d| two(&d.players, &d.players, |a, b| v.war_age(a, b)),
        race_of_player: |v, d| each(&d.players, |p| v.race_of_player(p)),
        trade_goods: |v, d| two(&d.players, &d.players, |a, b| KINDS.map(|k| v.trade_goods(a, b, k))),
        upkeep_shortfall: |v, _| plain(v.upkeep_shortfall()),
        treasury_shortfall: |v, _| plain(v.treasury_shortfall()),
        item_overflow: |v, d| plain(v.item_overflow(&d.mine)),
        trespass_choices: |v, _| plain(v.trespass_choices()),
        bound_by_treaty: |v, d| each(&d.players, |p| v.bound_by_treaty(p)),
        is_call_to_arms: |v, _| plain(v.proposals_to_me().into_iter().map(|p| v.is_call_to_arms(p)).collect::<Vec<_>>()),
        my_proposals: |v, _| plain(v.my_proposals()),
        time_stopper: |v, _| plain(v.time_stopper()),
        in_battle: |v, _| plain(v.in_battle()),
        spell_has_hook: |v, d| each(&d.spells, |s| v.spell_has_hook(s, "x")),
        spell_has_target: |v, d| each(&d.spells, |s| v.spell_has_target(s)),
        is_cut_off: |v, d| party(d, |p| each(&d.far, |to| v.is_cut_off(p, to))),
        why_no_path: |v, d| party(d, |p| each(&d.far, |to| v.why_no_path(p, to))),
        blocker_at: |v, d| party(d, |p| each(&d.squares, |to| v.blocker_at(p, to))),
        attackers_reaching: |v, d| party(d, |p| each(&d.squares, |to| v.attackers_reaching(p, to))),
        can_attack_onto: |v, d| party(d, |p| each(&d.squares, |to| v.can_attack_onto(p, to))),
        task_destination: |v, d| each(&d.units, |u| v.task_destination(u)),
        room_at: |v, d| each(&d.squares, |at| v.room_at(at, 1)),
        ship_room: |v, d| each(&d.units, |u| v.ship_room(u)),
        is_bridge: |v, d| each(&d.units, |u| v.is_bridge(u)),
        hero_slots: |v, d| each(&d.units, |u| v.hero_slots(u)),
        carried: |v, d| each(&d.units, |u| v.carried(u)),
        hero_mana: |v, d| each(&d.units, |u| v.hero_mana(u)),
        owner_of: |v, d| each(&d.units, |u| v.owner_of(u)),
        sold_this_turn: |v, d| each(&d.cities, |c| v.sold_this_turn(c)),
        sale_price: |v, d| two(&d.cities, &buildings(v), |c, b| v.sale_price(c, b)),
        has_gate: |v, d| each(&d.squares, |at| v.has_gate(at, "earth_gate")),
        planar_seal_active: |v, _| plain(v.planar_seal_active()),
        known_army_at: |v, d| each(&d.squares, |at| v.known_army_at(at)),
        item_worth: |v, d| plain(d.units.iter().flat_map(|&u| v.carried(u)).map(|(_, i)| v.item_worth(&i)).collect::<Vec<_>>()),
    )
}

/// The answers that show more than the player sees, by decision: a player's whole strength from the tally
/// (4 December 2026), and an unseen lair's stored apparent strength (until task 851).
const BY_DECISION: [&str; 3] = ["strength", "strength_of", "lair_apparent"];

/// The names of the public queries of `PlayerView`, read from its source.
fn offered() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for source in [
        include_str!("../../src/player/view.rs"),
        include_str!("../../src/player/view/knowledge.rs"),
        include_str!("../../src/player/view/turn.rs"),
    ] {
        let mut inside = false;
        for line in source.lines() {
            if line.starts_with("impl") {
                inside = line.contains("PlayerView");
            }
            if let Some(rest) = line.strip_prefix("    pub fn ").filter(|_| inside) {
                let name = rest.split(['(', '<']).next().unwrap_or_default();
                names.insert(name.to_string());
            }
        }
    }
    names.remove("new");
    names
}

#[test]
fn every_query_of_the_view_is_asked_by_the_hidden_change_test() {
    let asked: BTreeSet<String> = queries().iter().map(|q| q.0.to_string()).collect();
    assert_eq!(asked.len(), queries().len(), "a query is listed twice");
    let offered = offered();
    assert!(!offered.is_empty());
    let missing: Vec<_> = offered.difference(&asked).collect();
    assert!(
        missing.is_empty(),
        "queries of the view not in the list of this test: {missing:?}"
    );
    let gone: Vec<_> = asked.difference(&offered).collect();
    assert!(
        gone.is_empty(),
        "in the list, but no queries of the view: {gone:?}"
    );
}

fn terrain(w: &Table, at: Position) -> Option<f4x_core::map::TerrainId> {
    w.map()?.plane(at.plane).get(at.x as i32, at.y as i32)
}

fn is_land(w: &Table, at: Position) -> bool {
    let class = w.economy().terrain_class_at(at);
    class.is_some_and(|c| c != f4x_def::map::TerrainClass::Ocean)
}

/// Squares of my own surroundings that I do not see, those I have explored first.
fn dark(w: &Table, me: PlayerId, land: bool) -> Vec<Position> {
    let v = PlayerView::new(w, me);
    let from = v.my_cities().first().map(|c| c.1);
    let (width, height) = v.map_size().unwrap_or((0, 0));
    let mut found = Vec::new();
    for plane in [Plane::Arcanus, Plane::Myrror] {
        for y in 0..height {
            for x in 0..width {
                let at = Position { x, y, plane };
                let dry = is_land(w, at);
                if dry == land && !v.sees(at) && w.units().units_at(at).is_empty() {
                    let far = from.and_then(|f| v.distance(f, at)).unwrap_or(u32::MAX);
                    found.push((!v.explored(at), far, at));
                }
            }
        }
    }
    found.sort_by_key(|&(dark, far, at)| (dark, far, at.y, at.x));
    found.into_iter().map(|f| f.2).collect()
}

/// A square the player has never seen, near its city.
fn unknown(w: &Table, me: PlayerId, land: bool) -> Option<Position> {
    let v = PlayerView::new(w, me);
    dark(w, me, land).into_iter().find(|&at| !v.explored(at))
}

fn soldier(w: &Table) -> f4x_core::rules::UnitId {
    let city = w.content().rules.units.iter();
    let mut foot = city.filter(|(_, d)| {
        d.hero.is_none()
            && d.stats
                .get(&Stat::Melee)
                .is_some_and(|m| *m > HalfInt::ZERO)
    });
    foot.next().expect("a unit that fights").0
}

fn hidden_units(w: &Table, me: PlayerId, other: PlayerId) -> Vec<(Entity, Position)> {
    let v = PlayerView::new(w, me);
    let units = w.units();
    let all = units.player_units(other).into_iter();
    let placed = all.filter_map(|u| Some((u, units.unit_position(u)?)));
    placed.filter(|&(_, at)| !v.sees(at)).collect()
}

fn hidden_city(w: &Table, me: PlayerId, other: PlayerId) -> Option<(Entity, Position)> {
    let v = PlayerView::new(w, me);
    let mut cities = w.economy().cities_of(other).into_iter();
    cities.find(|&(_, at)| !v.sees(at) && !v.explored(at))
}

/// Makes a change that `me` cannot see, and says on which squares; `None` where the world has no place for it.
type Change = fn(&mut Table, PlayerId, PlayerId) -> Option<Vec<Position>>;

const CHANGES: &[(&str, Change)] = &[
    ("an enemy stack stands under the fog", |w, me, other| {
        let at = *dark(w, me, true).first()?;
        let kind = soldier(w);
        for _ in 0..3 {
            w.spawn_unit(other, at, kind);
        }
        Some(vec![at])
    }),
    ("an enemy stands on land never seen", |w, me, other| {
        let at = unknown(w, me, true)?;
        let kind = soldier(w);
        w.spawn_unit(other, at, kind);
        Some(vec![at])
    }),
    ("an unseen enemy unit has moved", |w, me, other| {
        let (unit, from) = *hidden_units(w, me, other).first()?;
        let to = *dark(w, me, true).get(1)?;
        w.cheat_move_unit(unit, to);
        Some(vec![from, to])
    }),
    ("an unseen enemy unit is gone", |w, me, other| {
        let (unit, from) = *hidden_units(w, me, other).first()?;
        w.cheat_remove_unit(unit);
        Some(vec![from])
    }),
    ("an unseen city builds something else", |w, me, other| {
        let (city, at) = hidden_city(w, me, other)?;
        w.scenario_clear_production(city);
        w.apply(Command::SetProduction {
            city,
            item: ProductionItem::Housing,
        });
        Some(vec![at])
    }),
    (
        "an unseen city has another building and more people",
        |w, me, other| {
            let (city, at) = hidden_city(w, me, other)?;
            let has = w.city_buildings(city);
            let new = w
                .content()
                .rules
                .buildings
                .iter()
                .map(|b| b.0)
                .find(|b| !has.contains(b))?;
            w.scenario_set_building(city, new, true);
            w.scenario_set_citizens(city, 9);
            Some(vec![at])
        },
    ),
    (
        "a stranger founds a city on land never seen",
        |w, me, other| {
            // A city nearer than two areas would share land with the player's own, which is felt there.
            let apart = 2 * w.content().rules.config.city.area_radius + 1;
            let v = PlayerView::new(w, me);
            let homes: Vec<_> = v.my_cities().iter().map(|c| c.1).collect();
            let clear = |at| {
                homes
                    .iter()
                    .all(|&h| v.distance(h, at).is_none_or(|d| d > apart))
            };
            let mut places = dark(w, me, true).into_iter();
            let at = places.find(|&at| !v.explored(at) && clear(at))?;
            w.scenario_found_city(other, at, "Hidden", None, 4);
            Some(vec![at])
        },
    ),
    ("a lair never seen is gone", |w, me, _| {
        let v = PlayerView::new(w, me);
        let at = w
            .economy()
            .lairs()
            .into_iter()
            .map(|l| l.pos)
            .find(|&at| !v.explored(at))?;
        w.cheat_remove_lair(at).then(|| vec![at])
    }),
    (
        "a stranger has other mana, research and spells",
        |w, me, other| {
            if w.have_met(me, other) {
                return None;
            }
            let purse = w.treasury_mut(other)?;
            purse.mana += HalfInt::from_int(777);
            purse.gold += HalfInt::from_int(333);
            let known = |s: SpellId| w.wizard(other).is_some_and(|z| z.knows(s));
            let new: Vec<_> = w
                .content()
                .rules
                .spells
                .iter()
                .map(|s| s.0)
                .filter(|&s| !known(s))
                .take(5)
                .collect();
            for &s in &new {
                w.cheat_learn_spell(other, s);
            }
            w.scenario_set_casting_skill(other, 200);
            Some(Vec::new())
        },
    ),
    ("land never seen is another terrain", |w, me, _| {
        let at = unknown(w, me, true)?;
        let was = terrain(w, at)?;
        let v = PlayerView::new(w, me);
        let squares: Vec<_> = v.my_cities().iter().map(|c| c.1).collect();
        let new = squares
            .iter()
            .filter_map(|&s| terrain(w, s))
            .find(|&t| t != was)?;
        w.scenario_set_terrain(at, new);
        Some(vec![at])
    }),
    ("land never seen is water", |w, me, _| {
        let at = unknown(w, me, true)?;
        let water = terrain(w, *dark(w, me, false).first()?)?;
        w.scenario_set_terrain(at, water);
        Some(vec![at])
    }),
    ("an enemy is on water under the fog", |w, me, other| {
        let at = *dark(w, me, false).first()?;
        let kind = soldier(w);
        w.spawn_unit(other, at, kind);
        Some(vec![at])
    }),
    ("land never seen has a road and a river", |w, me, _| {
        let at = unknown(w, me, true)?;
        w.scenario_set_road(at, true);
        w.cheat_set_river(at, true);
        Some(vec![at])
    }),
    ("an enemy in sight has other orders", |w, me, other| {
        let v = PlayerView::new(w, me);
        let unit = *v.seen_units_of(other).first()?;
        let from = v.seen_position(unit)?;
        let to = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, -1)]
            .into_iter()
            .filter_map(|(dx, dy)| v.shift(from, dx, dy))
            .collect::<Vec<_>>();
        w.scenario_set_moves_left(unit, HalfInt::ZERO);
        for to in to {
            w.apply(Command::GoTo {
                units: vec![unit],
                to,
            });
            if w.unit_order(unit).is_some() {
                return Some(Vec::new());
            }
        }
        None
    }),
];

/// An enemy stands beside the city of `me`, so that the view has another's unit to tell of.
fn watched(w: &mut Table, me: PlayerId, other: PlayerId) {
    let kind = soldier(w);
    let v = PlayerView::new(w, me);
    let home = v.my_cities().first().map(|c| c.1);
    let free = home.into_iter().flat_map(|at| {
        [(2, 0), (0, 2), (-2, 0), (0, -2), (1, 1), (-1, -1)]
            .into_iter()
            .map(move |(dx, dy)| (at, dx, dy))
    });
    let at = free
        .filter_map(|(at, dx, dy)| v.shift(at, dx, dy))
        .find(|&at| v.sees(at) && is_land(w, at) && w.units().units_at(at).is_empty());
    if let Some(at) = at {
        w.spawn_unit(other, at, kind);
    }
}

fn all_worlds() -> Vec<(String, Table)> {
    let mut all = worlds();
    all.extend(mod_worlds("warlord"));
    all
}

#[test]
fn what_a_player_cannot_see_changes_no_answer_of_its_view() {
    let mut told: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut made: BTreeSet<&str> = BTreeSet::new();
    let cases = all_worlds().len();
    let found = f4x_def::testdir::par_map(&(0..cases).collect::<Vec<_>>(), |&n| {
        let mut leaks = Vec::new();
        let mut made = BTreeSet::new();
        for (c, &(change, make)) in CHANGES.iter().enumerate() {
            let players = all_worlds().swap_remove(n).1.wizards();
            // The quick run takes the players in turn, a deep one asks them all.
            let turn = (n + c) % players.len();
            let asked = players.iter().enumerate();
            let asked = asked.filter(|&(i, _)| i == turn || f4x_def::testdir::deep());
            for (_, &me) in asked {
                let Some(&other) = players.iter().find(|&&p| p != me) else {
                    continue;
                };
                let (name, mut before) = all_worlds().swap_remove(n);
                let (_, mut after) = all_worlds().swap_remove(n);
                watched(&mut before, me, other);
                watched(&mut after, me, other);
                let Some(squares) = make(&mut after, me, other) else {
                    continue;
                };
                for w in [&before, &after] {
                    let v = PlayerView::new(w, me);
                    assert!(
                        squares.iter().all(|&at| !v.sees(at)),
                        "{name}: {change} is seen"
                    );
                }
                made.insert(change);
                let domain = Domain::of(&before, me, &squares);
                let (was, is) = (PlayerView::new(&before, me), PlayerView::new(&after, me));
                for &(query, ask) in queries() {
                    let (a, b) = (ask(&was, &domain), ask(&is, &domain));
                    if a != b && !BY_DECISION.contains(&query) {
                        let line = a.lines().zip(b.lines()).find(|(x, y)| x != y);
                        let cut = |s: &str| s.chars().take(160).collect::<String>();
                        let line = line.map(|(x, y)| (cut(x), cut(y)));
                        leaks.push((query, format!("{change} ({name}, {me:?}): {line:?}")));
                    }
                }
            }
        }
        (leaks, made)
    });
    for (leaks, changes) in found {
        made.extend(changes);
        for (query, how) in leaks {
            told.entry(query).or_default().insert(how);
        }
    }
    let idle: Vec<_> = CHANGES
        .iter()
        .map(|c| c.0)
        .filter(|c| !made.contains(c))
        .collect();
    assert!(idle.is_empty(), "no world has a place for: {idle:?}");
    let text: Vec<String> = told
        .iter()
        .map(|(q, how)| {
            format!(
                "{q}: {} times, as {}",
                how.len(),
                how.iter()
                    .map(|h| h.split(" (").next().unwrap_or(h))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
                    .join(", ")
                    + ": "
                    + how.first().map_or("", |h| h)
            )
        })
        .collect();
    assert!(
        text.is_empty(),
        "the view tells what the player cannot see:\n{}",
        text.join("\n")
    );
}
