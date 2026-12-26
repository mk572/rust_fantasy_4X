# Deliberate departures from the original

Where the game does **not** do what the original does, so nobody "fixes" it back. Priorities:
`design.md` section 1. Not here: rules not yet built (tasks) and the original's bugs that are simply fixed.
Version mods switch many of these; "v1.31" and "v1.6" name those sets (`modding.md`). Section numbers are
cited by code: keep them.

## 1. The AI and neutral players
- Difficulty bonuses of computer wizards are settings (`game-settings.md`). Other human/AI differences in the
  original's rules are not copied.
- The AI razes by weighing, not by a roll (`raze.rs`).
- No AI decisions in the core; the AI sees only a `PlayerView`.
- No crowding rule: a unit put on a square is never refused. The limits are the battle side, the walking limit
  (`max_tile`, double on a tower) and a sanity limit of 100.
- Neutral cities and units get no special rules.

## 2. Neutral cities
- One neutral player per race (the original: one shared owner, no treasury), played by the standard AI:
  builds, fights and does diplomacy by the ordinary rules, without magic (its power becomes gold).
- They pay upkeep, so starting garrisons are cut to what the city can feed.
- Monsters and lair guards have the owner `MONSTERS`, with no upkeep.

## 3. Sieges
- The field is mirrored in the rules (city at high x); the client draws the original's picture.
- Loot of an independent city is a share of its treasury, not dice per citizen.
- Buildings fall with the documented chance (city damage plus 10 percent).
- Razing is always a second step after taking a city; outposts are destroyed.
- Flyers may be over the corner towers of a walled city (`city_wall.flyers_over_towers`); the original shuts those
  squares to everyone (ReMoM `Update_Move_Map_City_Area_Restrictions`).

## 4. The starting setup
- Fortress sites are the nearest fit to a spread-out anchor, using one distance measure.
- No two wizards share a race while a free one remains; a race from the wrong plane is refused.
- Up to twelve units on a square in v1.31 (original nine), twenty in v1.6; a battle side stays nine.

## 5. Special spells
- Word of Recall into a full circle is refused (the original evicts a unit); a failed cast refunds mana.
- Plane Shift uses the ordinary movement rule for the destination.
- Earth Lore explores a block centred on the chosen square.

## 5b. Starting spells
The AI's main-realm spells follow the wiki (the original's code is off by one).

## 6. Spell of Mastery research cost
60,000 less half the research cost of every spell known, starting spells included.

## 7. The wizard sheet
Books on the shelf cycle through their three pictures. Heroes are listed by class.

## 8. Item names
Two pairs of same-named items are told apart as I and II.

## 9. Elven Archer and Knight
The original's table swaps the names; hero type 30 (bow) is the Elven Archer, 31 the Knight.

## 10. Items and crafting
- Attack powers apply to melee and ranged alike; the designed item is what is made; full value is kept.
- Books limit only crafting, never what is offered or found. The value test works as intended (cost between
  half the value and the value). Artifact power count follows the drawn kind.
- An unbought prefab item returns to the pool. The vault is unlimited.
- A lair's spell treasure is one the wizard can use (books or arcane, unknown, never Mastery or Return).

## 11. Heroes
- One set of 35 heroes for the whole game, not one per wizard; no limit of six.
- State is `Free`, `Serving`, `Dead`, `Gone`; fled-and-lost or spell-killed heroes are dead and can be
  resurrected (the wizard names which).
- Arcane Power needs a magic ranged attack; Lucky draws nothing else; Legendary adds fame; Charmed is a real
  stat; Leadership excludes the undead; one tier per ability.
- Free heroes are drawn among all that qualify; hero spells that would find nobody are refused before paying.
- Recall Hero leaves the field with no risk.

### Offers
Computer wizards meet the merchant too; each uses its own fame; price tests come after the Charismatic
discount; companies can be level 2; mercenaries are drawn from a proper list (none before turn 30); no offer
that would overfill the summoning circle; offers wait for an answer and lapse next turn.

## 12. Also
Surplus growth carries over; saves are snapshots; the help says what the game does.

## 13. Casting in battle
Life Drain gives mana (not casting skill); every item spell is castable and keeps charges; unit casters need
only the spell's mana; Earth to Mud costs 6 moves and turns open ground; Cracks Call hits one square and spares
Merging units; heroes on the fortress add casting skill only to spells cast over turns.

## 14. Advisors and Settings page
The Surveyor's numbers come from the content; lair guards show only in sight; the Surveyor is a map mode; the
Astrologer is a History subscreen showing what the AI weighs (army, economy, turns to Mastery); the
Chancellor's scroll lists less than the original's; preferences are a text file; art may be 1x, 2x or 4x.

## 15. Ice Storm and Fire Storm
No original code: strength 6 cold and 8 fire magic attacks on every unit on the square, friend and foe.

## 16. Wind Mastery
x1.5 movement for the holder's ships and fliers, x0.5 for everyone else's while anyone holds it; no stacking.

## 17. World-scale spells
- **Great Wasting:** strikes anywhere; corrupted squares add unrest; the keeper's own give power and no
  battle range penalty; corruption heals 2 percent a turn.
- **Armageddon:** volcanoes anywhere, the sea included (ships sink); one on a city square may destroy
  buildings, units, citizens; +2 unrest in other cities; each volcano powers only its owner.
- Volcanoes may bring a mineral and can cool.
- Meteor Storm hits every unit outside cities; Call the Void kills no citizens; Nature's Wrath strikes the
  caster of death or chaos.

## 18. Stasis and Time Stop
A unit in stasis does nothing in battle; magic immunity prevents it. Time Stop follows the wiki (no town
yields; only the caster moves).

## 19. Magic Vortex
As the original (at most ten, three random moves, one steered); the learned AI does not cast it.

## 20. Spell of Mastery and the AI
A text notice; the AI also weighs the caster's remaining mana.

## 21. Lo Pan
Four sorcery and five chaos books (eleven picks).

## 22. Shortages
The human chooses what to let go (default: highest upkeep, then cheapest, then newest); the AI uses the same
commands. Food is settled before gold. Heroes can be released (items return to the armory); a released ship
with passengers sails to shore first.

## 23. Fame
Founding gives none; losing a major battle costs fame as the help says.

## 24. Food, production and invisibility
Terrain yields as the original's code. Blur is -1 to hit. Invisible units show themselves after acting, and
the to-hit penalty grows with distance; visible ones are ghosts; area spells still reach them.

## 25. Banished wizards
Resign as the original (also the human); the Spell of Return always costs mana; a banished wizard cannot start
diplomacy; a defeat ends all its spells; its cities join their race's neutral player.

## 26. Melee against fliers
Setting `melee_vs_fliers`: `zero` (original, default), `half` or `full`.

## 27. Enchanted roads
A dispel on the square can turn one back into a plain road.

## 28. Road building
Rivers add two turns to the ground's time (the original: a flat 5).

## 29. Battle limit
100 turns, then the defender wins (original 50).

## 30. Spell Animations setting
Also covers the human's own battle casts.

## 31. Spells that are not cumulative
The three pairs (and Holy Weapon under Holy Arms) are refused in battle too; Resist Magic is refused on a
magic-immune unit; the stronger spell wins.

## 32. Raise Volcano
Allowed in the sea (makes an island).

## 33. Node terrains
Nodes have their own terrain with the original's yields (nature food 2.5); rivers are cleared; all three kinds
count as their ground type; a chaos node is not a volcano.

## 34. Movement costs
Hills, swamp, mountains and chaos node cost the original's 3, 3, 4, 4. Mountaineer never makes other ground
harder. A river does not slow walking.

## 35. Immunity fixes
Ships and catapults are stopped by weapon immunity; Wraith Form gives no shelter from Wrack or Call
Lightning; death immunity stops Terror.

## 36. Ships, lakes, raiders and other rules
- Sea battles field ships as decks (`combat.md`). A lost ship's passengers flee near land or drown. Lakes are
  not rewritten.
- Items can also be sold for half their value and are offered to other wizards.
- Four map sizes; our own neutral-city placement with the noise generator; no limit on the number of units.
- Raiders are new upkeep-free troops and the raiding city turns aggressive; monsters take over lairs and drive
  out the guards. Optional sea raids.

## 37. Event switches
All of the Settings screen's event switches work (the original ignores three).

## 38. Refusals
Added: wizard targets need contact; Spell Blast needs the mana; Disenchant Area needs a target; no terrain
change on nodes; no volcano on a river; no Lycanthropy on changed or constructed units; summons need room;
mass spells with no target are refused. Left out: the "continue casting?" prompts (we refuse instead).
Diplomacy: city spread counts against everyone, army size does not; both sides get peace time after a war.

## 39. Random events
Population Boom and Stream of Life add; Piracy takes 30 to 50 percent; lasting events end as the code does;
Depletion and New Minerals use our own rule; Plague adds no unrest.

## 40. Army strength in diplomacy
The whole army's measured ratings, not the units on one continent. No "superiority war" roll.

## Unit enchantments
- Normal-unit spells (Heroism, Holy Armor, Holy Weapon, Eldritch Weapon, Flame Blade) accept heroes, also
  Torin; constructs carry their own kind.
- Chaos Channels takes heroes; curses a unit is immune to are refused before paying; only casting is checked.

## Combat-only damage spells
Doom Bolt, Star Fires and Warp Lightning cannot be cast overland.

## 41. Hero abilities
Eight lines on a hero sheet's first page.

## 42. Flying and non-corporeal
Non-corporeal movement wins; a ship that ends non-corporeal or flying movement on land is destroyed and its
units stand there. Wraith Form is no shelter from area spells; mud does not slow non-corporeal units.

## 43. Wrack
Strikes at the start of each combat turn (the code, not the wiki).

## 44. Merging
A unit sinks and returns on any free square next turn (no repeat that turn); if the battle is lost it flees
safely; a side entirely underground loses. The item power is craftable (6 Nature books, 1500).

## 45. No hit points is death
A unit left at zero when a bonus ends dies, also after battle (except Lycanthropy).

- Battle casting pays exact half-point prices.

## 46. Roads and towns
A road finished beside a town makes a road under it.

## 47. Neutral races
Each race takes the free city square with most of its favoured terrain. Setting `mix_neutral_races`.

## 48. Damage types and immunities
Immunities follow the names: an attack has damage types, an immunity to any of them stops it entirely.
- Unit Fireball and Ice Bolt are fire and cold; Flame Blade and Flaming add fire dice.
- Delivery (melee, ranged) is a type; missile immunity stops all missiles; death bolt is death realm.
- Doom damage is a type; Black Sleep turns conventional damage into it.
- Friendly spells are never stopped by immunities.
- Gazes work at attack strength zero.
- Settings keep the original's exceptions for death and magic immunity and which Sorcery spells illusion
  immunity refuses (on in v1.31).

## Battle moves and confusion
The Wind Mastery factor applies last in battle too. A unit lent to the enemy by confusion acts on the enemy's
next turn.

## 49. Battlefield bonuses
Holy Bonus and leader bonuses go the moment their source goes, not at the next turn.

## 50. Cavalry and halberdiers
The table's gaps are kept; the mod `cavalry_halberdier_abilities` fills them.

## 51 and 52. AI diplomacy
One peace score for offering and accepting; opinions have no dice (the averages of the original's rolls).

## 53. Trespass and war
Every pact holder gets warnings and chooses at the last; allies are exempt unless `allied_trespass_penalty`; an
ally called to arms may name a price; pacts and peace may be haggled; AI and human are treated alike.

## 54. Expanded diplomacy
Setting `expanded_diplomacy`: map exchange, trade and research pacts.

## 55. Build queues
Every city has a queue; `keep_surplus_production` carries the surplus.

## 56. Change Terrain
Allowed on rivers (the river stays); movement cost follows the new terrain.

## 57. Miners' Guild
Needs hills, mountains or a chaos node (the wiki).

## 58. Caster of Magic
The mod differs from the original mod in: Aura of Majesty and Altar of Peace (no relation score in core),
Fairy Ring rolls, a shared hero pool, one Runemaster draw, Phantom Beast at sea.

## 59. Community patch difficulty levels
The mod's six levels carry the patch program's AI table and a `rank` for the original's formulas. Not copied:
the raiders' turn ramp, lair rewrite, extra land sizes and magic strengths.

## 60. Settlers of each race
- Both Casters of Magic and Warlord have one Settlers unit for every race, which frees unit numbers the original
  program is short of. The game has no such limit: every race keeps settlers of its own, with their own stats.

## Features the original does not have
Undo within a turn; a city auto-builder; replays; cheat commands (logged in the save); ship decks in battle;
rivers on the battlefield; saving during a battle; a list of legal battle commands; our noise map generator;
extra settings, all defaulting to the original's behaviour.
