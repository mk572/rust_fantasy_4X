# Wizards, mana, research and spells

How the magic layer works. Code: `crates/f4x-core/src/{wizard/magic,wizard/magic_world,spell/cast}.rs` (`wizard/magic.rs` is the wizard's own state and rules, `wizard/magic_world.rs` what needs the world: power, upkeep, commands, the turn; `archive/architecture-plan.md`); screen:
`crates/f4x-client/src/magic_screen.rs`. Formulas follow the original game's code (read from the
ReMoM source) unless noted. For where wizard state sits in the game, see
[`ecs-structure.md`](ecs-structure.md); for the turn order, [`game-flow.md`](game-flow.md) §4.

## 1. The wizard

The wizard is an entity of its own, linked to a **player** entity that holds what the wizard has
and does (gold, mana, tax rate, offers, defeat). Its components are `Books`, `Retorts`, `Skill`
(invested points and `skill_left`), `Research` (`researching`, `research_remaining`),
`KnownSpells`, `Candidates`, `PowerSplit` (`mana_pct`, `research_pct`, `skill_pct`), `Name`,
`Portrait`, `Banner`, `CapitalRace`, `Fame`, `Personality`, `Objective`, `Fortress`, `SummonAt`
and `Banishment`. The cast in progress (with the item or hero it carries) and the lasting spells are
spell instances ([`ecs-structure.md`](ecs-structure.md) sections 3.2 and 3.4). Independent cities have a player and
no wizard. The table below lists the wizard's data; the mana reserve is the player's `Treasury`.

| Field | Meaning |
|---|---|
| `books` | spell books per realm id (1 to 10) |
| `retorts` | special abilities, a registry (`crates/f4x-def/content/retorts.ron`, `RetortDef`: number, alias, cost, book needs): Alchemy, Warlord, the three masteries, Channeler, Archmage, Artificer, Conjurer, Sage Master, Myrran, Divine/Infernal Power, Famous, Runemaster, Charismatic, Mana Focusing, Node Mastery |
| `skill_points` | invested casting skill; the skill itself is derived (below) |
| `mana_pct`, `research_pct`, `skill_pct` | how power is split (sum 100; starts 33/34/33) |
| `known`, `researchable` | spell sets (disjoint) |
| `researching`, `research_remaining` | the chosen research and what is left to pay |
| `casting` | the overland spell being paid for, and the mana still owed |
| `global` | lasting spells on the wizard, with upkeep |
| `skill_left` | skill available this turn for instant casting |

Only some retorts have effects so far: Alchemy, Archmage, Artificer, Conjurer, Sage Master,
Runemaster, Mana Focusing and the three realm masteries (research and cost). The rest are stored
and saved but do nothing yet.

`World::init_wizard(player, books, retorts)` sets one up.

## 2. Casting skill

Skill is a triangular function of invested points: skill *k* needs more than *(k-1)·k* points
(2, 6, 12, 20, 30...), plus 10 for an Archmage. A new wizard starts with the points that give
twice the book total (plus 10 for Archmage). Skill is the most mana a wizard can put into a spell
per turn, and the amount available for instant casting.

## 3. Power and its split

- **Power base** = mana from all the wizard's cities (citizens of some races, religious
  buildings, mineral ores) plus the **fortress city's** bonus: one per book, five more on Myrror.
  Nodes the wizard owns add their power too.
- **Split:** mana share and skill share are `power × pct` rounded to nearest; research gets the
  rest, plus all research from city buildings. If research is set to 0%, its share goes to skill
  (or to mana when skill is also 0). Mana Focusing adds a quarter to mana.
- **Research bonus** (percent) for a spell: Sage Master 25; Conjurer 25 for summoning spells; a
  realm mastery 15; each book beyond seven in the spell's realm 10; Runemaster 25 for arcane.
- **Turn change:** mana is added to the reserve; research is subtracted from the spell being
  researched; skill points are added (an Archmage gets half as much again).

## 4. Spells and the library

`known` and `researchable` are sets of spell ids, components of the wizard (`KnownSpells`,
`Candidates`). A spell the wizard knows is not an entity; a spell that is cast or lasting is
(sections 14 and 15, `ecs-structure.md` section 3.4).

A new wizard gets, for each realm with *n* books:

| Rarity | Researchable spells (counting known ones) |
|---|---|
| Common | 3, 5, 6, 7, 8, 9, 10, 10, 10, 10 for 1..10 books |
| Uncommon | 1, 2, 3, 4, 5, 6, 8 for 1..7 books; all from 8 |
| Rare | 0, 1, 2, 3, 4, 5, 6, 7, 9 for 1..9 books; all at 10 |
| Very rare | 0, 0, 1, 2, 3, 4, 5, 6, 7 for 1..9 books; all at 10 |

and starts knowing *n − 1* random common spells of the realm. All arcane spells except Spell of
Mastery and Spell of Return are researchable. Choices are random and come from the game's seeded
generator, so a seed gives the same wizard.

## 5. Research

Eight spells are on offer at a time (`Wizard::candidates`, `RESEARCH_SLOTS`), the original's
`research_spells`: `refill_research` tops the offer up from `research_pool` (the original's
`Build_Research_List`: in each realm every researchable spell of its lowest rarity that is
still left, so commons come before uncommons; arcane spells in three steps, the first three, the
next five, the rest), picking at random and working the pool out afresh after each pick, then
sorts the offer by the time each would take. It runs when a wizard is made, every turn and when
a spell is learned. `SetResearch` takes one of the offered spells; the cost is its
`research_cost`, and the choice stands until the spell is learned (no switching). When the
remaining cost reaches 0 the spell becomes known (`SpellLearned`), leaves the offer, and the
player picks the next. The Spell of Mastery joins the offer last (`arcane_closed`).

Research against the wiki and ReMoM:
- **Arcane rarities** are the wiki's (`spells.ron`): Magic Spirit, Dispel Magic, Summoning Circle
  common; Disenchant Area, Recall Hero, Detect Magic, Enchant Item, Summon Hero uncommon; Awareness,
  Disjunction, Create Artifact, Summon Champion rare. The arcane realm now follows the ordinary
  lowest-rarity rule in `research_pool`, which is the original's three steps.
- **Spell of Mastery cost:** 60,000, less half the research cost of every spell gained since the start
  (the starting spells, `KnownSpells::starting`, do not count), less 3,000 for 11 books of one realm
  (the wiki; the original's test needs all five realms, so it never applies there).
  A spell gained while the Spell of Mastery is being researched takes the same share off the research left on it
  (`discount_mastery_research`; the original lowers only the stored cost of a later start; task 1111).
- **Books found in treasure** (`award_special`): refused only above 12 books, so a wizard can reach 13
  (the +10% bonuses go on). Each book opens the realm's spells by the same `spell_library.researchable`
  table (`open_book_spells`), the patch 1.50 behaviour without the original's table bugs.
- **Which spells a wizard may hold** (`Wizard::books_allow`): a spell of a realm needs a book in it; one
  book allows up to uncommon, two up to rare; arcane needs none. Conquest and the exchange between
  wizards give only such spells (`Get_Differential_Spell_List`, `Calc_Spell_Value`).
- **Patch 1.40 cap** (`spell_library.arcane_candidate_cap`, 0 = off, the patch uses 4): while another
  realm has something to research, at most that many arcane spells are on offer at once. It is at
  most one less than the research slots (`config.wizard.research_slots`, 8): a cap of every slot
  caps nothing. The settings screen stops there, and the content, a new game and a loaded save are
  checked against it (`settings::arcane_cap_most`).
- Starting spells are saved with the wizard (`starting_spells`, defaults to none, so old saves still
  load and count all their spells for the cost of the Spell of Mastery).

## 6. Casting overland

The spell being paid for (`casting`, and the item being crafted and the hero being raised) is a
spell instance in a casting state, owned by the casting wizard.

- **Cost:** the spell's `cost`; a spell that can also be cast in battle costs **five times** as
  much overland. Reductions (percent): each book beyond seven 10, realm mastery 15, Artificer 50
  for crafting spells, Conjurer 25 for summoning, Runemaster 25 for arcane.
- `CastSpell`: if the cost is within `skill_left` and the mana reserve it is paid and takes effect
  **at once** (and needs its target now). Otherwise it is paid over turns: at each turn change
  the wizard puts `skill_left` (then the base skill) into it, limited by the mana reserve. The
  last payment may be taken from the next turn's skill, as in the original. When it is paid, a
  spell without a target takes effect; one with a target emits `SpellReady` and waits for
  `ResolveCast`.
- `CancelCast` throws the spell away; mana already paid is lost.
- **Targets** are checked against the spell's target kind (own unit, enemy city, tile...).
- **Spells that cannot be combined** (`spell/stacking.rs`, data in `spells.ron`): a lasting spell
  is refused on a unit or city that has it already (`AlreadyEnchanted`); `not_with` names the
  spells it is not cumulative with, which refuse it on a unit that has one, and while the unit has
  one the weaker spell adds nothing (Stone Skin under Iron Skin; Resist Elements under Elemental
  Armor; Resist Magic under Magic Immunity; Holy Weapon is refused while its wizard keeps Holy Arms)
  (`NotCumulative`); `already_able` names the abilities a unit has by nature that make the spell
  pointless (Wraith Form on a non-corporeal unit: Immolation, Cloak of Fear, True Sight, Magic
  Immunity, Planar Travel, Invisibility, Wraith Form, Wind Walking, Regeneration)
  (`AlreadyAble`). One rule, `stacking_refusal`, serves the map and the battle (`SpellError`); it
  also refuses a spell whose `unit_effect`s the unit has all of already (Confusion on a unit under
  Black Sleep, a Stasis unit asleep in a battle). The no-target prompt and the AI read the same
  check, so a unit that cannot take the spell is not a target.
  **Pointless casts can be confirmed.** `AlreadyEnchanted` and `AlreadyAble` mean the spell would
  do nothing (`is_pointless`); the client asks "cast it anyway?" and sends the same command wrapped
  in `Command::Anyway`, which lifts only those two refusals for that one command. `NotCumulative`
  is never lifted. The AI never sends `Anyway`, so it never casts a pointless spell.

## 7. What a spell does

`resolve_cast` runs the spell's `OnCast` effects through the effect executor against a real
effect host over the ECS (`WorldHost` in `spell/cast.rs`): damage and healing of units, summoning,
terrain and feature changes, resources, dispelling. A spell that lasts (the original has no timed spells) is
a spell instance (`spell/instance.rs`) on its target: a city, a unit or the world; its passive effects then apply as stat modifiers. A spell whose effects are
only the `unimplemented` hook is cast, costs mana and reports `SpellHasNoEffectYet` (none ships
like that now). Battle spells are cast in battles (`combat.md` section 8).

**Runemaster and dispels.** A Runemaster's dispels count as twice the mana (`Stat::DispelPower`, 2 for
the retort, 1 otherwise): Dispel Magic, Disenchant Area and Disjunction and their True versions, overland and in a battle.
The True versions keep their own factor of three, so the Runemaster's work as six times the mana
(multiplicative, as in the original and patch 1.50; the 1.40 patch made it additive in combat and
1.50 took that back). Spell Binding, Suppress Magic and Counter Magic get nothing. It is one rule
for the human and the AI: the original's Disjunction doubled the mana for a computer wizard and not
for a human one (the wiki's known bug), and here both get it. The task of the original's other
quirks (plain Dispel Magic getting nothing in combat, the bonus without the retort) is no setting:
the wiki's rule is the only one.

## 8. Upkeep

The lasting spells a wizard pays for are the spell instances whose caster it is: the upkeep is one
query over them, and so is giving them up.

Each turn the wizard pays mana for lasting spells they cast (global, city, unit) and for units
with mana upkeep. If the reserve cannot cover it, things are given up until it can: the highest mana upkeep first
(summoned units and lasting spells ranked together), then the cheapest to replace (a unit's
production cost, a spell's casting mana), then the newest (`EnchantmentLapsed`,
`UnitsDisbanded`). This is the deterministic default (`magic::upkeep_release_order`); the AI
applies the same rule itself (`f4x-ai/src/shortfall.rs`). The upkeep is paid at the turn end,
after the mana income and before casting.

**The human's choice.** Before the turn ends, the client asks `World::upkeep_shortfall(player)`:
the reserve plus this turn's mana income against the upkeep (`player/upkeep.rs`). If it is short, a prompt
lists every item that costs mana with its price, pre-marks what the default would give up, and lets
the player mark others (space or click; Enter confirms, Esc goes back). The marked items are
released with `Command::ReleaseUpkeep`, and the turn change then drops only what is still missing.
The original does not ask: its `WIZ_MatchManaUpkeep` takes a random kind of asset and only the
summons part is written (`NEXTTURN.c`), so this prompt is our own rule. The prompt also lists the troops that cost gold or food (`divergences.md` section 22), and the AI answers the same questions through the same commands (`f4x-ai/src/shortfall.rs`).

## 9. Turn order

Within the turn change, after the treasury: magic power applied → research checked → upkeep paid
→ casting progress → completed spells resolve.

## 10. Client

The screens follow the original's (`magic_screen.rs`, `spellbook.rs`, `bigbook.rs`):
- **M, the Magic button:** the three staves (drag one; the lock above holds its share, and the
  others give and take as `staff_adjust` says), the income under each, the casting skill,
  magic reserve and power base, what is being cast and researched, the summoning circle's city,
  the gems of the other wizards (grey until diplomacy), the overland enchantments
  of every wizard (click your own to turn it off: `Command::TurnOffSpell`), and the Alchemy
  window (the slider and the arrow that turns the exchange round).
- **V, the Spells button:** the small spell book, spells by realm six to a page with the cost and
  a symbol for each turn it takes; click to cast (a spell with a target is aimed on the map; Esc
  cancels); casting another spell asks before giving up the one under way.
- **F3:** the Apprentice's big book, every spell the books allow (greyed when not known yet), then
  the two pages of spells on offer for research, with what each does (the help text, local only).
- **At the start of a turn with nothing being researched** (from the second turn, as in the
  original) the big book opens on the research pages and asks which to take; a spell just
  learned is announced first.

## 11. Differences from the original

- The fortress is a location on the wizard, not a building; the original also has the fortress
  city act as a building in the city screen.
- Heroes add to the casting skill that pays over turns, and sage heroes to research. Evil
  Omens (section 14) is a global modifier on spell cost. Casting in battle is in `combat.md` section 8.
- The importer keeps the original's eligibility (`spell_contexts` in `import_mom.py`): 0, 2 and
  3 are castable in a battle and on the map, and `SpellDef::overland_x5` makes the map cost five
  times as much (Flight, Bless, Resist Elements, Wall of Fire and the like, as well as the
  spells of eligibility 0). Eligibility 4 (Word of Recall, Disenchant True and Area) is in the
  original's battle list too, but stays overland-only here until their battle effects exist.
- Starting known spells follow the original's rules (section 13): the tables are in
  `crates/f4x-def/content/rules_settings.ron`, `spell_library`.

## 12. Fortress, summoning circle, banishment

The fortress, the summoning circle and the banishment are components of the wizard (`Fortress`,
`SummonAt`, `Banishment {by}`); `defeated` is the player's `Defeat`. The fortress city stays a city
entity; the wizard names it. Defeating a wizard despawns all the spell instances it cast
(`aftermath`, `despawn_spells_of`); player and wizard entities stay.

Code: `crates/f4x-core/src/wizard/fortress.rs`. A wizard has `Fortress` and `SummonAt` (positions of
cities) and, while banished, `Banishment`; a defeated one has no fortress and the player has `Defeat`.

- **Placing:** `Command::PlaceFortress` founds the wizard's first city and puts both the fortress
  and the summoning circle in it; the city's race becomes the capital race. Only once per wizard.
- **Power:** the fortress city adds one mana per book to the power base (five more on Myrror).
- **Summoning:** summoned creatures appear at the circle, and a summoning spell then needs no
  target. Without a circle (tests, odd setups) they appear where aimed.
- **Move Fortress** moves the fortress to another own city, whose race becomes the capital race
  (and so decides the racial unrest everywhere); the circle goes with it only when it stood in the
  old fortress city. **Summoning Circle** moves only the circle. Both are instant city-targeted spells that run engine hooks
  (`move_fortress`, `move_summoning_circle`); the importer maps the original spells to them.
- **Capture:** `World::capture_city(city, winner)` (for the combat layer to call) changes the
  owner. Taking the fortress city **banishes** the wizard: fortress and circle are gone, the
  winner gets 5 fame and half the loser's mana, and the loser starts casting the **Spell of
  Return** (cost from the spell data). While casting it the wizard gets no power, mana, research
  or skill, and cannot cancel. Taking the last city **defeats** the wizard; the winner gets the
  same 5 fame and half the mana then too, even when the last city was not the fortress.
- **Cannot pay for the Return** (`Banish_Wizard`): a wizard whose casting skill with heroes is under
  40, or whose mana is gone, is defeated on the spot instead of banished, the human included.
- **Conquest spells** (`Conquest_Spells`): when a wizard is defeated, and when a computer wizard is
  banished (not a human: the original gives the spells only then), the winner takes up to two spells
  chosen at random from those the loser knows and it does not. `Event::ConquestSpells` reports them
  (an empty list when there are none); the client shows the green box "You found a X spell, a Y spell
  in the ruins." or "You find no new spells in the ruins." to a human winner.
- **While banished** a wizard throws no spells (`MagicError::Banished`; the client says so with the
  turns left) and starts no talk with the others (`DiplomacyError::Banished`; it may still answer an
  offer). Word of Recall and Recall Hero are among the spells refused.
- **Ownership:** whenever a city changes hands (`capture_city`), the enchantments its old owner cast
  on it end.
- **Return:** when the spell is paid it asks for one of the wizard's cities; that city becomes the
  fortress and circle and its race the capital race (`return_to_fortress`). It cannot be cast any
  other way.
- **Destroying:** `World::destroy_city` refuses a fortress city and leaves it with at least one
  citizen, as in the original, and a city with no owner or no square. A city that must go anyway
  (a lost outpost, a taken city with no citizens, a city a horde razes) goes through
  `World::remove_city`, which keeps the fortress and removes the others, so none stays as a ghost.
- Spell targets are checked before mana is paid.

Defeat is done in `world/endgame.rs` (`aftermath`) as in the original's `Resolve_Wizard_Conquest`:
the loser's remaining units and heroes go, their enchantments come off every city and unit, their
global spells and cast stop, their nodes are freed, the winner takes half their gold, and their
cities turn neutral. A wizard banished with casting skill under 40 or no mana is defeated at once, the human included
(see above).

## 13. Creating a wizard

Creating a wizard spawns a player entity and a wizard entity together and links them. The pick
rules stay in `wizard/mod.rs`; `WizardBuild` fills the wizard's components. The computer wizards are
built the same way (`f4x-newgame/src/computer_wizard.rs`).

`wizard/mod.rs` holds the pick rules and `World::create_wizard`; `crates/f4x-def/content/wizards.ron` lists the
ready-made wizards' books and retorts (game rules, committed); their names are in `crates/f4x-lang/content/text/en/name/wizard.ron` and their help text is the topic named by `help` in
`crates/f4x-lang/content/text/en/help/help.ron` (ours). Eleven picks buy books (one each) and
retorts (one; two for Warlord, Channeler, Divine Power, Famous, Infernal Power; three for
Myrran), at most six retorts, with the prerequisites in `retorts.ron` (`retort_available`). A realm with `n`
books lets the wizard choose `n - 1` common spells at the start (more are filled from
`RealmDef::default_spells`); with eleven books in one realm the wizard knows all ten commons and
chooses two uncommon and one rare (`WizardBuild::spell_choices_of`).

The original's rule (`Init_Computer_Players_Spell_Library`, `Newgame_Screen_5`, `Init_Magic_Personalities_Objectives`
in ReMoM), which the game follows, with every number in `crates/f4x-def/content/rules_settings.ron` under `spell_library`
(three tables by the number of books in a realm, 0 to 11, so a mod can change them):
- **Known** (`known`): 0 and 1 books nothing; 2 to 10 books the first `books - 1` commons (the human chooses
  them on the custom screen, `chosen`; presets, the computer wizards and anyone who does not choose get the
  first ones of the realm's default list, `realms.ron`, in order); 11 books all ten commons, two uncommons
  (default list slots 11 and 12) and one rare (slot 13).
- **Researchable** (`researchable`, the known ones counted, drawn at random): 1 book 3 commons and 1
  uncommon; then 5, 6, 7, 8, 9, 10 commons for 2 to 7 books, 2 to 6 and 8 uncommons for 2 to 7 books, 1 to 6
  rares for 2 to 8 books (9 at 9), 1 to 7 very rares for 3 to 9 books; more than 7 books every uncommon,
  more than 9 every rare and very rare spell; 11 books everything.
- **Every wizard** knows Magic Spirit and the Spell of Return (`always_known`); an Artificer also Enchant
  Item and Create Artifact (`retort_known`). The rest of the arcane realm is researchable except the
  Spell of Mastery (`arcane_closed`), which is offered last.
- **Computer wizards** know a common summoning spell of their main realm (the realm with most books; on a
  tie the first of nature, sorcery, chaos, life, death): Sprites, Nagas, Hell Hounds, Guardian Spirit or
  Ghouls (`ai_main_realm_known`). It is not a fallback: the original gives it to every computer wizard,
  but it matters most when erased books left the realm with one (then it knows no other spell). The level
  setting `ai.wizards.guaranteed_summoning_spell` switches it off. From Hard (`ai_main_realm_researchable_from`)
  they may also research an uncommon summoning spell of that realm: Basilisk, Phantom Beast, Chimeras,
  Unicorns or Shadow Demons (`ai_main_realm_researchable`). The original's code names other spells
  in both places and adds the second one only after testing the wrong spell (`OGBUG`); we follow what it
  really gives and what the community wiki lists.
- When no starting spells are given at all (a test), the known ones are drawn at random.

Ready-made wizards skip the budget check (the original's Lo Pan
spent twelve; ours has four sorcery books and spends eleven, as the others). The client's creation screen is `create_screen.rs`.

## 14. Global enchantments

A global spell is a spell instance with the target `Global` and costs upkeep like any lasting spell. Its effect is
read where it matters (`spell/global_enchantment.rs`), by spell id for engine rules, and through the spell's own
passive rules for unit stats (a rule may carry a condition such as `KindIs(Normal)` or
`RealmIs("chaos")`, checked against each of the owner's units). Spells with an engine rule carry
the `global_effect` hook so that casting them does not report "no effect yet". Implemented:
Evil Omens, Herb Mastery, Planar Seal, Awareness, Nature Awareness, Detect Magic, Holy Arms,
Chaos Surge, Charm of Life. Holy Arms gives the owner's normal units magical weapons and +1 to hit (not +1 attack); Just Cause adds 10 fame and pacifies one rebel in each of the owner's cities.

## 15. City enchantments with engine effects

A city enchantment is a spell instance with target `City(entity)` and the casting wizard as
`Caster`; Spell Ward's realms are data on the instance. It is despawned with the city, costs its
upkeep, and is dispelled like any other. The engine reads them by effect, not by spell number: a spell lists the effects it gives in the hook
`city_effect` (`Custom(name: "city_effect", args: ["gaias_blessing"])`; casting only enchants the city), the
list is `CityEffect` in `spell/city.rs`, and the code asks `city_has_effect(city, CityEffect::...)`. The
stat-only ones (Heavenly Light, Consecration, famine, pestilence...) have their modifiers as plain rules and the
same hook beside them; the walls use the `wall` hook (`city_has_wall`):

| Spell | Effect |
|---|---|
| Gaia's Blessing | 50% more terrain food, the land greens and cleans each turn (`map/corruption.rs`), faster outpost growth, two rebels pacified (the help omits that, B8) |
| Stream of Life | doubled growth (stat), no rebels in the city and the units there heal completely each turn (not creatures of Death or the undead; Caster of Magic: Death creatures too, `stream_heals_death`) |
| Evil Presence | an enemy city: the mana of its shrines, temples, parthenons and cathedrals is destroyed, unless the owner has death books; casting it on such a city is refused; an outpost shrinks faster (B22: the help, not the original's code, which stops them pacifying) |
| Chaos Rift | an enemy city: each turn every unit inside takes five strength 8 lightning bolts (armour piercing, stopped by magic immunity) and a building that nothing needs falls with 5 percent chance (`Event::ChaosRiftStrikes`; help only, B26) |
| Consecration | not a spell ward, but it shields the city and its units from death and chaos spells the same way (`city_shielded_realms`: overland spells fizzle, an attacker cannot cast them in a battle there), and cleans every corrupted square of the city's area each turn (`process_gaias_blessing`); unrest -2 as a stat |
| Pestilence | +2 unrest (stat); each turn every citizen but the last has a 10% chance to die (`turn.rs`; the original kills one when the city has more people than a roll of 1 to 10) |
| Wall of Stone | not an enchantment: builds City Walls in a friendly city that has none (the original's `Cast_Wall_Of_Stone`) |
| Wall of Fire, Wall of Darkness, Flying Fortress, Cloud of Shadow | read when a battle starts at the city: `combat.md` section 7 |
| Spell Ward | cast with a realm (`Target::CityRealm`: the console's `ward:<city>:<realm>`, the client asks); the realms are kept in `SpellWards`, one ward costs the upkeep each; it turns away overland spells of that realm aimed at the city or at enemy units in it (`SpellFizzled`), bars fantastic creatures of the realm from entering the city, and stops the attackers casting spells of it in a battle there (B24) |
