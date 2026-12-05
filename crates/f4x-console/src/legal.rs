//! Legal commands: what a player may do in normal play, one per action of the client.
//! They build the same `Command`s the client does and send them through `World::apply`.
//!
//! Tests: in `tests.rs`, through the console.

use f4x_battle::battle::BattleCommand;
use f4x_core::city::production::ProductionItem;
use f4x_core::map::{Plane, Position};

use f4x_core::world::{Command, Rejection};

use crate::args::{city_by_serial, parse_pos, parse_target, parse_units, resolve, Args};
use crate::{CommandDef, ConsoleError, Ctx, Kind};

macro_rules! legal {
    ($name:literal, $usage:literal, $help:literal, $run:ident) => {
        CommandDef {
            name: $name,
            kind: Kind::Legal,
            usage: $usage,
            help: $help,
            run: $run,
        }
    };
}

pub const TABLE: &[CommandDef] = &[
    legal!("end", "end", "End your turn (the other wizards play, then the next turn begins).", end),
    legal!("undo", "undo", "Take back your last reversible action.", undo),
    legal!("move", "move <units> <x,y[,plane]>", "Move a stack one square. Units are numbers (12,13) or @x,y for the whole stack there. Moving into an enemy stack or city attacks it (a battle starts), and onto a guarded site assaults it.", mv),
    legal!("attack", "attack <units> <x,y[,plane]>", "The same as `move`, for attacking an adjacent square.", mv),
    legal!("auto", "auto <units> <x,y[,plane]>", "Fight the hostile stack on an adjacent square to the end without the tactical map (the battle AI plays both sides). The winner moves in and takes a city.", auto),
    legal!("goto", "goto <units> <x,y[,plane]>", "Give a stack a standing order to walk to a square, a step each turn.", goto),
    legal!("stop", "stop <units>", "Cancel standing orders.", stop),
    legal!("outpost", "outpost <unit> [name]", "A settler founds an outpost where it stands.", outpost),
    legal!("road", "road <units> [x,y ...]", "Engineers build a road where they stand, then along the squares given.", road),
    legal!("purify", "purify <units>", "Cleanse the corrupted square the stack stands on.", purify),
    legal!("meld", "meld <units>", "Meld a spirit of the stack into the magic node it stands on.", meld),
    legal!("shift", "shift <units>", "Move the stack to the same square of the other plane.", shift),
    legal!("gate", "gate <units> <x,y[,plane]>", "Teleport the stack through Earth Gates to another of your cities that has one (one move).", gate),
    legal!("enter", "enter <units> <x,y[,plane]>", "Assault a guarded site (tower, node or lair) the stack stands next to.", enter),
    legal!("produce", "produce <city> <building|unit|trade|housing>", "Set what a city builds. Ids or names; `options` lists what is possible.", produce),
    legal!("queue", "queue <city> [building|unit|trade|housing ...]", "Set a city's build queue: what it builds now, then what follows, one word each (ids). With no item the city builds nothing.", queue),
    legal!("raze", "raze <city>", "Destroy the city you have just taken (before the turn ends): more fame lost, a tenth of its buildings' cost looted.", raze),
    legal!("buy", "buy <city>", "Pay gold to finish the current item at the next turn change.", buy),
    legal!("farmers", "farmers <city> <number>", "Set how many citizens farm.", farmers),
    legal!("balance-farmers", "balance-farmers", "Put just enough citizens on farms in all your cities to feed your people and army.", balance_farmers),
    legal!("sell", "sell <city> <building>", "Sell a building for its cost in gold.", sell),
    legal!("tax", "tax <rate>", "Set the tax rate (an index into the rate table).", tax),
    legal!("accept", "accept <offer> [name] [at=x,y]", "Take an offer (numbers are listed by `offers`); a hired hero gets the name if you give one. With several summoning circles, at=x,y names the one a hero or the mercenaries come to.", accept),
    legal!("equip", "equip <from> <to> [pay]", "Move an item between the vault, the award list and a hero's slots (vault:N, award:N, hero:UNIT:SLOT; see `items`); `pay` agrees to the mana a far-off hero costs.", equip),
    legal!("sell-item", "sell-item <vault:N|award:N>", "Sell a vault or award item for half its value in gold; the other wizards are offered it at that price in turn.", sell_item),
    legal!("scrap", "scrap <vault:N|award:N>", "Destroy a vault or award item for half its value in mana.", scrap),
    legal!("craft", "craft <enchant|artifact> <kind> <power,power|-> [charges:<spell>:<n>] [name...]", "Design an item and start casting Enchant Item or Create Artifact (kinds: sword, mace, axe, bow, staff, wand, misc, shield, chainmail, platemail; powers are ids of `item_powers.ron`).", craft),
    legal!("resurrect", "resurrect <hero> [at=x,y]", "Cast Resurrection on a dead hero, by the number or name `dead` lists; if it is paid over turns, give the hero once the cost is paid. With several summoning circles, at=x,y names the one it comes back to.", resurrect),
    legal!("reject", "reject <offer>", "Turn an offer down.", reject),
    legal!(
        "autobuild",
        "autobuild <city> off | <city> <buildings|units|both> <focus> [secondary-focus] [settlers[=pop]]",
        "Give a city an auto-builder plan (focus: magic, population, production, defense, offense, exploration, gold or balanced), or switch it off.",
        autobuild
    ),
    legal!("vizier", "vizier <on|off>", "The Grand Vizier chooses what your cities build when they finish a building.", vizier),
    legal!("power", "power <mana> <research> <skill>", "Split your power base between mana, research and casting skill (percent, summing to 100).", power),
    legal!("research", "research <spell>", "Choose the spell to research.", research),
    legal!("cast", "cast <spell> [target]", "Cast an overland spell. A target is unit:N, city:N, tile:x,y or player:N (a Spell Ward: ward:<city>:<realm>); give it now if the spell is paid in full this turn.", cast),
    legal!("target", "target <target>", "Aim a spell that has been paid for over several turns.", target),
    legal!("cancelcast", "cancelcast", "Give up the spell being cast.", cancelcast),
    legal!("resign", "resign", "Give up while banished: you are defeated and your cities go neutral.", resign),
    legal!("turnoff", "turnoff <spell>", "Turn off one of your own lasting spells that is on the wizard (a global enchantment).", turnoff),
    legal!("alchemy", "alchemy <amount> <gold|mana>", "Convert that much gold into mana (or mana into gold): two for one, one for one with Alchemy.", alchemy),
    legal!("bmove", "bmove <unit> <x,y>", "In battle: walk a unit to a square (`battle` lists unit numbers and squares).", bmove),
    legal!("battack", "battack <unit> <target>", "In battle: attack an adjacent enemy in melee.", battack),
    legal!("bshoot", "bshoot <unit> <target>", "In battle: fire at an enemy at a distance.", bshoot),
    legal!("bwall", "bwall <unit> <x,y>", "In battle: a wall crusher strikes the wall section at that square, next to it.", bwall),
    legal!("bshootwall", "bshootwall <unit> <x,y>", "In battle: a wall crusher fires at the wall section at that square.", bshootwall),
    legal!("ucast", "ucast <unit> <spell> [unit:N | tile:x,y] [mana:N]", "In battle: a unit casts a spell of its own (a hero's spell with its mana, an item's charge, a creature caster or an ability), instead of the wizard. The unit ends its turn (`uspells` lists what it can cast).", ucast),
    legal!("summondemon", "summondemon <unit>", "In battle: a unit with Creature Summoning (the Demon Lord) calls a demon to its side, for no mana; the unit ends its turn. A Demon Lord can do it three times a battle.", summondemon),
    legal!("bcast", "bcast <spell> [unit:N[@x,y] | tile:x,y] [mana:N]", "In battle: your wizard casts a spell (once a turn). Aim it at a battle unit (a recall: with several summoning circles, add the circle as @x,y) or a square; extra mana makes a bolt, a dispel or Counter Magic stronger (`bspells` lists what you can cast).", bcast),
    legal!("bvortex", "bvortex <n> <x,y>", "In battle: move your Magic Vortex number n (see `battle`) one square, once a turn.", bvortex),
    legal!("bmerge", "bmerge <unit>", "In battle: a unit with Merging sinks into the ground until its next turn.", bmerge),
    legal!("bsurface", "bsurface <unit> <x,y>", "In battle: a merged unit comes up on a free square.", bsurface),
    legal!("bdone", "bdone <unit>", "In battle: give up the rest of a unit's turn.", bdone),
    legal!("bend", "bend", "In battle: end your side's turn.", bend),
    legal!("bflee", "bflee", "In battle: leave; the other side wins.", bflee),
];

impl Ctx<'_> {
    /// Units from a list word, all of which must be the player's (override mode may act for
    /// anyone, and the line is then logged as an override).
    fn my_units(&mut self, a: &Args, i: usize) -> Result<Vec<hecs::Entity>, ConsoleError> {
        let units = parse_units(self.game, a.need(i, "units")?)?;
        let me = self.session.player;
        if units
            .iter()
            .any(|&u| self.game.units().unit_owner(u) != Some(me))
        {
            if !self.overriding() {
                return Err(ConsoleError::NotAllowed("those are not your units".into()));
            }
            self.bypassed = true;
        }
        Ok(units)
    }

    fn my_city(&mut self, a: &Args, i: usize) -> Result<hecs::Entity, ConsoleError> {
        let c = city_by_serial(self.game, a.int(i, "city number")? as u64)?;
        if self.game.economy().city_owner(c) != Some(self.session.player) {
            if !self.overriding() {
                return Err(ConsoleError::NotAllowed("that is not your city".into()));
            }
            self.bypassed = true;
        }
        Ok(c)
    }

    fn plane_of(&self, units: &[hecs::Entity]) -> Plane {
        units
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
            .map_or(Plane::Arcanus, |p| p.plane)
    }
}

/// An AI for each race player of `game`: the computer players the console lets play (its rival
/// wizards pass).
pub(crate) fn race_ais(game: &f4x_master::Game) -> Vec<f4x_ai::Ai> {
    f4x_ai::computer_ais(game)
        .into_iter()
        .filter(|ai| game.race_of_player(ai.player).is_some())
        .collect()
}

fn end(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    // The master runs the rest of the round: the other wizards pass (the console plays one
    // wizard), each race player is played by an AI of its own (made for this round: the console
    // keeps no computer player), the monsters roam, then the round ends and the next begins.
    if ctx.game.game_over().is_some() {
        // The game refuses every command once it is over; say so the usual way.
        return Err(ConsoleError::Refused(format!("{:?}", Rejection::GameOver)));
    }
    let events = f4x_ai::play_round(ctx.game, &mut race_ais(ctx.game));
    for e in &events {
        let text = crate::describe::event(ctx.game, e);
        ctx.say(text);
    }
    ctx.events.extend(events);
    Ok(())
}

fn undo(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let label = ctx
        .game
        .undo()
        .map_err(|e| ConsoleError::Refused(format!("{e:?}")))?;
    ctx.say(format!("undone: {label}"));
    Ok(())
}

fn mv(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let to = parse_pos(a.need(1, "destination")?, ctx.plane_of(&units))?;
    ctx.apply(Command::MoveStack { units, to })
}

fn auto(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let attackers = ctx.my_units(a, 0)?;
    let at = parse_pos(a.need(1, "target square")?, ctx.plane_of(&attackers))?;
    let me = ctx.session.player;
    let defenders = ctx
        .game
        .economy()
        .hostile_at(at, me)
        .filter(|d| !d.is_empty())
        .ok_or_else(|| {
            ConsoleError::NoSuch(format!("hostile units at {}", crate::describe::pos(at)))
        })?;
    ctx.apply(Command::AutoResolve {
        mana_budget: None,
        attackers,
        defenders,
    })
}

fn goto(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let to = parse_pos(a.need(1, "destination")?, ctx.plane_of(&units))?;
    ctx.apply(Command::GoTo { units, to })
}

fn stop(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    ctx.apply(Command::ClearOrders { units })
}

fn outpost(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let &[unit] = units.as_slice() else {
        return Err(ConsoleError::Usage("outpost takes one unit".into()));
    };
    let name = if a.len() > 1 {
        a.rest(1)
    } else {
        let used = ctx.game.economy().cities().len();
        ctx.game
            .units()
            .unit_def(unit)
            .and_then(|d| d.race.as_ref())
            .copied()
            .map(|r| ctx.game.city_name_for(r, used))
            .unwrap_or_else(|| format!("Outpost {}", used + 1))
    };
    ctx.apply(Command::SettleOutpost { unit, name })
}

fn road(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let plane = ctx.plane_of(&units);
    let path = a.words[1..]
        .iter()
        .map(|w| parse_pos(w, plane))
        .collect::<Result<Vec<Position>, _>>()?;
    ctx.apply(Command::BuildRoad { units, path })
}

fn purify(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    ctx.apply(Command::Purify { units })
}

fn meld(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    ctx.apply(Command::Meld { units })
}

fn shift(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    ctx.apply(Command::ShiftPlane { units })
}

fn gate(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let to = parse_pos(a.need(1, "city")?, ctx.plane_of(&units))?;
    ctx.apply(Command::EarthGate { units, to })
}

fn enter(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let units = ctx.my_units(a, 0)?;
    let to = parse_pos(a.need(1, "site")?, ctx.plane_of(&units))?;
    ctx.apply(Command::EnterSite { units, to })
}

fn production_item(ctx: &Ctx, text: &str) -> Result<ProductionItem, ConsoleError> {
    let rules = &ctx.game.content().rules;
    match text.to_lowercase().as_str() {
        "trade" | "tradegoods" | "trade_goods" => return Ok(ProductionItem::TradeGoods),
        "housing" => return Ok(ProductionItem::Housing),
        _ => {}
    }
    if let Ok(b) = resolve(&rules.buildings, text, |d| &d.id, "building") {
        return Ok(ProductionItem::Building(b));
    }
    resolve(&rules.units, text, |d| &d.id, "building or unit").map(ProductionItem::Unit)
}

fn produce(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    let item = production_item(ctx, &a.rest(1))?;
    ctx.apply(Command::SetProduction { city, item })
}

fn queue(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    let items = a
        .words
        .iter()
        .skip(1)
        .map(|word| production_item(ctx, word))
        .collect::<Result<Vec<_>, _>>()?;
    ctx.apply(Command::SetBuildQueue { city, items })
}

fn buy(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    ctx.apply(Command::BuyProduction { city })
}

fn raze(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    let player = ctx.session.player;
    ctx.apply(Command::RazeCity { player, city })
}

fn farmers(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    let farmers = a.int(1, "number of farmers")?.max(0) as u32;
    ctx.apply(Command::SetFarmers { city, farmers })
}

fn balance_farmers(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let player = ctx.session.player;
    ctx.apply(Command::BalanceFarmers { player })
}

fn sell(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let city = ctx.my_city(a, 0)?;
    let building = resolve(
        &ctx.game.content().rules.buildings,
        &a.rest(1),
        |d| &d.id,
        "building",
    )?;
    ctx.apply(Command::SellBuilding { city, building })
}

fn tax(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let rate = a.int(0, "rate")?.clamp(0, 255) as u8;
    let player = ctx.session.player;
    ctx.apply(Command::SetTaxRate { player, rate })
}

fn autobuild(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    use f4x_core::city::autobuild::{BuildPlan, Focus, Mix};
    let city = ctx.my_city(a, 0)?;
    let first = a.need(1, "off, or buildings, units or both")?;
    if first.eq_ignore_ascii_case("off") {
        ctx.apply(Command::SetAutoBuild { city, plan: None })?;
        ctx.say("Auto-builder off");
        return Ok(());
    }
    let mix = Mix::parse(first)
        .ok_or_else(|| ConsoleError::Parse(format!("{first:?} is not buildings, units or both")))?;
    let word = a.need(2, "a focus")?;
    let primary = Focus::parse(word)
        .ok_or_else(|| ConsoleError::Parse(format!("{word:?} is not a focus")))?;
    let mut plan = BuildPlan {
        mix,
        primary,
        ..BuildPlan::default()
    };
    for i in 3..a.words.len() {
        let w = a.words[i].to_lowercase();
        if let Some(rest) = w.strip_prefix("settlers") {
            plan.settlers = true;
            if let Some(n) = rest.strip_prefix('=') {
                plan.min_settler_pop = n
                    .parse()
                    .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a population")))?;
            }
        } else if let Some(f) = Focus::parse(&w).filter(|f| *f != Focus::Balanced) {
            plan.secondary = Some(f);
        } else {
            return Err(ConsoleError::Parse(format!(
                "{w:?} is not a focus or settlers"
            )));
        }
    }
    ctx.apply(Command::SetAutoBuild {
        city,
        plan: Some(plan),
    })?;
    ctx.say(format!(
        "Auto-builder on: {} / {}{}{}",
        mix.name(),
        primary.name(),
        plan.secondary
            .map(|f| format!(" then {}", f.name()))
            .unwrap_or_default(),
        if plan.settlers { ", settlers" } else { "" }
    ));
    Ok(())
}

fn vizier(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let on = match a.need(0, "on or off")?.to_lowercase().as_str() {
        "on" | "yes" | "1" => true,
        "off" | "no" | "0" => false,
        other => return Err(ConsoleError::Parse(format!("{other:?} is not on or off"))),
    };
    let player = ctx.session.player;
    ctx.apply(Command::SetGrandVizier { player, on })?;
    ctx.say(format!("Grand Vizier {}", if on { "on" } else { "off" }));
    Ok(())
}

fn power(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let part = |i, what| a.int(i, what).map(|v| v.clamp(0, 100) as u8);
    let (mana, research, skill) = (part(0, "mana")?, part(1, "research")?, part(2, "skill")?);
    let player = ctx.session.player;
    ctx.apply(Command::SetPowerSplit {
        player,
        mana,
        research,
        skill,
    })
}

fn spell_arg(ctx: &Ctx, text: &str) -> Result<f4x_def::rules::SpellId, ConsoleError> {
    resolve(&ctx.game.content().rules.spells, text, |d| &d.id, "spell")
}

fn research(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let spell = spell_arg(ctx, &a.rest(0))?;
    let player = ctx.session.player;
    ctx.apply(Command::SetResearch { player, spell })
}

fn cast(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let target = match a.words.last().filter(|w| w.contains(':')) {
        Some(t) => Some(parse_target(ctx.game, t)?),
        None => None,
    };
    let name_words = a.len() - usize::from(target.is_some());
    let spell = spell_arg(ctx, &a.words[..name_words].join(" "))?;
    let player = ctx.session.player;
    ctx.apply(Command::CastSpell {
        extra: 0,
        player,
        spell,
        target,
    })
}

fn target(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let target = parse_target(ctx.game, a.need(0, "target")?)?;
    let player = ctx.session.player;
    ctx.apply(Command::ResolveCast { player, target })
}

fn cancelcast(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let player = ctx.session.player;
    ctx.apply(Command::CancelCast { player })
}

fn resign(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let player = ctx.session.player;
    ctx.apply(Command::Resign { player })
}

fn turnoff(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let spell = crate::args::resolve(
        &ctx.game.content().rules.spells,
        a.need(0, "spell")?,
        |d| &d.id,
        "spell",
    )?;
    let player = ctx.session.player;
    ctx.apply(Command::TurnOffSpell { player, spell })
}

fn alchemy(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let amount = a.int(0, "amount")? as i32;
    let gold_to_mana = match a.need(1, "gold or mana")? {
        "gold" => true,
        "mana" => false,
        other => {
            return Err(ConsoleError::Usage(format!(
                "convert gold or mana, not {other:?}"
            )))
        }
    };
    let player = ctx.session.player;
    ctx.apply(Command::Alchemy {
        player,
        amount,
        gold_to_mana,
    })
}

fn battle_unit(a: &Args, i: usize) -> Result<usize, ConsoleError> {
    Ok(a.int(i, "battle unit number")?.max(0) as usize)
}

fn battle_pos(text: &str) -> Result<(i32, i32), ConsoleError> {
    let bad = || ConsoleError::Parse(format!("{text:?} is not a battle square (x,y)"));
    let (x, y) = text.split_once(',').ok_or_else(bad)?;
    Ok((x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?))
}

/// A battle order is only the console player's when that player's side is the one to play.
fn battle_order(ctx: &mut Ctx, order: BattleCommand) -> Result<(), ConsoleError> {
    let b = ctx
        .game
        .battle()
        .ok_or_else(|| ConsoleError::NoSuch("battle in progress".into()))?;
    if b.player_of(b.active) != ctx.session.player {
        if !ctx.overriding() {
            return Err(ConsoleError::NotAllowed(
                "it is not your side's turn".into(),
            ));
        }
        ctx.bypassed = true;
    }
    ctx.apply(Command::Battle(order))
}

fn bmove(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Move {
        unit: battle_unit(a, 0)?,
        to: battle_pos(a.need(1, "square")?)?,
    };
    battle_order(ctx, order)
}

fn battack(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Attack {
        unit: battle_unit(a, 0)?,
        target: battle_unit(a, 1)?,
    };
    battle_order(ctx, order)
}

fn bshoot(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Shoot {
        unit: battle_unit(a, 0)?,
        target: battle_unit(a, 1)?,
    };
    battle_order(ctx, order)
}

fn bwall(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::AttackWall {
        unit: battle_unit(a, 0)?,
        cell: battle_pos(a.need(1, "square")?)?,
    };
    battle_order(ctx, order)
}

fn bshootwall(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::ShootWall {
        unit: battle_unit(a, 0)?,
        cell: battle_pos(a.need(1, "square")?)?,
    };
    battle_order(ctx, order)
}

/// The aim, mana and spell name of a `bcast` or `ucast`.
fn cast_words(
    words: &[String],
) -> Result<(f4x_battle::battle::SpellAim, u32, Vec<&str>), ConsoleError> {
    use f4x_battle::battle::SpellAim;
    let mut aim = SpellAim::None;
    let mut mana = 0;
    let mut name = Vec::new();
    for word in words {
        if let Some(n) = word.strip_prefix("mana:") {
            mana = n
                .parse()
                .map_err(|_| ConsoleError::Parse(format!("{n:?} is not an amount of mana")))?;
        } else if let Some(n) = word.strip_prefix("unit:") {
            // `unit:N@x,y[,plane]`: the summoning circle a recall goes to.
            let (n, circle) = match n.split_once('@') {
                Some((n, at)) => (
                    n,
                    Some(crate::args::parse_pos(at, f4x_core::map::Plane::Arcanus)?),
                ),
                None => (n, None),
            };
            let unit = n
                .parse()
                .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a battle unit")))?;
            aim = match circle {
                Some(at) => SpellAim::UnitTo(unit, at),
                None => SpellAim::Unit(unit),
            };
        } else if let Some(c) = word.strip_prefix("tile:") {
            aim = SpellAim::Tile(battle_pos(c)?);
        } else {
            name.push(word.as_str());
        }
    }
    Ok((aim, mana, name))
}

fn bcast(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let (aim, mana, name) = cast_words(a.words)?;
    let spell = spell_arg(ctx, &name.join(" "))?;
    battle_order(ctx, BattleCommand::Cast { spell, aim, mana })
}

fn summondemon(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let unit = battle_unit(a, 0)?;
    battle_order(ctx, BattleCommand::SummonDemon { unit })
}

fn ucast(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let unit = battle_unit(a, 0)?;
    let (aim, mana, name) = cast_words(a.words.get(1..).unwrap_or(&[]))?;
    let spell = spell_arg(ctx, &name.join(" "))?;
    battle_order(
        ctx,
        BattleCommand::UnitCast {
            unit,
            spell,
            aim,
            mana,
        },
    )
}

fn bvortex(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::MoveVortex {
        index: a.int(0, "vortex number")? as usize,
        to: battle_pos(a.need(1, "square")?)?,
    };
    battle_order(ctx, order)
}

fn bmerge(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Merge {
        unit: battle_unit(a, 0)?,
    };
    battle_order(ctx, order)
}

fn bsurface(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Surface {
        unit: battle_unit(a, 0)?,
        to: battle_pos(a.need(1, "square")?)?,
    };
    battle_order(ctx, order)
}

fn bdone(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let order = BattleCommand::Done {
        unit: battle_unit(a, 0)?,
    };
    battle_order(ctx, order)
}

fn bend(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    battle_order(ctx, BattleCommand::EndTurn)
}

fn bflee(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    battle_order(ctx, BattleCommand::Flee)
}

/// The 0-based index of the offer a player numbered from 1.
fn offer_index(a: &Args) -> Result<usize, ConsoleError> {
    let n = a.int(0, "offer number")?;
    usize::try_from(n - 1).map_err(|_| ConsoleError::Parse(format!("no offer number {n}")))
}

/// The summoning circle of `at=x,y[,plane]`, when given: asked for when the wizard has several.
fn circle_option(
    options: &[(&str, &str)],
) -> Result<Option<f4x_core::map::Position>, ConsoleError> {
    options
        .iter()
        .find(|(k, _)| *k == "at")
        .map(|(_, v)| crate::args::parse_pos(v, f4x_core::map::Plane::Arcanus))
        .transpose()
}

fn accept(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let index = offer_index(a)?;
    let (plain, options) = a.split_options();
    let name = (plain.len() > 1).then(|| plain[1..].join(" "));
    let at = circle_option(&options)?;
    let player = ctx.session.player;
    ctx.apply(Command::AcceptOffer {
        player,
        index,
        name,
        at,
    })
}

fn reject(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let index = offer_index(a)?;
    let player = ctx.session.player;
    ctx.apply(Command::RejectOffer { player, index })
}

fn equip(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let from = crate::args::parse_item_spot(ctx.game, a.need(0, "from")?)?;
    let to = crate::args::parse_item_spot(ctx.game, a.need(1, "to")?)?;
    let pay = a.get(2) == Some("pay");
    let player = ctx.session.player;
    ctx.apply(Command::MoveItem {
        player,
        from,
        to,
        pay,
    })
}

fn scrap(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    use f4x_core::item::armory::{ItemSpot, Spot};
    let from = match crate::args::parse_item_spot(ctx.game, a.need(0, "place")?)? {
        ItemSpot::Vault(i) => Spot::Vault(i),
        ItemSpot::Hero(..) => {
            return Err(ConsoleError::Parse("only the vault can be scrapped".into()))
        }
    };
    let player = ctx.session.player;
    ctx.apply(Command::ScrapItem { player, from })
}

fn sell_item(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    use f4x_core::item::armory::{ItemSpot, Spot};
    let from = match crate::args::parse_item_spot(ctx.game, a.need(0, "place")?)? {
        ItemSpot::Vault(i) => Spot::Vault(i),
        ItemSpot::Hero(..) => return Err(ConsoleError::Parse("only the vault can be sold".into())),
    };
    let player = ctx.session.player;
    ctx.apply(Command::SellItem { player, from })?;
    // The computer players answer at once, round the cycle.
    let ais = f4x_ai::computer_ais(ctx.game);
    let events = f4x_ai::answer_resales(ctx.game, &ais);
    for e in &events {
        let text = crate::describe::event(ctx.game, e);
        ctx.say(text);
    }
    ctx.events.extend(events);
    Ok(())
}

fn resurrect(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let (plain, options) = a.split_options();
    let which = plain.join(" ");
    let circle = circle_option(&options)?;
    let kind = {
        let units = ctx.game.units();
        let raisable = units.raisable_heroes();
        match which.parse::<usize>() {
            Ok(kind) => kind,
            Err(_) => *raisable
                .iter()
                .find(|&&k| {
                    units
                        .hero_type_name(k)
                        .is_some_and(|n| n.eq_ignore_ascii_case(&which))
                })
                .ok_or_else(|| ConsoleError::NoSuch(format!("dead hero {which:?}")))?,
        }
    };
    let player = ctx.session.player;
    let target = match circle {
        Some(at) => f4x_core::rules::exec::Target::HeroAt(kind, at),
        None => f4x_core::rules::exec::Target::Hero(kind),
    };
    // A cast paid over turns takes its hero when it is done.
    let paid = ctx.game.wizard(player).and_then(|w| w.casting_paid());
    match paid {
        Some(_) => ctx.apply(Command::ResolveCast { player, target }),
        None => {
            let Some(spell) =
                f4x_core::spell::hero::HeroSummon::Resurrection.spell_in(&ctx.game.content().rules)
            else {
                return Err(ConsoleError::NoSuch("a Resurrection spell".into()));
            };
            ctx.apply(Command::CastSpell {
                extra: 0,
                player,
                spell,
                target: Some(target),
            })
        }
    }
}

fn craft(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    use f4x_core::item::crafting::{Craft, ItemDesign};
    use f4x_def::rules::ItemKind;
    let craft = match a.need(0, "enchant or artifact")? {
        "enchant" | "enchant_item" => Craft::EnchantItem,
        "artifact" | "create_artifact" => Craft::CreateArtifact,
        other => {
            return Err(ConsoleError::Parse(format!(
                "{other:?} is not enchant or artifact"
            )))
        }
    };
    let kind = match a.need(1, "kind")? {
        "sword" => ItemKind::Sword,
        "mace" => ItemKind::Mace,
        "axe" => ItemKind::Axe,
        "bow" => ItemKind::Bow,
        "staff" => ItemKind::Staff,
        "wand" => ItemKind::Wand,
        "misc" => ItemKind::Misc,
        "shield" => ItemKind::Shield,
        "chainmail" => ItemKind::Chainmail,
        "platemail" => ItemKind::Platemail,
        other => {
            return Err(ConsoleError::Parse(format!(
                "{other:?} is not an item kind"
            )))
        }
    };
    let powers = match a.need(2, "powers")? {
        "-" => Vec::new(),
        list => list
            .split(',')
            .map(|p| resolve(&ctx.game.content().rules.item_powers, p, |d| &d.id, "power"))
            .collect::<Result<Vec<_>, _>>()?,
    };
    let mut charges = None;
    let mut name_from = 3;
    if let Some(spec) = a.get(3).and_then(|w| w.strip_prefix("charges:")) {
        let (spell, n) = spec
            .split_once(':')
            .ok_or_else(|| ConsoleError::Parse("charges:<spell>:<n>".into()))?;
        let n: u32 = n
            .parse()
            .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a number of charges")))?;
        charges = Some((spell_arg(ctx, spell)?, n));
        name_from = 4;
    }
    let design = ItemDesign {
        name: a.rest(name_from),
        kind,
        icon: kind.icon_range().0,
        powers,
        charges,
    };
    let player = ctx.session.player;
    ctx.apply(Command::CraftItem {
        player,
        craft,
        design,
    })
}
