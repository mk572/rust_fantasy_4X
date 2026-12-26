//! The treasure of a new world, handed out over all its lairs (`treasure_plan` of `lairs.ron`).

use f4x_core::feature::def::FeatureKind;
use f4x_core::feature::entity::LairInfo;
use f4x_core::feature::lair::Hoard;
use f4x_core::map::Plane;
use f4x_core::rules::lair::{Count, Handout, RestOfTreasure, Treasure, TreasurePlan};
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;
use rand::{Rng, RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

struct Site {
    entity: hecs::Entity,
    plane: Plane,
    tower: bool,
    /// What is left of the worth of its guards.
    left: i32,
    hoard: Hoard,
}

struct Table<'a> {
    sites: Vec<Site>,
    dice: &'a mut Pcg64Mcg,
    max_items: usize,
    heroes: bool,
}

pub(crate) fn hand_out(world: &mut World, rng: &mut GameRng) {
    let content = world.content().clone();
    let Some(plan) = &content.rules.lairs.treasure_plan else {
        return;
    };
    let mut dice = Pcg64Mcg::seed_from_u64(rng.next_u64());
    let mut table = Table {
        sites: (world.economy().lairs().iter())
            .filter(|l| l.intact && !l.guards.is_empty())
            .map(|l| Site {
                entity: l.entity,
                plane: l.pos.plane,
                tower: world.economy().feature_kind_at(l.pos) == Some(FeatureKind::Tower),
                left: worth(world, plan, l),
                hoard: Hoard::default(),
            })
            .collect(),
        dice: &mut dice,
        max_items: content.rules.lairs.max_items,
        heroes: world.settings().world.heroes_enabled,
    };
    let (home, others, beyond) = wizards(world);
    let options = world.option_rules();
    let mut vials = Vec::new();
    for plane in Plane::all() {
        let count = plan.picks[home.index()][plane.index()];
        let rolled = table.below(count.rolls.of(others, beyond));
        let mut picks = count.flat + (count.base + rolled) * count.times.of(others, beyond);
        picks += options.picks_per_wizard * others;
        if let Some((arcanian, myrran)) = options.picks_beyond.filter(|_| plane != home) {
            let more = if home == Plane::Myrror {
                myrran
            } else {
                arcanian
            };
            picks += more + table.below(others);
        }
        picks = picks * i32::from(options.picks_percent.unwrap_or(100)) / 100;
        table.picks(plan, plane, picks);
        if let Some(v) = plan.vials {
            vials.push((plane, v, v.flat + picks * v.per_pick_percent / 100));
        }
    }
    for (plane, v, count) in vials {
        let handout = Handout {
            what: Treasure::Vial,
            count: Count::default(),
            least: v.least,
            takes: v.takes,
        };
        for _ in 0..count {
            if !table.give(&handout, Some(plane)) {
                break;
            }
        }
    }
    for handout in &plan.handouts {
        let mut count = table.count(&handout.count, others);
        let changes: Vec<_> = (options.treasure.iter())
            .filter(|c| c.what == handout.what)
            .collect();
        count += changes.iter().map(|c| c.per_wizard * others).sum::<i32>();
        for change in changes {
            count = count * change.percent.unwrap_or(100) as i32 / 100 + change.flat;
        }
        for _ in 0..count {
            if !table.give(handout, None) {
                break;
            }
        }
    }
    for i in 0..table.sites.len() {
        table.spend_rest(i, &plan.rest);
        let site = &mut table.sites[i];
        if site.tower && site.hoard.spell == 0 {
            site.hoard.spell = plan.tower_spell;
        }
    }
    for site in table.sites {
        world.set_hoard(site.entity, site.hoard);
    }
}

/// What the guards of a lair are worth in treasure.
pub(crate) fn worth(world: &World, plan: &TreasurePlan, lair: &LairInfo) -> i32 {
    let units = &world.content().rules.units;
    let cost = |id| units.get(id).lair_cost.unwrap_or(units.get(id).cost) as i32;
    let sum: i32 = (lair.guards.iter())
        .map(|&(id, count)| cost(id) * count as i32)
        .sum();
    let percent = i32::from(world.settings().world.lair_treasure_percent);
    (sum * percent / 100).max(plan.least_worth)
}

/// The plane the human starts on, the other wizards, and how many of those start on Myrror.
fn wizards(world: &World) -> (Plane, i32, i32) {
    let all = world.wizards();
    let starts = |p| {
        let home = world.wizard(p).and_then(|w| w.fortress());
        home.map_or(Plane::Arcanus, |h| h.plane)
    };
    let human = world.human().or(all.first().copied());
    let others: Vec<_> = all.into_iter().filter(|&p| Some(p) != human).collect();
    let beyond = (others.iter())
        .filter(|&&p| starts(p) == Plane::Myrror)
        .count();
    let home = human.map_or(Plane::Arcanus, starts);
    (home, others.len() as i32, beyond as i32)
}

impl Table<'_> {
    fn below(&mut self, n: i32) -> i32 {
        if n > 0 {
            self.dice.random_range(0..n)
        } else {
            0
        }
    }

    fn count(&mut self, count: &Count, others: i32) -> i32 {
        let rolls = count.rolls + others * count.rolls_per_wizard_percent / 100;
        let mut n = count.flat + others * count.per_wizard_percent / 100 + self.below(rolls);
        if !count.chances.is_empty() {
            let mut roll = self.below(100);
            for (i, &percent) in count.chances.iter().enumerate() {
                if (0..percent as i32).contains(&roll) {
                    n += i as i32 + 1;
                }
                roll -= percent as i32;
            }
        }
        n
    }

    fn picks(&mut self, plan: &TreasurePlan, plane: Plane, mut picks: i32) {
        let costs = |h: &Handout| match h.what {
            Treasure::Picks(n) => i32::from(n),
            _ => 1,
        };
        while picks > 0 {
            // Only what still fits: the picks left, and a lair rich enough.
            let open: Vec<&(u32, Handout)> = (plan.picks_become.iter())
                .filter(|(_, h)| {
                    costs(h) <= picks && !self.open_to(h, h.least, Some(plane)).is_empty()
                })
                .collect();
            let total: u32 = open.iter().map(|(w, _)| w).sum();
            let mut roll = self.below(total as i32) as u32;
            let drawn = open.into_iter().find(|(w, _)| {
                let here = roll < *w;
                roll = roll.wrapping_sub(*w);
                here
            });
            let Some((_, handout)) = drawn else {
                return;
            };
            self.give(handout, Some(plane));
            picks -= costs(handout);
        }
    }

    /// The lairs the thing may go into; on a plane, no towers.
    fn open_to(&self, handout: &Handout, least: i32, plane: Option<Plane>) -> Vec<usize> {
        let free = |h: &Hoard| match handout.what {
            Treasure::Spell(_) => h.spell == 0,
            Treasure::Picks(_) => h.picks == 0,
            Treasure::Item(..) | Treasure::RichItem(_) => {
                self.heroes && h.items.len() < self.max_items
            }
            Treasure::Prisoner => self.heroes && !h.prisoner,
            Treasure::Vial => self.heroes && !h.vial,
        };
        (self.sites.iter().enumerate())
            .filter(|(_, s)| plane.is_none_or(|p| s.plane == p && !s.tower))
            .filter(|(_, s)| s.left >= least && free(&s.hoard))
            .map(|(i, _)| i)
            .collect()
    }

    /// Whether a lair could take it.
    fn give(&mut self, handout: &Handout, plane: Option<Plane>) -> bool {
        let price = match handout.what {
            Treasure::Item(from, to) => from + self.below(to - from + 1),
            _ => handout.least,
        };
        let open = self.open_to(handout, price, plane);
        if open.is_empty() {
            return false;
        }
        let at = open[self.dice.random_range(0..open.len())];
        let site = &mut self.sites[at];
        let mut takes = handout.takes;
        match handout.what {
            Treasure::Spell(rarity) => site.hoard.spell = rarity,
            Treasure::Picks(picks) => site.hoard.picks = picks,
            Treasure::Prisoner => site.hoard.prisoner = true,
            Treasure::Vial => site.hoard.vial = true,
            Treasure::Item(..) => {
                takes = price;
                site.hoard.items.push(price as u32);
            }
            Treasure::RichItem(most) => {
                takes = site.left.min(most);
                site.hoard.items.push(takes as u32);
            }
        }
        site.left -= takes;
        true
    }

    fn spend_rest(&mut self, i: usize, rest: &RestOfTreasure) {
        let mut left = self.sites[i].left;
        if left < rest.least {
            return;
        }
        let gold = |n: i32| (n * rest.gold_percent / 100) as u32;
        let mana = |n: i32| (n * rest.mana_percent / 100) as u32;
        while left > 0 {
            let roll = self.below(3 + rest.item_weight as i32);
            let pile = |dice: i32| (rest.pile.base + dice * rest.pile.step) as u32;
            match roll {
                0 => {
                    self.sites[i].hoard.gold = gold(left);
                    left = 0;
                }
                1 => {
                    self.sites[i].hoard.mana = mana(left);
                    left = 0;
                }
                2 if left >= rest.both_from => {
                    let part = self.below(left);
                    let (mut g, mut m) = (gold(part), mana(left - part));
                    if g < pile(0) {
                        g = pile(self.below(rest.pile.rolls));
                    }
                    if m < pile(0) {
                        m = pile(self.below(rest.pile.rolls));
                    }
                    (self.sites[i].hoard.gold, self.sites[i].hoard.mana) = (g, m);
                    left = 0;
                }
                2 => {}
                _ => {
                    let (from, to) = rest.item;
                    let price = (from + self.below(to - from + 1)).min(left);
                    let items = self.sites[i].hoard.items.len();
                    if self.heroes && items < self.max_items && price >= from {
                        self.sites[i].hoard.items.push(price as u32);
                        left -= price;
                    }
                }
            }
        }
    }
}
