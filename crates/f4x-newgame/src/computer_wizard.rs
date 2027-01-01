//! How the computer wizards are made, after the original's `Init_Computer_Players_Wizard_Profile`
//! (differences: `docs/game-settings.md` 4.8).

use f4x_core::rules::{Realm, Rules};
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::{
    all_retorts, preset_build_of, retort_available, retort_cost, retort_excluded, retort_in_game,
    WizardBuild,
};
use f4x_core::world::rng::GameRng;
use f4x_core::world::setting::score_option::StartPlanes;
use f4x_core::world::setting::{GameSettings, WizardWay};
use f4x_core::world::World;

const NATURE: Realm = Realm::Nature;
const SORCERY: Realm = Realm::Sorcery;
const CHAOS: Realm = Realm::Chaos;
const LIFE: Realm = Realm::Life;
const DEATH: Realm = Realm::Death;

const REALMS: &[Realm] = &[LIFE, DEATH, CHAOS, NATURE, SORCERY];

fn book_cap(world: &World) -> u8 {
    world.settings().wizards.max_books_per_realm
}

fn book_total(b: &WizardBuild) -> u8 {
    b.books.values().sum()
}

fn drop_unavailable(rules: &Rules, b: &mut WizardBuild) {
    let books = b.books.clone();
    b.retorts.retain(|&r| retort_available(rules, r, &books));
    for r in b.retorts.clone() {
        if retort_excluded(rules, r, &b.retorts) {
            b.retorts.remove(&r);
        }
    }
}

/// Arcanus and Myrror wizard counts differ by at most two and one.
pub(crate) fn myrran_range(total: usize) -> (usize, usize) {
    (total.saturating_sub(2).div_ceil(2), total.div_ceil(2))
}

/// The people of a new game, and how many of them start on Myrror.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Humans {
    pub count: usize,
    pub myrrans: usize,
}

impl Humans {
    /// Whether the computer wizards take Myrror for the people's plane: most of them start there.
    pub(crate) fn on_myrror(self) -> bool {
        self.myrrans * 2 > self.count
    }

    /// The rules count one human. What is left of their range for the computers, where there are more.
    pub(crate) fn rest_of(self, (least, most): (usize, usize)) -> (usize, usize) {
        let one = usize::from(self.on_myrror());
        let rest = |n: usize| (n + one).saturating_sub(self.myrrans);
        (rest(least), rest(most))
    }
}

/// The fewest and the most Myrran wizards, the humans counted, that the options of the game and its size allow.
pub(crate) fn myrrans_asked(world: &World, total: usize, humans: Humans) -> (usize, usize) {
    let others = total.saturating_sub(humans.count.max(1));
    let (least, most) = match world.option_rules().start_planes {
        None if world
            .content()
            .rules
            .config
            .scratch_wizards
            .myrran_by_change =>
        {
            usual_myrrans(world, total, humans)
        }
        None => return myrran_range(total),
        Some(StartPlanes::Even) if humans.on_myrror() => (others / 2, others / 2),
        Some(StartPlanes::Even) => (others.div_ceil(2), others.div_ceil(2)),
        Some(StartPlanes::HumanAlone) if humans.on_myrror() => (0, 0),
        Some(StartPlanes::HumanAlone) => (others, others),
        Some(StartPlanes::Together) if humans.on_myrror() => (others, others),
        Some(StartPlanes::Together) => (0, 0),
        Some(StartPlanes::Inverted) => {
            let (least, most) = usual_myrrans(world, total, humans);
            (others.saturating_sub(most), others.saturating_sub(least))
        }
    };
    (least + humans.myrrans, most + humans.myrrans)
}

/// Whether the wizards are changed until the share of the planes fits, whatever way they were made.
pub(super) fn planes_are_balanced(world: &World) -> bool {
    world.option_rules().start_planes.is_some()
        || world
            .content()
            .rules
            .config
            .scratch_wizards
            .myrran_by_change
}

/// The same without an option, the humans not counted: the table of the wizards made from nothing, where it has
/// the size of the game.
fn usual_myrrans(world: &World, total: usize, humans: Humans) -> (usize, usize) {
    let rows = &world.content().rules.config.scratch_wizards.myrran;
    if let Some(row) = rows.iter().find(|m| usize::from(m.wizards) == total) {
        let (least, most) = if humans.on_myrror() {
            row.human
        } else {
            row.human_not
        };
        return humans.rest_of((least.into(), most.into()));
    }
    let (least, most) = myrran_range(total);
    let rest = |n: usize| n.saturating_sub(humans.myrrans);
    (rest(least), rest(most))
}

pub(crate) fn balance_planes(
    world: &mut World,
    builds: &mut [WizardBuild],
    humans: Humans,
    total: usize,
    picks: u8,
    ban: bool,
    rng: &mut GameRng,
) {
    let retort = world.content().rules.config.targets.myrran_retort;
    let myrran = |b: &WizardBuild| b.retorts.contains(&retort);
    let (least, most) = myrrans_asked(world, total, humans);
    let count =
        |builds: &[WizardBuild]| builds.iter().filter(|b| myrran(b)).count() + humans.myrrans;
    while count(builds) < least {
        let ordinary: Vec<usize> = (0..builds.len()).filter(|&k| !myrran(&builds[k])).collect();
        if ordinary.is_empty() {
            break;
        }
        let k = ordinary[rng.roll(ordinary.len() as u32) as usize - 1];
        for _ in 0..3 {
            let total = u32::from(book_total(&builds[k]));
            if total <= 1 {
                break;
            }
            let mut r = rng.roll(total);
            for &realm in REALMS {
                let n = u32::from(builds[k].books_in(realm));
                if r <= n {
                    if let Some(b) = builds[k].books.get_mut(&realm) {
                        *b -= 1;
                    }
                    break;
                }
                r -= n;
            }
        }
        builds[k].books.retain(|_, n| *n > 0);
        builds[k].retorts.insert(retort);
        drop_unavailable(&world.content().rules, &mut builds[k]);
    }
    while count(builds) > most {
        let myrrans: Vec<usize> = (0..builds.len()).filter(|&k| myrran(&builds[k])).collect();
        if myrrans.is_empty() {
            break;
        }
        let k = myrrans[rng.roll(myrrans.len() as u32) as usize - 1];
        builds[k].retorts.remove(&retort);
        refill(world, &mut builds[k], picks, ban, rng);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make(
    world: &mut World,
    presets: &[f4x_core::rules::WizardDef],
    settings: &GameSettings,
    taken: &mut Vec<u16>,
    count: usize,
    humans: Humans,
    fallback: &dyn Fn(usize) -> WizardBuild,
    rng: &mut GameRng,
) -> Vec<WizardBuild> {
    let rules = settings.ai.wizards;
    if rules.way == WizardWay::Scratch
        && !world
            .content()
            .rules
            .config
            .scratch_wizards
            .focused
            .options
            .is_empty()
    {
        let mut builds = scratch::make_all(
            world, presets, settings, taken, count, humans, fallback, rng,
        );
        if planes_are_balanced(world) {
            let wizards = usize::from(settings.basic.opponents) + 1;
            let (picks, ban) = (settings.wizards.picks.ai, settings.rules.ban_life_and_death);
            balance_planes(world, &mut builds, humans, wizards, picks, ban, rng);
        }
        return builds;
    }
    let picks = settings.wizards.picks.ai;
    let ban = settings.rules.ban_life_and_death;
    let ids: Vec<u16> = presets.iter().map(|w| w.num).collect();
    let retort = world.content().rules.config.targets.myrran_retort;
    let myran = |id: u16| {
        preset_build_of(presets, id, settings.world.heroes_enabled)
            .is_some_and(|b| b.retorts.contains(&retort))
    };

    let mut builds: Vec<WizardBuild> = Vec::new();
    let mut myrrans = humans.myrrans;
    let wizards = usize::from(settings.basic.opponents) + 1;
    let (_, most) = myrrans_asked(world, wizards, humans);
    let asked = planes_are_balanced(world);
    for i in 0..count {
        let free: Vec<&u16> = ids
            .iter()
            .filter(|id| !taken.contains(id))
            .filter(|id| !(rules.myrran_rule && myrrans >= most && myran(**id)))
            .collect();
        if free.is_empty() {
            builds.push(fallback(i));
            continue;
        }
        let id = *free[rng.roll(free.len() as u32) as usize - 1];
        let Some(build) = preset_build_of(presets, id, settings.world.heroes_enabled) else {
            builds.push(fallback(i));
            continue;
        };
        taken.push(id);
        let mut build = build;
        fit_books(world, &mut build);
        if build.retorts.contains(&retort) {
            myrrans += 1;
        }
        builds.push(build);
    }

    if rules.way == WizardWay::Ready {
        if asked {
            balance_planes(world, &mut builds, humans, wizards, picks, ban, rng);
        }
        return builds;
    }

    if rules.consolidate_percent > 0 {
        let pairs: &[(Realm, Realm)] = &world.content().rules.config.mergeable_realms;
        for b in &mut builds {
            if rng.roll(100) > u32::from(rules.consolidate_percent) {
                continue;
            }
            for &(first, second) in pairs {
                let (x, y) = (b.books_in(first), b.books_in(second));
                if x == 0 || y == 0 {
                    continue;
                }
                let (to, from) = if rng.roll(2) == 1 {
                    (first, second)
                } else {
                    (second, first)
                };
                let sum = (x + y).min(book_cap(world));
                b.books.insert(to, sum);
                b.books.remove(&from);
            }
            drop_unavailable(&world.content().rules, b);
        }
    }

    let (dice, sides) = rules.erasure_dice;
    if dice > 0 && sides > 0 {
        for b in &mut builds {
            let pips: u32 = (0..dice).map(|_| rng.roll(u32::from(sides))).sum();
            for _ in 0..pips {
                let t = rng.roll(6) as usize;
                if t <= 5 {
                    let realm = REALMS[t - 1];
                    if b.books_in(realm) > 1 {
                        if let Some(n) = b.books.get_mut(&realm) {
                            *n -= 1;
                        }
                    }
                } else {
                    b.retorts.clear();
                }
            }
            drop_unavailable(&world.content().rules, b);
        }
    }

    balance_planes(world, &mut builds, humans, wizards, picks, ban, rng);

    for b in &mut builds {
        refill(world, b, picks, ban, rng);
        b.preset = true;
    }
    builds
}

pub(crate) fn fit_books(world: &World, b: &mut WizardBuild) {
    if b.trim_books(book_cap(world)) {
        drop_unavailable(&world.content().rules, b);
        b.preset = true;
    }
}

pub(crate) fn fit_books_and_refill(world: &mut World, b: &mut WizardBuild, rng: &mut GameRng) {
    let before = b.books.clone();
    fit_books(world, b);
    if b.books != before {
        let (picks, ban) = (
            world.settings().wizards.picks.ai,
            world.settings().rules.ban_life_and_death,
        );
        refill(world, b, picks, ban, rng);
    }
}

fn refill(world: &mut World, b: &mut WizardBuild, picks: u8, ban: bool, rng: &mut GameRng) {
    let cap = book_cap(world);
    for _ in 0..500 {
        let used = b.picks_spent(&world.content().rules);
        if used >= picks {
            return;
        }
        let book_count = book_total(b);
        let mut kind = rng.roll(8);
        let mut value = 1 + rng.roll(4) as u8;
        if value + used > picks {
            value = picks - used;
        }
        let all_books = world.settings().wizards.max_books_total;
        if value + book_count > all_books {
            value = all_books.saturating_sub(book_count);
        }
        if value == 0 {
            kind = 6;
        }
        if kind == 6 {
            value = 1;
        }
        match kind {
            1 => add_books(b, LIFE, value, ban.then_some(DEATH), cap),
            2 => add_books(b, DEATH, value, ban.then_some(LIFE), cap),
            3 => add_books(b, NATURE, value, None, cap),
            4 => add_books(b, SORCERY, value, None, cap),
            5 => add_books(b, CHAOS, value, None, cap),
            _ => add_retort(world, b, picks, rng),
        }
    }
}

fn add_books(b: &mut WizardBuild, realm: Realm, value: u8, opposed: Option<Realm>, cap: u8) {
    if b.books_in(realm) >= cap || opposed.is_some_and(|o| b.books_in(o) > 0) {
        return;
    }
    let n = (b.books_in(realm) + value).min(cap);
    b.books.insert(realm, n);
}

fn add_retort(world: &mut World, b: &mut WizardBuild, picks: u8, rng: &mut GameRng) {
    let used = b.picks_spent(&world.content().rules);
    let all: Vec<Retort> = all_retorts(&world.content().rules).collect();
    let r = all[rng.roll(all.len() as u32) as usize - 1];
    if b.retorts.len() >= world.content().rules.config.wizard.max_chosen_retorts
        || r == world.content().rules.config.targets.myrran_retort
    {
        return;
    }
    let rules = &world.content().rules;
    let two_pick = retort_cost(rules, r) == 2;
    let retort = match r {
        _ if rules.retorts.get(r).mastery.is_some() => {
            let mut shelf: Vec<(Realm, Retort)> = rules
                .retorts
                .iter()
                .filter_map(|(id, d)| Some((d.mastery?, id)))
                .collect();
            shelf.sort();
            let weights: Vec<u32> = shelf
                .iter()
                .map(|&(realm, retort)| {
                    let cost = u16::from(used) + u16::from(retort_cost(rules, retort));
                    if b.retorts.contains(&retort) || u16::from(picks) < cost {
                        0
                    } else {
                        u32::from(b.books_in(realm))
                    }
                })
                .collect();
            let total: u32 = weights.iter().sum();
            if total == 0 {
                return;
            }
            let mut roll = rng.roll(total);
            let mut chosen = shelf[0].1;
            for (w, s) in weights.iter().zip(shelf) {
                if roll <= *w {
                    chosen = s.1;
                    break;
                }
                roll -= w;
            }
            chosen
        }
        _ if two_pick => {
            if u16::from(picks) <= u16::from(used) + 1 {
                return;
            }
            r
        }
        other => other,
    };
    if retort_available(&world.content().rules, retort, &b.books)
        && !retort_excluded(&world.content().rules, retort, &b.retorts)
        && retort_in_game(
            &world.content().rules,
            retort,
            world.settings().world.heroes_enabled,
        )
        && u16::from(used) + u16::from(retort_cost(&world.content().rules, retort))
            <= u16::from(picks)
    {
        b.retorts.insert(retort);
    }
}

mod scratch;

#[cfg(test)]
mod tests;
