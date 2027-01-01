//! What the score options of a game do in the world (`docs/game-settings.md` section 5.4).

use crate::diplomacy::Treaty;
use crate::player::PlayerId;
use crate::world::{Event, World};
use f4x_def::content::Content;
use f4x_def::settings::score_option::{FinalWar, OptionRules, StartRelations, TributePeace};

/// The changes that are changes of the content; `rank` is that of the level the game is played on.
pub fn change_content(content: &mut Content, options: &OptionRules, rank: u8) {
    let part = |n: u32, percent: u32| (n * percent).div_ceil(100);
    for change in &options.spell_changes {
        if let Some(spell) = content.rules.spells.by_num_mut(change.spell.num()) {
            spell.cost = part(spell.cost, change.cost_percent.unwrap_or(100));
            spell.research_cost = part(spell.research_cost, change.research_percent.unwrap_or(100));
            spell.rarity = change.rarity.unwrap_or(spell.rarity);
        }
    }
    if let (Some(invasion), Some(percent)) = (
        content.rules.config.events.invasion.as_mut(),
        options.invasion_die_percent,
    ) {
        invasion.out_of = part(invasion.out_of, percent.into()).max(1);
    }
    let wizard = &mut content.rules.config.wizard;
    let people = &mut wizard.capital_figures;
    *people = people.saturating_sub(options.capital_people_less).max(1);
    wizard.capital_farmers = wizard.capital_farmers.min(wizard.capital_figures);
    if let Some(start) = &mut wizard.skill_start {
        start.root_percent = options.start_skill_percent.or(start.root_percent);
    }
    wizard.fortress_percent = options.fortress_power_percent.or(wizard.fortress_percent);
    let city = &mut content.rules.config.city;
    city.fortress_gifts.clone_from(&options.fortress);
    if options.perfect_administration {
        city.distance_penalty = None;
        city.siege_squares = None;
        city.settler_cut_per_city_percent = 0;
    }
    content
        .rules
        .config
        .outpost
        .race_land
        .clone_from(&options.outpost_land);
    content
        .rules
        .config
        .renown
        .book_prize
        .clone_from(&options.book_prize);
    if options.rare_spells_at_once {
        content.rules.lairs.young_game = None;
    }
    content.rules.battle.options.clone_from(&options.battle);
    if options.tower_any_guards {
        if let Some(pairs) = &mut content.rules.lairs.guard_pairs {
            pairs.tower_dearer_than = 0;
        }
    }
    if let Some(change) = &options.scratch_wizards {
        let scratch = &mut content.rules.config.scratch_wizards;
        scratch.focused.books = change.focused_books;
        scratch.paired.books = change.paired_books;
        scratch.top_up_most_books = change.top_up_most_books;
        if rank <= change.lottery_more_up_to {
            scratch.lottery.extend(&change.lottery_more);
        }
    }
}

impl World {
    /// The turn that counts for what comes with the turns: monsters, raiders, events, offers and what they bring.
    pub fn turn_progress(&self) -> u32 {
        let round = self.round();
        round.saturating_sub(self.option_rules().turns_later)
    }

    /// Whether the other wizards are allied against the human for good and nobody talks.
    pub fn diplomacy_is_over(&self) -> bool {
        self.diplomacy.is_fixed()
    }

    /// The start of a game in which all are against the human.
    pub fn turn_all_against_human(&mut self) {
        if self.option_rules().all_against_human {
            self.fix_diplomacy();
        }
    }

    /// The start of a game in which all wizards know each other, as allies or as enemies.
    pub fn start_relations(&mut self) {
        let Some(relations) = self.option_rules().start_relations else {
            return;
        };
        let wizards: Vec<PlayerId> = (crate::diplomacy::wizards(self).into_iter())
            .filter(|&p| !self.out_of_diplomacy(p))
            .collect();
        for (i, &a) in wizards.iter().enumerate() {
            for &b in &wizards[i + 1..] {
                self.make_contact(a, b);
                match relations {
                    StartRelations::Allied => self.start_treaty(a, b, Treaty::Alliance),
                    StartRelations::AtWar => self.declare_war(a, b),
                }
            }
        }
    }

    /// The computer wizards ally against the humans. What the humans agree among themselves stays theirs.
    fn fix_diplomacy(&mut self) {
        if self.human().is_none() {
            return;
        }
        let wizards: Vec<PlayerId> = (crate::diplomacy::wizards(self).into_iter())
            .filter(|&p| !self.out_of_diplomacy(p))
            .collect();
        for (i, &a) in wizards.iter().enumerate() {
            for &b in &wizards[i + 1..] {
                self.make_contact(a, b);
                let wanted = match (self.is_human(a), self.is_human(b)) {
                    (true, true) => continue,
                    (false, false) => Treaty::Alliance,
                    _ => Treaty::War,
                };
                if self.diplomacy.treaty(a, b) == wanted {
                    continue;
                }
                match wanted {
                    Treaty::War if self.is_human(a) => self.declare_war(b, a),
                    Treaty::War => self.declare_war(a, b),
                    _ => self.start_treaty(a, b, wanted),
                }
            }
        }
        self.diplomacy.fix();
    }

    /// The Final War starts when a human stands far enough above the others.
    pub(crate) fn check_final_war(&mut self) -> Vec<Event> {
        let round = self.round();
        let Some(rules) = self.option_rules().final_war else {
            return Vec::new();
        };
        if self.diplomacy_is_over() || round < rules.from_turn || !self.human_dominates(rules) {
            return Vec::new();
        }
        self.fix_diplomacy();
        vec![Event::FinalWarStarted]
    }

    /// By the astrologer's shares of power, armies, research and people. A wizard who could cast the Spell of
    /// Mastery holds the war off: nobody needs to ally against the human then.
    fn human_dominates(&self, rules: FinalWar) -> bool {
        let standing = self.standing();
        (self.humans().into_iter()).any(|h| self.dominates(h, &standing, rules))
    }

    fn dominates(&self, human: PlayerId, standing: &[(PlayerId, i32)], rules: FinalWar) -> bool {
        let of = |p| standing.iter().find(|(q, _)| *q == p).map_or(0, |s| s.1);
        let others: Vec<i32> = (standing.iter())
            .filter(|(p, _)| *p != human && !self.out_of_diplomacy(*p))
            .map(|&(_, n)| n)
            .collect();
        let knows = |p: &PlayerId| {
            self.wizard(*p).is_some_and(|w| {
                (w.known().iter())
                    .any(|&s| self.spell_has_hook(s, crate::spell::special::SPELL_OF_MASTERY))
            })
        };
        let (all, best) = (others.iter().sum::<i32>(), others.iter().max().copied());
        let Some(best) = best else {
            return false;
        };
        let master = (standing.iter()).any(|(p, _)| *p != human && knows(p));
        !master
            && (of(human) * 100 > all * rules.all_percent
                || of(human) * 100 > best * rules.best_percent)
    }

    /// The turns of peace that a gift of gold buys.
    pub(crate) fn peace_for_gold(&self, rules: TributePeace, to: PlayerId, gold: i32) -> u32 {
        let turn = (self.round() as i32).max(1);
        let wealth = self.player(to).map_or(0, |p| p.treasury().gold.floor())
            / (rules.wealth_per_turn.max(1) * turn)
            - 1;
        let step = turn * (rules.step_percent + rules.wealth_percent * wealth.max(1)) / 100;
        (gold / step.max(1)).max(0) as u32 * rules.turns_per_step
    }
}
