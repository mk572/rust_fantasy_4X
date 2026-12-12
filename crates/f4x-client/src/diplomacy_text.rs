//! What the other wizards say: the game's own lines (`text/en/diplomacy.ron`), by situation and
//! mood. A wizard's mood is the relation level (0 hate to 10 harmony); `salt`
//! picks among the lines of one situation and varies from wizard to wizard.

use crate::text::{Args, Texts};
use f4x_core::diplomacy::ProposalKind;
use f4x_core::wizard::objective::Personality;

/// How warm a wizard is: cold (levels 0 to 3), wary (4 to 6) or warm (7 to 10).
fn warmth(level: usize) -> usize {
    match level {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

fn line(texts: &Texts, key: &str) -> String {
    texts.get(key, &Args::new())
}

/// One of the lines of `key`, by the wizard's salt.
fn pick(texts: &Texts, key: &str, salt: usize) -> String {
    texts.get(key, &Args::new().count("salt", salt))
}

pub fn greeting(texts: &Texts, level: usize, personality: Personality, salt: usize) -> String {
    let cold = warmth(level) == 0;
    match personality {
        Personality::Maniacal if cold => line(texts, "diplomacy.greeting_maniacal"),
        Personality::Peaceful if cold => line(texts, "diplomacy.greeting_peaceful"),
        _ => pick(
            texts,
            match warmth(level) {
                0 => "diplomacy.greeting_cold",
                1 => "diplomacy.greeting_wary",
                _ => "diplomacy.greeting_warm",
            },
            salt,
        ),
    }
}

pub fn menu_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.menu_prompt")
}

pub fn propose_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.propose_prompt")
}

pub fn threaten_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.threaten_prompt")
}

pub fn tribute_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.tribute_prompt")
}

pub fn exchange_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.exchange_prompt")
}

pub fn exchange_give_prompt(texts: &Texts) -> String {
    line(texts, "diplomacy.exchange_give_prompt")
}

pub fn third_prompt(texts: &Texts, war: bool) -> String {
    line(
        texts,
        if war {
            "diplomacy.third_war"
        } else {
            "diplomacy.third_break"
        },
    )
}

pub fn cold_shoulder(texts: &Texts, salt: usize) -> String {
    pick(texts, "diplomacy.cold_shoulder", salt)
}

pub fn accepted(texts: &Texts, kind: ProposalKind, salt: usize) -> String {
    match kind {
        ProposalKind::Pact => pick(texts, "diplomacy.accepted_pact", salt),
        ProposalKind::Alliance => pick(texts, "diplomacy.accepted_alliance", salt),
        ProposalKind::Peace => pick(texts, "diplomacy.accepted_peace", salt),
        ProposalKind::WarOn(_) => line(texts, "diplomacy.accepted_war"),
        ProposalKind::BreakAllianceWith(_) => line(texts, "diplomacy.accepted_break"),
        ProposalKind::Trade { .. } => line(texts, "diplomacy.accepted_trade"),
        ProposalKind::Threat => line(texts, "diplomacy.accepted_threat"),
        ProposalKind::Demand { .. } => line(texts, "diplomacy.gold_thanks"),
        ProposalKind::WarPrice { .. } => line(texts, "diplomacy.accepted_war"),
        ProposalKind::MapExchange => line(texts, "diplomacy.accepted_maps"),
        ProposalKind::TradePact => line(texts, "diplomacy.accepted_trade_pact"),
        ProposalKind::ResearchPact => line(texts, "diplomacy.accepted_research_pact"),
        ProposalKind::Priced { deal, .. } => accepted(texts, deal.kind(), salt),
    }
}

pub fn refused(texts: &Texts, kind: ProposalKind, level: usize, salt: usize) -> String {
    let cold = warmth(level) == 0;
    match kind {
        ProposalKind::Pact | ProposalKind::Alliance if cold => {
            pick(texts, "diplomacy.refused_treaty_cold", salt)
        }
        ProposalKind::Pact | ProposalKind::Alliance => {
            pick(texts, "diplomacy.refused_treaty", salt)
        }
        ProposalKind::Peace if cold => line(texts, "diplomacy.refused_peace_cold"),
        ProposalKind::Peace => line(texts, "diplomacy.refused_peace"),
        ProposalKind::WarOn(_) => line(texts, "diplomacy.refused_war"),
        ProposalKind::BreakAllianceWith(_) => line(texts, "diplomacy.refused_break"),
        ProposalKind::Trade { .. } => line(texts, "diplomacy.refused_trade"),
        ProposalKind::Threat => line(texts, "diplomacy.refused_threat"),
        ProposalKind::Demand { .. } => line(texts, "diplomacy.refused_threat"),
        ProposalKind::WarPrice { .. } => line(texts, "diplomacy.refused_war_price"),
        ProposalKind::MapExchange => line(texts, "diplomacy.refused_maps"),
        ProposalKind::TradePact => line(texts, "diplomacy.refused_trade_pact"),
        ProposalKind::ResearchPact => line(texts, "diplomacy.refused_research_pact"),
        ProposalKind::Priced { deal, .. } => refused(texts, deal.kind(), level, salt),
    }
}

pub fn lapsed(texts: &Texts) -> String {
    line(texts, "diplomacy.lapsed")
}

pub fn gold_thanks(texts: &Texts, salt: usize) -> String {
    pick(texts, "diplomacy.gold_thanks", salt)
}

pub fn spell_thanks(texts: &Texts, salt: usize) -> String {
    pick(texts, "diplomacy.spell_thanks", salt)
}

pub fn treaty_broken(texts: &Texts) -> String {
    line(texts, "diplomacy.treaty_broken")
}

pub fn nothing_to_trade(texts: &Texts) -> String {
    line(texts, "diplomacy.nothing_to_trade")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_app::shipped;
    use f4x_core::diplomacy::trade::Goods;
    use f4x_core::diplomacy::Deal;
    use f4x_core::player::PlayerId;

    fn kinds() -> Vec<ProposalKind> {
        let other = PlayerId(2);
        vec![
            ProposalKind::Pact,
            ProposalKind::Alliance,
            ProposalKind::Peace,
            ProposalKind::WarOn(other),
            ProposalKind::BreakAllianceWith(other),
            ProposalKind::Trade {
                give: Goods::NONE,
                get: Goods::NONE,
            },
            ProposalKind::Threat,
            ProposalKind::Demand { gold: 50 },
            ProposalKind::WarPrice {
                third: other,
                price: Goods::NONE,
            },
            ProposalKind::MapExchange,
            ProposalKind::TradePact,
            ProposalKind::ResearchPact,
            ProposalKind::Priced {
                deal: Deal::Pact,
                give: Goods::NONE,
                get: Goods::NONE,
            },
        ]
    }

    /// A line the player can read: words, no key, no placeholder.
    fn reads(line: &str, what: &str) {
        assert!(
            !line.trim().is_empty() && !line.contains('{') && !line.contains("diplomacy."),
            "{what}: {line:?}"
        );
    }

    #[test]
    fn every_situation_has_a_line_at_every_mood_for_every_salt() {
        let texts = shipped::texts();
        let personalities = [
            Personality::Maniacal,
            Personality::Ruthless,
            Personality::Aggressive,
            Personality::Chaotic,
            Personality::Lawful,
            Personality::Peaceful,
        ];
        for level in 0..=10 {
            for salt in 0..7 {
                for p in personalities {
                    reads(&greeting(texts, level, p, salt), "greeting");
                }
                for kind in kinds() {
                    reads(&accepted(texts, kind, salt), &format!("accepted {kind:?}"));
                    reads(
                        &refused(texts, kind, level, salt),
                        &format!("refused {kind:?}"),
                    );
                }
                reads(&cold_shoulder(texts, salt), "cold shoulder");
                reads(&gold_thanks(texts, salt), "gold thanks");
                reads(&spell_thanks(texts, salt), "spell thanks");
            }
        }
        for line in [
            menu_prompt(texts),
            propose_prompt(texts),
            threaten_prompt(texts),
            tribute_prompt(texts),
            exchange_prompt(texts),
            exchange_give_prompt(texts),
            third_prompt(texts, true),
            third_prompt(texts, false),
            lapsed(texts),
            treaty_broken(texts),
            nothing_to_trade(texts),
        ] {
            reads(&line, "a prompt");
        }
    }

    #[test]
    fn a_mood_is_cold_wary_or_warm_by_its_level_and_the_lines_differ() {
        assert_eq!(
            (
                warmth(0),
                warmth(3),
                warmth(4),
                warmth(6),
                warmth(7),
                warmth(10)
            ),
            (0, 0, 1, 1, 2, 2)
        );
        let texts = shipped::texts();
        let said: std::collections::BTreeSet<String> = [0, 5, 9]
            .into_iter()
            .map(|l| greeting(texts, l, Personality::Chaotic, 0))
            .collect();
        assert_eq!(said.len(), 3, "a cold, a wary and a warm greeting");
    }

    #[test]
    fn a_priced_deal_is_worded_as_the_treaty_it_is_for() {
        let texts = shipped::texts();
        let priced = |deal| ProposalKind::Priced {
            deal,
            give: Goods::NONE,
            get: Goods::NONE,
        };
        for (deal, plain) in [
            (Deal::Pact, ProposalKind::Pact),
            (Deal::Alliance, ProposalKind::Alliance),
            (Deal::Peace, ProposalKind::Peace),
        ] {
            assert_eq!(accepted(texts, priced(deal), 3), accepted(texts, plain, 3));
            assert_eq!(
                refused(texts, priced(deal), 2, 3),
                refused(texts, plain, 2, 3)
            );
        }
    }
}
