//! How the computer wizards are made, after the original's `Init_Computer_Players_Wizard_Profile`
//! (differences: `docs/game-settings.md` 4.8).

use f4x_core::rules::{Realm, Rules};
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::{
    all_retorts, preset_build_of, retort_available, retort_cost, retort_excluded, retort_in_game,
    WizardBuild,
};
use f4x_core::world::rng::GameRng;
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

pub(crate) fn balance_planes(
    world: &mut World,
    builds: &mut [WizardBuild],
    human_myrran: bool,
    total: usize,
    picks: u8,
    ban: bool,
    rng: &mut GameRng,
) {
    let myrran = |b: &WizardBuild| b.retorts.contains(&Retort::new(9) /* myrran */);
    let (least, most) = myrran_range(total);
    let count = |builds: &[WizardBuild]| {
        builds.iter().filter(|b| myrran(b)).count() + usize::from(human_myrran)
    };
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
        builds[k].retorts.insert(Retort::new(9) /* myrran */);
        drop_unavailable(&world.content().rules, &mut builds[k]);
    }
    while count(builds) > most {
        let myrrans: Vec<usize> = (0..builds.len()).filter(|&k| myrran(&builds[k])).collect();
        if myrrans.is_empty() {
            break;
        }
        let k = myrrans[rng.roll(myrrans.len() as u32) as usize - 1];
        builds[k].retorts.remove(&Retort::new(9) /* myrran */);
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
    human_myrran: bool,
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
        return scratch::make_all(
            world,
            presets,
            settings,
            taken,
            count,
            human_myrran,
            fallback,
            rng,
        );
    }
    let picks = settings.wizards.picks.ai;
    let ban = settings.rules.ban_life_and_death;
    let ids: Vec<u16> = presets.iter().map(|w| w.num).collect();
    let myran = |id: u16| {
        preset_build_of(presets, id, settings.world.heroes_enabled)
            .is_some_and(|b| b.retorts.contains(&Retort::new(9) /* myrran */))
    };

    let mut builds: Vec<WizardBuild> = Vec::new();
    let mut myrrans = usize::from(human_myrran);
    let wizards = usize::from(settings.basic.opponents) + 1;
    let (_, most) = myrran_range(wizards);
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
        if build.retorts.contains(&Retort::new(9) /* myrran */) {
            myrrans += 1;
        }
        builds.push(build);
    }

    if rules.way == WizardWay::Ready {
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

    balance_planes(world, &mut builds, human_myrran, wizards, picks, ban, rng);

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
        || r == Retort::new(9)
    /* myrran */
    {
        return;
    }
    let realm_retorts = [
        Retort::new(2), /* chaos_mastery */
        Retort::new(3), /* nature_mastery */
        Retort::new(4), /* sorcery_mastery */
        Retort::new(6), /* divine_power */
        Retort::new(5), /* infernal_power */
    ];
    let two_pick = retort_cost(&world.content().rules, r) == 2;
    let retort = match r {
        _ if realm_retorts.contains(&r) => {
            let has = |x| b.retorts.contains(&x);
            let tight = u16::from(picks) < u16::from(used) + 2;
            let shelf = [
                (
                    NATURE,
                    Retort::new(3), /* nature_mastery */
                    has(Retort::new(3) /* nature_mastery */),
                ),
                (
                    SORCERY,
                    Retort::new(4), /* sorcery_mastery */
                    has(Retort::new(4) /* sorcery_mastery */),
                ),
                (
                    CHAOS,
                    Retort::new(2), /* chaos_mastery */
                    has(Retort::new(2) /* chaos_mastery */),
                ),
                (
                    LIFE,
                    Retort::new(6), /* divine_power */
                    has(Retort::new(6) /* divine_power */) || tight,
                ),
                (
                    DEATH,
                    Retort::new(5), /* infernal_power */
                    has(Retort::new(5) /* infernal_power */) || tight,
                ),
            ];
            let weights: Vec<u32> = shelf
                .iter()
                .map(|&(realm, _, held)| {
                    if held {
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
