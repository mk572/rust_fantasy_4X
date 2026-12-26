# Wizards, spells, heroes and items

Code: `f4x-core` (`wizard/magic*.rs`, `spell/`, `item/`, `hero/`, `player/offer.rs`). Numbers are content.
Formulas follow the original's code (ReMoM) unless noted; departures are in `divergences.md`. State layout:
`ecs-structure.md`. Battle casting: `combat.md` section 8.

## 1. The wizard

A wizard entity linked to a player entity (gold, mana, tax, offers, defeat). Components: books per realm,
retorts (`retorts.ron`: number, cost, book needs), invested skill points and skill left, research, known and
candidate spells, power split, name, portrait, banner, capital race, fame, personality, objective, fortress,
summoning circle, banishment. The cast in progress and lasting spells are spell instances. Neutral players
have no wizard.

## 2. Casting skill

Skill *k* needs more than (k-1)·k invested points (plus 10 for Archmage). A new wizard starts with points for
twice the book total (+10 Archmage). Skill is the mana a wizard can put into spells per turn.

## 3. Power and split

- **Power base** = mana of all cities (some citizens, religious buildings, ore) + the fortress city's bonus
  (1 per book, +5 on Myrror) + own nodes.
- **Split** (mana, research, skill; starts 33/34/33): mana and skill rounded to nearest, research the rest plus
  building research. At 0% research its share goes to skill (to mana if skill is 0). Mana Focusing +25% mana.
- **Research bonus:** Sage Master 25; Conjurer 25 (summons); realm mastery 15; each book beyond 7 in the realm
  10; Runemaster 25 (arcane).
- Each turn mana joins the reserve, research pays the current spell, skill points accrue (Archmage +50%).

## 4. The library

A new wizard gets per realm with *n* books a number of researchable spells by rarity and knows *n - 1* common
ones. The tables are `spell_library` in `rules_settings.ron` (section 13). All arcane spells except Spell of
Mastery and Return are researchable. Draws use the game's seeded generator.

## 5. Research

Eight spells are offered (`RESEARCH_SLOTS`), refilled from `research_pool`: in each realm the lowest rarity
left (arcane in the same way), sorted by time to learn. `SetResearch` picks one; no switching. The Spell of
Mastery comes last.

- **Spell of Mastery cost:** 60,000, less half the research cost of each spell gained since the start, less
  3,000 with 11 books of one realm. Gaining a spell while researching it discounts what is left.
- **Books** found in treasure are refused above 12 (a wizard can reach 13) and open the realm's spells.
- A spell of a realm needs a book in it: one book allows up to uncommon, two up to rare.
- `arcane_candidate_cap` (0 = off) limits arcane spells on offer while other realms have something.

## 6. Casting overland

- **Cost:** a spell also castable in battle costs five times as much overland (`overland_x5`). Reductions: books
  beyond 7 (10% each), realm mastery 15, Artificer 50 (crafting), Conjurer 25 (summons), Runemaster 25 (arcane).
- `CastSpell`: within skill left and reserve it takes effect at once; else it is paid over turns from skill,
  limited by mana. A paid spell without a target takes effect; with a target it emits `SpellReady` and waits
  for `ResolveCast`. `CancelCast` loses the mana paid. Targets are checked before mana is paid.
- **Stacking** (`spell/stacking.rs`, data in `spells.ron`): a lasting spell is refused where already present;
  `not_with` pairs (Stone/Iron Skin, ...) do not add; `already_able` refuses pointless casts. The human may
  confirm a pointless cast (`Command::Anyway`); the AI never does.

## 7. Effects

`resolve_cast` runs a spell's `OnCast` effects (damage, healing, summoning, terrain, features, resources,
dispelling) over an effect host. Lasting spells are spell instances on a city, unit or the world, their passive
effects stat modifiers. There are no timed spells. **Runemaster** dispels count double (times 3 for the True
versions), for human and AI alike.

## 8. Upkeep

A wizard pays mana each turn end for their lasting spells and units with mana upkeep. Short of it, things are
given up: highest upkeep first, then cheapest to replace, then newest (`magic::upkeep_release_order`, also the
AI's). Before the turn ends the human is shown the shortfall and may choose (`upkeep_shortfall`,
`Command::ReleaseUpkeep`).

## 9. Turn order

After the treasury: power applied, research checked, upkeep paid, casting progress, finished spells resolve.

## 10. Screens

Magic (M: staves, income, skill, casting and research, circle, other wizards, global spells, Alchemy), small
spell book (V), big book (F3, research offers). At a turn start with nothing researched the big book asks.

## 11. Differences

Listed in `divergences.md`. The fortress is a location, not a building. Word of Recall and Disenchant are
overland only until their battle effects exist.

## 12. Fortress, summoning circle, banishment

- `PlaceFortress` founds the first city with fortress and circle; its race is the capital race.
- Summons appear at the circle. **Move Fortress** moves both if the circle was there (new capital race);
  **Summoning Circle** moves only the circle.
- **Capture** of the fortress city banishes: the winner gets 5 fame and half the loser's mana, and the loser
  casts the **Spell of Return** (no power, mana, research, skill, spells or diplomacy meanwhile). Losing the
  last city, or banishment with casting skill under 40 or no mana, defeats the wizard.
- **Conquest spells:** the winner takes up to two random spells of a defeated wizard (or a banished computer
  wizard) it does not know.
- **Defeat** (`world/endgame.rs`): units and heroes go, spells end, nodes are freed, the winner takes half the
  gold, cities turn neutral.
- Return places fortress and circle in a chosen own city. `destroy_city` refuses a fortress city.

## 13. Creating a wizard

`World::create_wizard`; presets in `wizards.ron`; computer wizards in `f4x-newgame`. Eleven picks buy books and
retorts (cost 1; 2 for Warlord, Channeler, Divine and Infernal Power, Famous; 3 for Myrran), at most six
retorts with their prerequisites (`retorts.ron`). With 11 books in a realm the wizard knows all commons and
chooses two uncommon and one rare.

Starting and researchable counts per number of books (`spell_library` in `rules_settings.ron`): known 0 for
under 2 books, then *books - 1* commons (chosen on the custom screen, else the realm's default list); 11 books
all commons, 2 uncommon, 1 rare. Everyone knows Magic Spirit and Spell of Return; an Artificer also Enchant
Item and Create Artifact. Computer wizards also know a summoning spell of their main realm (setting
`ai.wizards.guaranteed_summoning_spell`), and from Hard may research an uncommon one.

## 14. Global enchantments

Spell instances targeting `Global` with upkeep, read where they matter (`spell/global_enchantment.rs`) or
through passive modifiers with conditions.

## 15. City enchantments

Spell instances on a city, read by effect (`CityEffect`, hook `city_effect`), ending with the city or when it
changes hands.

| Spell | Effect |
|---|---|
| Gaia's Blessing | +50% terrain food, land cleanses, faster outposts, 2 rebels calmed |
| Stream of Life | doubled growth, no rebels, units heal fully (not Death or undead) |
| Evil Presence | enemy city loses temple mana unless the owner has Death books; outpost shrinks |
| Chaos Rift | each turn 5 bolts on units inside, 5% a needless building falls |
| Consecration | city and units shielded from death and chaos, corruption cleared, unrest -2 |
| Pestilence | +2 unrest, each citizen but one 10% to die per turn |
| Wall of Stone | builds City Walls |
| Wall of Fire/Darkness, Flying Fortress, Cloud of Shadow | read by city battles |
| Spell Ward | a realm: its overland spells and fantastic creatures kept out, no attacker spells of it |

## 16. Items

### 16.1 The item

An item is an entity: name, kind, icon, cost, bonus (attack, to hit, defence, moves, resistance, spell skill,
spell save), special powers, charges. Kinds: sword, mace, axe, bow, staff, wand, misc, shield, chain, plate.
Six slot types; hero types have three slots (warrior: sword, armour, misc; bow: bow, armour, misc; sword or
staff: that, armour, misc; mage: staff, misc, misc); slot "sword or staff" also takes swords, the mage's staff
slot staffs and wands. Attack and to hit go to melee or ranged by kind; a shield gives large shield; powers
are unit spells or attack traits (`item_powers.ron`: name, group, cost, kinds, realm, books needed).

### 16.2 Making items

Enchant Item (powers costing up to 200) and Create Artifact (all). Cost = base by kind (50 misc, 100 weapon
or light armour, 200 wand, 300 staff and plate) + powers (a plain power on misc costs double) + charges x
spell cost x 20. At most four powers, one per group. The crafting wizard needs the books; Artificer halves the
cost. Random and prefab items (250 prefabs, each once a game) ignore books.

### 16.3 Where items are

On a hero, in the vault (no limit), being crafted or offered. The item screen moves them (20 mana to a far
hero; a hero may not be left to drown); the anvil gives half the cost in mana, selling gives gold. A dead
hero's items go to the winner; Disintegrate, Banish and the like destroy them. Charges stay with the item
after battle; every slot's spell is usable.

## 17. Heroes

### 17.1 The heroes

35 types (`heroes.ron`: heroes, champions, and the unique Torin summoned by Incarnation), one hero entity of
each for the whole game, rolled when the game is made (`hero/kind.rs`): fixed abilities, casting skill, four
spells and random picks (`hero_picks` in `rules.ron`, gated by the hero's paths). A hero is `Free`,
`Serving` (it has unit components), `Dead` (Resurrection) or `Gone`. Any wizard may hire a free one; there is
no limit on a wizard's heroes. Names are five per type in `name/hero.ron`; the player may name the hero.

Hire price is `cost + level x cost / 4` (half with Charismatic); a hero is offered when `(cost - 100) / 10 <
fame`, some only with a life or death book (`books`). Noble heroes cost no upkeep and bring 10 gold. Summon
Hero / Champion, Incarnation and Resurrection give an offer the wizard may refuse; Recall Hero moves a hero to
the fortress (in battle too).

### 17.2 Abilities

With `x` = level + 1; factors are content (`per_level` in `abilities.ron`). Normal / super:

| Ability | Effect |
|---|---|
| Leadership | friendly normal units melee `x/3` / `x/2` (ranged half); best hero only |
| Legendary | fame `3x` / `4.5x` |
| Blademaster | to hit `x/2` / `3x/4` pluses; in the Windows games 3.33% / 5% for each `x` |
| Armsmaster | xp to other non-hero units on the square `2x` / `3x` a turn |
| Constitution / Might / Agility | hit points / melee / defence `x` / `3x/2` |
| Arcane Power | magic ranged attack `x` / `3x/2` |
| Prayermaster | resistance for friendly units `x` / `3x/2`, not added to Resistance to All |
| Sage | research `3x` / `9x/2` |
| Lucky | +10% to hit and block, +1 resistance, attackers -10% to hit |
| Charmed | never fails a resistance roll |
| Noble | no upkeep, +10 gold |
| Casting skill | mana `(skill + 1) x 5 / 2` plus items; half of it at the fortress adds to the wizard's skill |

Level bonuses follow the original's hero table (+1 hit points each level, attack, defence, resistance and to
hit on set levels). Heroes are not trained by Armsmaster. In battle a hero casts its spells with its own mana
(3 per shot) and item charges; an item's spell save hardens the hero's spells.

## 18. Offers

Each turn (`determine_offers`, the same for human and AI): hero, mercenaries and merchant item offers, chances
rising with fame, doubled by Famous (then capped at 10%). Offers wait in the player until `AcceptOffer` or
`RejectOffer` and lapse at the next turn. Mercenaries are units in groups of 1 to 3 with a level by fame; the
item price is three times its cost (half for Charismatic, tested after halving). Fame reduces army gold upkeep
(1 gold per point).
