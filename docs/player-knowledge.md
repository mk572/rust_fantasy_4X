# What a player knows of the others

**Decided by the user, 5 December 2026 (task 906).** A player, human or computer, knows of the others what
the client's screens show the human, and nothing more. The computer player reads it through the same methods
the client draws those screens from, so the two cannot drift apart: a screen that shows something new adds it
to these methods, and the AI may then use it; the AI never reads past them.

The methods are on `PlayerView` (`f4x-core`, `player/view/knowledge.rs`), the view of one player. Each answers
`None` (or leaves a player out) for a player the viewer does not know.

## Who is known

A player knows itself and the players it has met (`have_met`). The monsters' player is never met; it shows
only through its units and lairs on the map.

| Method | What it gives | Screen |
|---|---|---|
| `knows(other)` | whether the viewer knows `other`: itself or met | all of the below |
| `contacts()` | the players met that take part in diplomacy and are not dormant, in turn order | Diplomat list (F5) |
| `partners()` | the contacts that are not out of diplomacy (a defeated wizard, `diplomacy.md`): those a computer player weighs | Diplomat list |
| `out_of_diplomacy()` | whether the viewer itself is out of diplomacy (defeated, or a race with nothing left, perhaps since this turn began) | |
| `wizards_known()` | the living wizards known, the viewer among them | Astrologer, Mirror |
| `is_wizard(p)`, `race_of_player(p)` | whether a player is a wizard; the race of a race player | Diplomat list |
| `is_defeated_player(p)`, `is_banished(other)` | a player out of the game; a known wizard banished (both announced) | Diplomat list, news |

## The figures of the others

| Method | What it gives | Screen |
|---|---|---|
| `strength_of(other)` | the round's strength of a known player (`world/tally.rs`): military, army, turns to the Spell of Mastery | Astrologer (from History) |
| `astrology()` | the Astrologer's scores and places, of the known wizards | Astrologer, the places on the Diplomat list |
| `power_history(other)` | the power of a known wizard over the turns | History (F4) |
| `mirror(other)` | a known wizard's sheet, a handle read one line at a time: `name`, `banner`, `portrait`, `books`, `books_in(realm)`, `retorts`, `retort_stat(stat, base)` (what its retorts make of a figure), `fame`, `personality`, `objective`, `treasury`, `heroes`, `treaty` (with the viewer) | Mirror (F9, the right-click on a rival) |
| `treaty_between(a, b)` | the treaty between two known players (the viewer may be one of them) | Diplomat list (the panel of a contact's treaties), Mirror |
| `war_age(a, b)` | since which round two known players have been at war | the declaration's news |
| `globals_of(other)` | the global enchantments a known wizard keeps | the casting's news, the Enchantments list |
| `cities_found_of(other)` | how many of another's cities the viewer has found (its own count for itself) | the map, the Cities list |

## Trade

| Method | What it gives | Screen |
|---|---|---|
| `trade_goods(owner, to, kind)` | what `owner` could hand to `to` of one kind (spells `to` lacks and may learn, items, unit lots, heroes), each with its worth to `to`; both known to the viewer, one of them the viewer | Trade (the lists to give from and to ask from) |
| `worth(holder, goods)`, `spell_worth(holder, spell)` | what goods are worth in gold to a known player | Trade (the worth by each thing) |
| `can_hand_over(owner, to, goods)`, `giveable_unit`, `giveable_hero` | whether known players could hand the goods over now | Trade (what it offers) |
| `proposal_allowed(from, to, kind)` | whether a proposal of the viewer's, or to it, may be put now | Diplomacy (the entries it greys out) |
| `my_lot_units(lot)`, `lot_of(unit)` | the viewer's own units of a lot (the one that goes unchosen first), the lot of one of its units | Trade (which of its units goes) |
| `map_news(other)` | how many squares a known player's world map holds and how many of them the viewer has not explored (the user, 5 December 2026, task 906) | Diplomacy (the swap of maps: the Exchange menu and the offer of a swap) |

Of another's units a trade partner sees the kind and the level, not where they stand (the user, 5 December 2026,
task 910): the list shows each kind and level once (a `UnitLot`), however many units of it the owner has. The giver
chooses which unit goes (`DiplomacyCommand::PickUnit`, known to the giver only), and may send the last defender of a
city; the unit appears at the receiver's summoning circle, so the receiver does not learn where it stood. Whether to
part with a last defender is for the owner to weigh when it answers, not for the asker to guess.

The AI words these in `crates/f4x-ai/src/known.rs` (`treaty`, `personality`, `players`, `at_war`, `gold`,
`spells_to_hand`, `race`), so that an unknown player reads as a stranger: no treaty, the default temper, no gold.

## The game

`settings()`, `land_size()`, `city_allowance()`, `trespassers()` (the players whose units stand in the viewer's
borders): what the game's setup and the viewer's own map show. The round is the master's (`Seat::round`).

## The player's own turn

`player/view/turn.rs`: what the game asks of the player and its own things, as the client's dialogs show them.
`upkeep_shortfall`, `treasury_shortfall`, `item_overflow` (what to let go); `trespass_choices` (the partners it
has warned for the last time); `my_proposals`, `is_call_to_arms` (its own proposals); `time_stopper`,
`planar_seal_active` (announced globals); `in_battle` (a battle it fights). Of its own units: `task_destination`,
`attackers_reaching`, `can_attack_onto`, `blocker_at`, `why_no_path`, `ship_room`, `is_bridge`, `hero_slots`,
`carried`, `hero_mana`; of its own cities `has_gate`, `sold_this_turn`, `sale_price`. Another's unit answers
nothing here. `owner_of` names the owner of its own units and of another's in sight that it can make out, and
`known_army_at` and `room_at` count only those on a square.

## The map

These were there before and stay as they are: `seen_units_of`, `hostile_at`, `enemies_near` (units in sight),
`known_cities`, `city_at`, `city_owner`, `city_report` (the cities found and what a city's screen shows of
another's city), `explored`, `lair_sites`, `towers`, `nodes`.

## What no screen shows

Nothing here answers these, so neither the AI nor a client knows them: another player's research and the spells
it knows beyond those `trade_goods` lists, its cities not found, its units out of sight, the unexplored map, and
another's memory or plans. A computer player that needs one of them guesses it from what it knows, as a human
must.
