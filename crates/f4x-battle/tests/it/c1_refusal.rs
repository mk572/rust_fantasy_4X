//! Class 1: a refused command changes the battle. For every refusal the crate gives, a situation that
//! gives it, and the whole battle (its dice included) the same before and after; every variant is
//! reached here or named as one only the game gives; every refusal has its sentence in the shipped
//! text.

use std::collections::BTreeSet;

use f4x_battle::battle::{Battle, BattleCommand, BattleError, SpellAim, SpellError};
use f4x_battle::battlemagic::field::Field;
use f4x_battle::battlemagic::spell_type::SpellType;
use f4x_battle::battlemagic::vortex::Vortex;
use f4x_battle::testutil::drive::spell_for;
use f4x_battle::testutil::{act, battle_of, spell_id, Case, Ground, StubWorld};
use f4x_battle::unit::Status;
use f4x_battle::Side;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::SpellId;

/// What a refusal is called, whatever it carries: the list of every variant is this match.
fn variant(e: BattleError) -> String {
    let name = match e {
        BattleError::Over => "Over",
        BattleError::NoSuchUnit => "NoSuchUnit",
        BattleError::NotYours => "NotYours",
        BattleError::NoMovesLeft => "NoMovesLeft",
        BattleError::Unreachable => "Unreachable",
        BattleError::NotAdjacent => "NotAdjacent",
        BattleError::OutOfRange => "OutOfRange",
        BattleError::AlreadyAttacked => "AlreadyAttacked",
        BattleError::NoRangedAttack => "NoRangedAttack",
        BattleError::OutOfAmmo => "OutOfAmmo",
        BattleError::BadTarget => "BadTarget",
        BattleError::Unseen => "Unseen",
        BattleError::NoWall => "NoWall",
        BattleError::NotWallCrusher => "NotWallCrusher",
        BattleError::WallOfDarkness => "WallOfDarkness",
        BattleError::CannotMerge => "CannotMerge",
        BattleError::NotMerged => "NotMerged",
        BattleError::Spell(s) => {
            return format!(
                "Spell({})",
                match s {
                    SpellError::NeedsGame => "NeedsGame",
                    SpellError::NoWizard => "NoWizard",
                    SpellError::AlreadyCast => "AlreadyCast",
                    SpellError::NotKnown => "NotKnown",
                    SpellError::NotForBattle => "NotForBattle",
                    SpellError::Unsupported => "Unsupported",
                    SpellError::TooExpensive => "TooExpensive",
                    SpellError::TooLittle => "TooLittle",
                    SpellError::Target(_) => "Target",
                    SpellError::NoRoom => "NoRoom",
                    SpellError::AlreadyUp => "AlreadyUp",
                    SpellError::AlreadyEnchanted => "AlreadyEnchanted",
                    SpellError::NotCumulative => "NotCumulative",
                    SpellError::AlreadyAble => "AlreadyAble",
                    SpellError::Warded => "Warded",
                }
            )
        }
    };
    name.to_string()
}

/// Every variant the match above names.
const EVERY_VARIANT: [&str; 32] = [
    "Over",
    "NoSuchUnit",
    "NotYours",
    "NoMovesLeft",
    "Unreachable",
    "NotAdjacent",
    "OutOfRange",
    "AlreadyAttacked",
    "NoRangedAttack",
    "OutOfAmmo",
    "BadTarget",
    "Unseen",
    "NoWall",
    "NotWallCrusher",
    "WallOfDarkness",
    "CannotMerge",
    "NotMerged",
    "Spell(NeedsGame)",
    "Spell(NoWizard)",
    "Spell(AlreadyCast)",
    "Spell(NotKnown)",
    "Spell(NotForBattle)",
    "Spell(Unsupported)",
    "Spell(TooExpensive)",
    "Spell(TooLittle)",
    "Spell(Target)",
    "Spell(NoRoom)",
    "Spell(AlreadyUp)",
    "Spell(AlreadyEnchanted)",
    "Spell(NotCumulative)",
    "Spell(AlreadyAble)",
    "Spell(Warded)",
];

/// The variants nothing in this crate gives, and who does.
const NOT_GIVEN_HERE: [(&str, &str); 3] = [
    (
        "OutOfRange",
        "nobody: no command has a range (a shot reaches the whole field)",
    ),
    (
        "Spell(NotForBattle)",
        "the game, which knows the wizard's spells (`f4x-core` `check_spell`)",
    ),
    (
        "Spell(Unsupported)",
        "a spell the battle cannot play: no shipped spell a unit or wizard can be given",
    ),
];

/// One refusal: the battle, the command, the refusal it must give.
struct Refusal {
    what: &'static str,
    battle: Battle,
    world: StubWorld,
    command: BattleCommand,
    want: BattleError,
    /// Given straight to `Battle::apply`, as a client that does not go through the game would.
    raw: bool,
}

fn refusal(
    what: &'static str,
    battle: Battle,
    command: BattleCommand,
    want: BattleError,
) -> Refusal {
    let world = StubWorld::sourced(&battle);
    Refusal {
        what,
        battle,
        world,
        command,
        want,
        raw: false,
    }
}

/// Spearmen and bowmen a side, far apart, the attacker to play.
fn plain() -> Battle {
    battle_of(
        &[
            (104 /* high_men_spearmen */, (5, 10)),
            (106 /* high_men_bowmen */, (4, 12)),
        ],
        &[
            (104 /* high_men_spearmen */, (15, 10)),
            (106 /* high_men_bowmen */, (16, 12)),
        ],
        1,
    )
}

/// `b` after the commands, each accepted.
fn after(mut b: Battle, commands: &[BattleCommand]) -> Battle {
    let world = StubWorld::sourced(&b);
    for c in commands {
        act(&mut b, &world, c.clone()).unwrap_or_else(|e| panic!("{c:?} refused: {e:?}"));
    }
    b
}

fn spell(n: u16) -> SpellId {
    spell_id(n)
}

fn every_refusal() -> Vec<Refusal> {
    use BattleCommand as C;
    use BattleError as E;
    let mut out = Vec::new();
    let s = E::Spell;

    // The battle and its units.
    out.push(refusal(
        "a command after the end",
        after(plain(), &[C::Flee]),
        C::EndTurn,
        E::Over,
    ));
    out.push(refusal(
        "a unit cast after the end",
        after(plain(), &[C::Flee]),
        C::SummonDemon { unit: 0 },
        E::Over,
    ));
    out.push(refusal(
        "a unit past the end of the list",
        plain(),
        C::Move {
            unit: 4,
            to: (6, 10),
        },
        E::NoSuchUnit,
    ));
    out.push(refusal(
        "a target past the end",
        plain(),
        C::Attack {
            unit: 0,
            target: usize::MAX,
        },
        E::NoSuchUnit,
    ));
    out.push(refusal(
        "a vortex that is not there",
        plain(),
        C::MoveVortex {
            index: 0,
            to: (5, 5),
        },
        E::NoSuchUnit,
    ));
    out.push(refusal(
        "a merged unit past the end",
        plain(),
        C::Surface {
            unit: 9,
            to: (5, 5),
        },
        E::NoSuchUnit,
    ));
    out.push(refusal(
        "the other side's unit",
        plain(),
        C::Move {
            unit: 2,
            to: (14, 10),
        },
        E::NotYours,
    ));
    let mut dead = plain();
    dead.units[0].kill();
    dead.units[0].status = Status::Dead;
    out.push(refusal(
        "a dead unit",
        dead,
        C::Done { unit: 0 },
        E::NotYours,
    ));
    let mut fled = plain();
    fled.units[1].status = Status::Fled;
    out.push(refusal(
        "a fled unit",
        fled,
        C::Move {
            unit: 1,
            to: (4, 13),
        },
        E::NotYours,
    ));
    let mut vortex = plain();
    vortex.vortices.push(Vortex {
        cell: (12, 3),
        owner: Side::Defender,
        steered: false,
    });
    out.push(refusal(
        "the other side's vortex",
        vortex.clone(),
        C::MoveVortex {
            index: 0,
            to: (12, 4),
        },
        E::NotYours,
    ));
    vortex.vortices[0].owner = Side::Attacker;
    out.push(refusal(
        "a vortex two squares on",
        vortex,
        C::MoveVortex {
            index: 0,
            to: (12, 5),
        },
        E::Unreachable,
    ));
    out.push(refusal(
        "a unit that is done",
        after(plain(), &[C::Done { unit: 0 }]),
        C::Move {
            unit: 0,
            to: (6, 10),
        },
        E::NoMovesLeft,
    ));
    out.push(refusal(
        "a step onto its own square",
        plain(),
        C::Move {
            unit: 0,
            to: (5, 10),
        },
        E::Unreachable,
    ));
    out.push(refusal(
        "a square beyond its moves",
        plain(),
        C::Move {
            unit: 0,
            to: (20, 20),
        },
        E::Unreachable,
    ));
    out.push(refusal(
        "a square off the field",
        plain(),
        C::Move {
            unit: 0,
            to: (-1, 10),
        },
        E::Unreachable,
    ));
    out.push(refusal(
        "a square a unit stands on",
        plain(),
        C::Move {
            unit: 0,
            to: (4, 12),
        },
        E::Unreachable,
    ));
    out.push(refusal(
        "a blow at a distance",
        plain(),
        C::Attack { unit: 0, target: 2 },
        E::NotAdjacent,
    ));
    out.push(refusal(
        "a second blow after giving up the turn",
        {
            let mut b = plain();
            b.units[0].cell = (14, 10);
            after(b, &[C::Done { unit: 0 }])
        },
        C::Attack { unit: 0, target: 2 },
        E::AlreadyAttacked,
    ));
    out.push(refusal(
        "a shot by spearmen",
        plain(),
        C::Shoot { unit: 0, target: 2 },
        E::NoRangedAttack,
    ));
    let mut empty = plain();
    empty.units[1].set_ammo(0);
    out.push(refusal(
        "a shot with no arrows",
        empty,
        C::Shoot { unit: 1, target: 2 },
        E::OutOfAmmo,
    ));
    out.push(refusal(
        "a blow at a friend",
        {
            let mut b = plain();
            b.units[1].cell = (5, 11);
            b
        },
        C::Attack { unit: 0, target: 1 },
        E::BadTarget,
    ));
    let mut dead_target = plain();
    dead_target.units[2].kill();
    dead_target.units[2].status = Status::Dead;
    out.push(refusal(
        "a shot at the dead",
        dead_target,
        C::Shoot { unit: 1, target: 2 },
        E::BadTarget,
    ));
    out.push(refusal(
        "a shot at an invisible enemy no one sees",
        battle_of(
            &[(106 /* high_men_bowmen */, (4, 12))],
            &[(63 /* dark_elf_nightblades */, (18, 12))],
            1,
        ),
        C::Shoot { unit: 0, target: 1 },
        E::Unseen,
    ));

    // Walls.
    out.push(refusal(
        "spearmen at a wall",
        plain(),
        C::AttackWall {
            unit: 0,
            cell: (6, 10),
        },
        E::NotWallCrusher,
    ));
    let catapult = battle_of(
        &[(37 /* catapult */, (5, 10))],
        &[(104 /* high_men_spearmen */, (15, 10))],
        1,
    );
    out.push(refusal(
        "a catapult at open ground",
        catapult.clone(),
        C::AttackWall {
            unit: 0,
            cell: (6, 10),
        },
        E::NoWall,
    ));
    out.push(refusal(
        "a catapult's shot at open ground",
        catapult,
        C::ShootWall {
            unit: 0,
            cell: (9, 9),
        },
        E::NoWall,
    ));
    let walled = Ground::City {
        walled: true,
        fortress: false,
        flying: false,
    };
    let (mut far, _) = Case::new(&[37 /* catapult */], &[104 /* high_men_spearmen */], 1)
        .on(walled)
        .build();
    let wall = far.map.standing_walls()[0];
    out.push(refusal(
        "a catapult's blow at a far wall",
        far.clone(),
        C::AttackWall {
            unit: 0,
            cell: wall,
        },
        E::NotAdjacent,
    ));
    far.units[0].set_ammo(0);
    out.push(refusal(
        "a catapult's shot with no stones",
        far,
        C::ShootWall {
            unit: 0,
            cell: wall,
        },
        E::OutOfAmmo,
    ));
    let mut dark = Case::new(
        &[106 /* high_men_bowmen */],
        &[104 /* high_men_spearmen */],
        1,
    )
    .on(walled);
    dark.wall_of_darkness = true;
    let (dark, _) = dark.build();
    out.push(refusal(
        "a shot into a Wall of Darkness",
        dark,
        C::Shoot { unit: 0, target: 1 },
        E::WallOfDarkness,
    ));

    // Merging.
    out.push(refusal(
        "spearmen sinking",
        plain(),
        C::Merge { unit: 0 },
        E::CannotMerge,
    ));
    out.push(refusal(
        "spearmen coming up",
        plain(),
        C::Surface {
            unit: 0,
            to: (6, 6),
        },
        E::NotMerged,
    ));
    let wyrm = battle_of(
        &[
            (189 /* great_wyrm */, (5, 10)),
            (104 /* high_men_spearmen */, (5, 12)),
        ],
        &[(104 /* high_men_spearmen */, (15, 10)), (104, (15, 12))],
        1,
    );
    let sunk = after(wyrm.clone(), &[C::Merge { unit: 0 }]);
    out.push(refusal(
        "coming up in the turn it sank",
        sunk,
        C::Surface {
            unit: 0,
            to: (6, 6),
        },
        E::NotMerged,
    ));
    let up = after(wyrm, &[C::Merge { unit: 0 }, C::EndTurn, C::EndTurn]);
    out.push(refusal(
        "coming up where a unit stands",
        up.clone(),
        C::Surface {
            unit: 0,
            to: (15, 10),
        },
        E::Unreachable,
    ));
    let surfaced = after(
        up,
        &[C::Surface {
            unit: 0,
            to: (6, 6),
        }],
    );
    out.push(refusal(
        "sinking in the turn it came up",
        surfaced,
        C::Merge { unit: 0 },
        E::CannotMerge,
    ));

    // Spells.
    let bolt = C::Cast {
        spell: spell(83 /* fire_bolt */),
        aim: SpellAim::Unit(2),
        mana: 0,
    };
    let mut asked = plain();
    out.push(Refusal {
        raw: true,
        ..refusal(
            "a cast through apply",
            plain(),
            bolt.clone(),
            s(SpellError::NeedsGame),
        )
    });
    asked.casters = [None, None];
    out.push(refusal(
        "a cast with no wizard",
        asked,
        bolt.clone(),
        s(SpellError::NoWizard),
    ));
    out.push(refusal(
        "a second cast in a turn",
        after(plain(), std::slice::from_ref(&bolt)),
        bolt.clone(),
        s(SpellError::AlreadyCast),
    ));
    out.push(refusal(
        "a bolt at a friend",
        plain(),
        C::Cast {
            spell: spell(83 /* fire_bolt */),
            aim: SpellAim::Unit(0),
            mana: 0,
        },
        s(SpellError::Target(TargetError::NotEnemyUnit)),
    ));
    out.push(refusal(
        "a healing on an enemy",
        plain(),
        C::Cast {
            spell: spell(125 /* healing */),
            aim: SpellAim::Unit(2),
            mana: 0,
        },
        s(SpellError::Target(TargetError::NotYourUnit)),
    ));
    let mut ward = plain();
    ward.warded_realms.push(Realm::Chaos);
    out.push(refusal(
        "a chaos spell against a Spell Ward",
        ward,
        bolt,
        s(SpellError::Warded),
    ));
    let field = spell_for(Field::Darkness);
    let mut up = plain();
    up.raise_field(Side::Attacker, Field::Darkness, field);
    out.push(refusal(
        "a field spell that is up",
        up,
        C::Cast {
            spell: field,
            aim: SpellAim::None,
            mana: 0,
        },
        s(SpellError::AlreadyUp),
    ));
    let iron = C::Cast {
        spell: spell(24 /* iron_skin */),
        aim: SpellAim::Unit(0),
        mana: 0,
    };
    out.push(refusal(
        "an enchantment the unit has",
        after(plain(), &[iron.clone(), C::EndTurn, C::EndTurn]),
        iron,
        s(SpellError::AlreadyEnchanted),
    ));
    let stone = C::Cast {
        spell: spell(7 /* stone_skin */),
        aim: SpellAim::Unit(0),
        mana: 0,
    };
    out.push(refusal(
        "stone skin on iron skin",
        after(
            plain(),
            &[
                C::Cast {
                    spell: spell(24 /* iron_skin */),
                    aim: SpellAim::Unit(0),
                    mana: 0,
                },
                C::EndTurn,
                C::EndTurn,
            ],
        ),
        stone,
        s(SpellError::NotCumulative),
    ));
    out.push(refusal(
        "wraith form on a wraith",
        battle_of(
            &[(170 /* wraiths */, (5, 10))],
            &[(104 /* high_men_spearmen */, (15, 10))],
            1,
        ),
        C::Cast {
            spell: spell(181 /* wraith_form */),
            aim: SpellAim::Unit(0),
            mana: 0,
        },
        s(SpellError::AlreadyAble),
    ));
    let mut full = plain();
    full.max_side = 2;
    out.push(refusal(
        "a summon with the side full",
        full,
        C::Cast {
            spell: spell(90 /* fire_elemental */),
            aim: SpellAim::Tile((3, 3)),
            mana: 0,
        },
        s(SpellError::NoRoom),
    ));

    // A unit's own spells.
    let efreet = |mana: Option<i32>, innate: u16| {
        let mut b = battle_of(
            &[(162 /* efreet */, (5, 10))],
            &[(104 /* high_men_spearmen */, (15, 10))],
            1,
        );
        b.units[0].casting.innate.push(spell(innate));
        if let Some(m) = mana {
            b.units[0].set_mana(m);
        }
        b
    };
    out.push(refusal(
        "a unit's spell it does not have",
        plain(),
        C::UnitCast {
            unit: 0,
            spell: spell(83 /* fire_bolt */),
            aim: SpellAim::Unit(2),
            mana: 0,
        },
        s(SpellError::NotKnown),
    ));
    out.push(refusal(
        "a unit's spell beyond its mana",
        efreet(None, 172 /* possession */),
        C::UnitCast {
            unit: 0,
            spell: spell(172 /* possession */),
            aim: SpellAim::Unit(1),
            mana: 0,
        },
        s(SpellError::TooExpensive),
    ));
    out.push(refusal(
        "less mana than the spell's cost",
        efreet(None, 83 /* fire_bolt */),
        C::UnitCast {
            unit: 0,
            spell: spell(83 /* fire_bolt */),
            aim: SpellAim::Unit(1),
            mana: 1,
        },
        s(SpellError::TooLittle),
    ));
    let mut warded = efreet(None, 83 /* fire_bolt */);
    warded.warded_realms.push(Realm::Chaos);
    out.push(refusal(
        "a unit's chaos spell against a Spell Ward",
        warded,
        C::UnitCast {
            unit: 0,
            spell: spell(83 /* fire_bolt */),
            aim: SpellAim::Unit(1),
            mana: 0,
        },
        s(SpellError::Warded),
    ));
    out.push(refusal(
        "a unit's spell from a unit that is done",
        after(efreet(None, 83), &[C::Done { unit: 0 }]),
        C::UnitCast {
            unit: 0,
            spell: spell(83 /* fire_bolt */),
            aim: SpellAim::Unit(1),
            mana: 0,
        },
        E::NoMovesLeft,
    ));
    out.push(refusal(
        "a demon from spearmen",
        plain(),
        C::SummonDemon { unit: 0 },
        s(SpellError::NotKnown),
    ));
    let mut lord = battle_of(
        &[(173 /* demon_lord */, (5, 10))],
        &[(104 /* high_men_spearmen */, (15, 10))],
        1,
    );
    lord.max_side = 1;
    out.push(refusal(
        "a demon with the side full",
        lord,
        C::SummonDemon { unit: 0 },
        s(SpellError::NoRoom),
    ));
    out.push(refusal(
        "a demon of the other side's lord",
        battle_of(
            &[(104 /* high_men_spearmen */, (5, 10))],
            &[(173 /* demon_lord */, (15, 10))],
            1,
        ),
        C::SummonDemon { unit: 1 },
        E::NotYours,
    ));
    out
}

#[test]
fn every_refusal_leaves_the_battle_as_it_was_dice_and_all() {
    let mut wrong = Vec::new();
    for r in every_refusal() {
        let mut b = r.battle.clone();
        let got = if r.raw {
            b.apply(r.command.clone())
        } else {
            act(&mut b, &r.world, r.command.clone())
        };
        if got != Err(r.want) {
            wrong.push(format!(
                "{}: {:?} gave {got:?}, not {:?}",
                r.what, r.command, r.want
            ));
        } else if b != r.battle || b.rng.draws() != r.battle.rng.draws() {
            wrong.push(format!("{}: refused, and the battle changed", r.what));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_refusal_is_reached_here_or_named_as_given_elsewhere() {
    let reached: BTreeSet<String> = every_refusal()
        .into_iter()
        .map(|r| variant(r.want))
        .collect();
    for v in EVERY_VARIANT {
        let elsewhere = NOT_GIVEN_HERE.iter().any(|(n, _)| *n == v);
        assert!(
            reached.contains(v) != elsewhere,
            "{v}: reached {} and named as given elsewhere {elsewhere}",
            reached.contains(v)
        );
    }
    // The list names every variant: each name the match gives is in it.
    for r in every_refusal() {
        assert!(EVERY_VARIANT.contains(&variant(r.want).as_str()));
    }
}

/// The sentences of the refusals, as the client reads them (`f4x-lang`).
fn texts(file: &str) -> std::collections::BTreeMap<String, ron::Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../f4x-lang/content/text/en")
        .join(file);
    ron::from_str(&std::fs::read_to_string(path).expect("the text file")).expect("a map of texts")
}

#[test]
fn every_refusal_has_its_sentence_in_the_shipped_text() {
    let battle = texts("refuse_battle.ron");
    let all: Vec<BattleError> = {
        use BattleError as E;
        let mut v = vec![
            E::Over,
            E::NoSuchUnit,
            E::NotYours,
            E::NoMovesLeft,
            E::Unreachable,
            E::NotAdjacent,
            E::OutOfRange,
            E::AlreadyAttacked,
            E::NoRangedAttack,
            E::OutOfAmmo,
            E::BadTarget,
            E::Unseen,
            E::NoWall,
            E::NotWallCrusher,
            E::WallOfDarkness,
            E::CannotMerge,
            E::NotMerged,
        ];
        use SpellError as S;
        for s in [
            S::NeedsGame,
            S::NoWizard,
            S::AlreadyCast,
            S::NotKnown,
            S::NotForBattle,
            S::Unsupported,
            S::TooExpensive,
            S::TooLittle,
            S::NoRoom,
            S::AlreadyUp,
            S::AlreadyEnchanted,
            S::NotCumulative,
            S::AlreadyAble,
            S::Warded,
        ] {
            v.push(E::Spell(s));
        }
        v
    };
    assert_eq!(
        all.len() + 1,
        EVERY_VARIANT.len(),
        "one of each, Target aside"
    );
    for e in all {
        assert!(
            battle.contains_key(e.key()),
            "{e:?}: {} is not in refuse_battle.ron",
            e.key()
        );
    }
    // The aims the battle refuses name a sentence of the spells' refusals.
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for r in every_refusal() {
        if let BattleError::Spell(SpellError::Target(t)) = r.want {
            keys.insert(t.key());
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-lang/content/text/en");
    let mut all_texts = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).expect("the text folder") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "ron") {
            all_texts.extend(texts(&path.file_name().expect("a name").to_string_lossy()));
        }
    }
    for k in keys {
        assert!(all_texts.contains_key(k), "{k} is in no text file");
    }
}

#[test]
fn a_spell_is_refused_by_kind_where_the_stacking_rules_say_and_the_wizard_may_confirm_a_pointless_one(
) {
    // AlreadyEnchanted and AlreadyAble only say the cast would do nothing: confirmed, it goes.
    let b = after(
        plain(),
        &[
            BattleCommand::Cast {
                spell: spell(24 /* iron_skin */),
                aim: SpellAim::Unit(0),
                mana: 0,
            },
            BattleCommand::EndTurn,
            BattleCommand::EndTurn,
        ],
    );
    let iron = spell(24 /* iron_skin */);
    let def = b.content.rules.spells.get(iron).clone();
    let kind = SpellType::of(iron, &def).expect("a battle spell");
    let mut world = StubWorld::sourced(&b);
    assert_eq!(
        b.check_aim(&world, Side::Attacker, iron, &def, &kind, SpellAim::Unit(0)),
        Err(SpellError::AlreadyEnchanted)
    );
    assert!(SpellError::AlreadyEnchanted.is_pointless());
    world.confirmed = true;
    assert_eq!(
        b.check_aim(&world, Side::Attacker, iron, &def, &kind, SpellAim::Unit(0)),
        Ok(())
    );
    // NotCumulative is no pointless cast: confirming does not let it through.
    assert!(!SpellError::NotCumulative.is_pointless());
}
