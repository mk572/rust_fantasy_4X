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

## The figures of the others

| Method | What it gives | Screen |
|---|---|---|
| `strength_of(other)` | the round's strength of a known player (`world/tally.rs`): military, army, turns to the Spell of Mastery | Astrologer (from History) |
| `astrology()` | the Astrologer's scores and places, of the known wizards | Astrologer, the places on the Diplomat list |
| `power_history(other)` | the power of a known wizard over the turns | History (F4) |
| `mirror(other)` | a known wizard's sheet: name, banner, portrait, spell books, retorts, fame, personality, objective, gold, mana, heroes, the treaty with the viewer | Mirror (F9, the right-click on a rival) |
| `treaty_between(a, b)` | the treaty between two known players (the viewer may be one of them) | Diplomat list (the panel of a contact's treaties), Mirror |

## Trade

| Method | What it gives | Screen |
|---|---|---|
| `trade_goods(owner, to, kind)` | what `owner` could hand to `to` of one kind (spells `to` lacks and may learn, items, units, heroes), each with its worth to `to`; both known to the viewer, one of them the viewer | Trade (the lists to give from and to ask from) |

## The map

These were there before and stay as they are: `seen_units_of`, `hostile_at`, `enemies_near` (units in sight),
`known_cities`, `city_at`, `city_owner`, `city_report` (the cities found and what a city's screen shows of
another's city), `explored`, `lair_sites`, `towers`, `nodes`.

## What no screen shows

Nothing here answers these, so neither the AI nor a client knows them: another player's research and the spells
it knows beyond those `trade_goods` lists, its cities not found, its units out of sight, the unexplored map, and
another's memory or plans. A computer player that needs one of them guesses it from what it knows, as a human
must.
