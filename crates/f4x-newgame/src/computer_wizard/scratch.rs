//! Computer wizards made from nothing (`WizardWay::Scratch`), after Caster of Magic (`MAGIC.EXE`
//! overlay 56, near 0x1164; `docs/game-settings.md` 4.8).

use f4x_core::rules::{Realm, ScratchFinish, ScratchShape, ScratchWizardRules, WizardDef};
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::{
    preset_build_of, retort_available, retort_excluded, retort_in_game, WizardBuild,
};
use f4x_core::world::rng::GameRng;
use f4x_core::world::setting::GameSettings;
use f4x_core::world::World;

const WIZARD_TRIES: usize = 200;
const SET_TRIES: usize = 5000;

pub(super) struct Maker<'a> {
    pub(super) world: &'a World,
    pub(super) rules: &'a ScratchWizardRules,
    pub(super) picks: u8,
    pub(super) cap: u8,
    pub(super) total: u8,
    pub(super) ban: bool,
    pub(super) heroes: bool,
}

impl Maker<'_> {
    fn between(rng: &mut GameRng, (fewest, most): (u8, u8)) -> u8 {
        fewest + (rng.roll(u32::from(most.saturating_sub(fewest)) + 1) - 1) as u8
    }

    fn chance(rng: &mut GameRng, percent: u32) -> bool {
        rng.roll(100) <= percent
    }

    fn give(&self, b: &mut WizardBuild, retort: Retort) {
        let rules = &self.world.content().rules;
        if !retort_excluded(rules, retort, &b.retorts)
            && retort_available(rules, retort, &b.books)
            && retort_in_game(rules, retort, self.heroes)
        {
            b.retorts.insert(retort);
        }
    }

    fn add_books(&self, b: &mut WizardBuild, realm: Realm, value: u8) {
        let opposed = match (self.ban, realm) {
            (true, Realm::Life) => Some(Realm::Death),
            (true, Realm::Death) => Some(Realm::Life),
            _ => None,
        };
        let room = self.total.saturating_sub(b.books.values().sum());
        if b.books_in(realm) >= self.cap || opposed.is_some_and(|o| b.books_in(o) > 0) {
            return;
        }
        let n = (b.books_in(realm) + value.min(room)).min(self.cap);
        b.books.insert(realm, n);
    }

    /// Returns the realms the wizard is made of.
    fn shaped<'s>(
        &self,
        b: &mut WizardBuild,
        shape: &'s ScratchShape,
        lead: u32,
        rng: &mut GameRng,
    ) -> &'s [Realm] {
        let option = loop {
            let o = &shape.options[rng.roll(shape.options.len() as u32) as usize - 1];
            if !(self.ban && o.realms.contains(&Realm::Life) && o.realms.contains(&Realm::Death)) {
                break o;
            }
        };
        for &realm in &option.realms {
            let n = Self::between(rng, shape.books);
            self.add_books(b, realm, n);
        }
        if let Some(l) = &shape.lead {
            if Self::chance(rng, u32::from(l.percent) + lead) {
                self.give(b, l.retort);
            }
        }
        if let Some(r) = option.first {
            if Self::chance(rng, u32::from(shape.first_percent)) {
                self.give(b, r);
            }
        }
        if let Some(r) = option.second {
            if Self::chance(rng, u32::from(shape.second_percent)) {
                self.give(b, r);
            }
        }
        &option.realms
    }

    /// Gives the retort for a book of the main realm.
    fn trade(&self, b: &mut WizardBuild, retort: Retort, realms: &[Realm]) {
        let main = realms.iter().copied().max_by_key(|&r| b.books_in(r));
        let Some(books) = main.and_then(|r| b.books.get_mut(&r)).filter(|n| **n > 1) else {
            return;
        };
        *books -= 1;
        self.give(b, retort);
        if !b.retorts.contains(&retort) {
            if let Some(books) = main.and_then(|r| b.books.get_mut(&r)) {
                *books += 1;
            }
        }
    }

    /// Whether the wizard may stay as it is; otherwise it is made again.
    pub(super) fn finished(
        &self,
        b: &mut WizardBuild,
        finish: &ScratchFinish,
        realms: &[Realm],
        rng: &mut GameRng,
    ) -> bool {
        let focused = match realms {
            [one] => Some(*one),
            _ => None,
        };
        let refused = |(retort, realm): &(Retort, Realm)| {
            focused == Some(*realm) && b.retorts.contains(retort)
        };
        if finish.never_focused.iter().any(refused) {
            return false;
        }
        if let Some(f) = &finish.focused_retort {
            let others = |b: &WizardBuild, realm| {
                b.books
                    .values()
                    .sum::<u8>()
                    .saturating_sub(b.books_in(realm))
            };
            if let Some(realm) = focused {
                let alone = others(b, realm) == 0 && b.books_in(realm) > f.books_over;
                if alone && !b.retorts.contains(&f.retort) {
                    self.trade(b, f.retort, realms);
                }
            }
            let fits = focused.is_some_and(|realm| others(b, realm) <= f.other_books);
            if b.retorts.contains(&f.retort) && !fits {
                return false;
            }
        }
        if let Some(m) = &finish.many_realms {
            let held = b.books.values().filter(|&&n| n > 0).count() as u32;
            if held >= u32::from(m.realms)
                && !b.retorts.contains(&m.retort)
                && Self::chance(rng, held * u32::from(m.percent_a_realm))
            {
                self.trade(b, m.retort, realms);
            }
        }
        true
    }

    pub(super) fn vetoed(&self, b: &WizardBuild, retort: Retort) -> bool {
        self.rules.vetoes.iter().any(|v| {
            v.retort == retort
                && (v.holding.is_empty() || v.holding.iter().any(|h| b.retorts.contains(h)))
                && v.books.iter().all(|&(realm, n)| b.books_in(realm) >= n)
                && (v.fewer_realms_than == 0
                    || b.books.values().filter(|&&n| n > 0).count()
                        < usize::from(v.fewer_realms_than))
        })
    }

    pub(super) fn one(&self, rng: &mut GameRng) -> Option<WizardBuild> {
        let rank = self.world.difficulty();
        let rules = &self.world.content().rules;
        let sw = self.rules;
        let steps = sw.rank_steps.iter().filter(|s| rank > s.over);
        let lead: u32 = steps.clone().map(|s| u32::from(s.lead_percent_more)).sum();
        let mut b = WizardBuild {
            name: String::new(),
            gender: Default::default(),
            books: Default::default(),
            retorts: Default::default(),
            spells: Vec::new(),
            banner: None,
            portrait: None,
            preset: true,
        };
        let focused = Self::chance(rng, u32::from(sw.focused_percent));
        let realms = self.shaped(
            &mut b,
            if focused { &sw.focused } else { &sw.paired },
            lead,
            rng,
        );
        let lottery: Vec<Retort> = sw
            .lottery
            .iter()
            .copied()
            .chain(steps.flat_map(|s| s.lottery_more.iter().copied()))
            .collect();
        for _ in 0..500 {
            let used = b.picks_spent(rules);
            if used > self.picks {
                return None;
            }
            let left = self.picks - used;
            if left == 0 {
                break;
            }
            let books_only = b.retorts.len() >= usize::from(sw.books_only_from);
            let full = b.books.values().sum::<u8>() >= self.total;
            if !full && (books_only || rng.roll(100) <= u32::from(sw.top_up_books_percent)) {
                let tenth = (rng.roll(u32::from(sw.top_up_books_percent).max(1)) / 10) as usize;
                if let Some(&realm) = sw.top_up_realms.get(tenth).or(sw.top_up_realms.last()) {
                    let n = rng.roll(u32::from(left.min(sw.top_up_most_books).max(1))) as u8;
                    self.add_books(&mut b, realm, n);
                }
            } else if !lottery.is_empty() {
                let r = lottery[rng.roll(lottery.len() as u32) as usize - 1];
                if (left < 2 && sw.two_pick_only.contains(&r)) || self.vetoed(&b, r) {
                    continue;
                }
                self.give(&mut b, r);
            }
        }
        let finish = sw.finish.as_ref().filter(|f| rank > f.over);
        if finish.is_some_and(|f| !self.finished(&mut b, f, realms, rng)) {
            return None;
        }
        Some(b)
    }
}

fn closest(
    presets: &[WizardDef],
    heroes: bool,
    b: &WizardBuild,
    taken: &[u16],
    retort_points: u8,
) -> Option<u16> {
    let mut best = 0u32;
    let mut pick = None;
    for def in presets.iter().filter(|d| !taken.contains(&d.num)) {
        let (books, retorts) = def.loadout(heroes);
        let score: u32 = books
            .iter()
            .map(|&(realm, n)| u32::from(n.min(b.books_in(realm))))
            .sum::<u32>()
            + u32::from(retort_points)
                * retorts.iter().filter(|r| b.retorts.contains(r)).count() as u32;
        if score > best {
            best = score;
            pick = Some(def.num);
        }
    }
    pick.or_else(|| presets.iter().map(|d| d.num).find(|n| !taken.contains(n)))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_all(
    world: &World,
    presets: &[WizardDef],
    settings: &GameSettings,
    taken: &mut Vec<u16>,
    count: usize,
    humans: super::Humans,
    fallback: &dyn Fn(usize) -> WizardBuild,
    rng: &mut GameRng,
) -> Vec<WizardBuild> {
    let rules = &world.content().rules.config.scratch_wizards;
    let maker = Maker {
        world,
        rules,
        picks: settings.wizards.picks.ai,
        cap: settings.wizards.max_books_per_realm,
        total: settings.wizards.max_books_total,
        ban: settings.rules.ban_life_and_death,
        heroes: settings.world.heroes_enabled,
    };
    let wizards = u32::from(settings.basic.opponents) + 1;
    let limit = rules
        .myrran
        .iter()
        .find(|m| u32::from(m.wizards) == wizards)
        .filter(|_| !super::planes_are_balanced(world))
        .map(|m| {
            if humans.on_myrror() {
                m.human
            } else {
                m.human_not
            }
        })
        .map(|(least, most)| humans.rest_of((least.into(), most.into())));
    let myrran = world.content().rules.config.targets.myrran_retort;
    let mut builds = Vec::new();
    let mut used = taken.clone();
    for _ in 0..SET_TRIES {
        builds.clear();
        used = taken.clone();
        for i in 0..count {
            let made = (0..WIZARD_TRIES).find_map(|_| maker.one(rng));
            let Some(mut b) = made else {
                builds.push(fallback(i));
                continue;
            };
            if let Some(id) = closest(presets, maker.heroes, &b, &used, rules.retort_points) {
                if let Some(preset) = preset_build_of(presets, id, maker.heroes) {
                    b.gender = preset.gender;
                    b.portrait = preset.portrait;
                }
                used.push(id);
            }
            builds.push(b);
        }
        let n = builds
            .iter()
            .filter(|b| b.retorts.contains(&myrran))
            .count();
        if limit.is_none_or(|(least, most)| (least..=most).contains(&n)) {
            break;
        }
    }
    *taken = used;
    builds
}
