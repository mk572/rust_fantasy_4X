# Deliberate departures from the original

A register of places where the game does **not** do what the original does, and why. The
rule (`design.md` section 1, `rules-framework.md` decision 5) is that play, logic and balance
come before the help text, and the help text before the original's code. When we decide to
depart, or find that we must, it goes here with the reason, so later work does not "fix" it
back or wonder whether it was an oversight.

Not in this file: places where we simply have not got to the original's rule yet (those are
tasks in `TASKS.md`), conflicts between the original's help and its code (see
`archive/help-vs-implementation-conflicts.md`), and the original's own bugs (resolved by the rules in
`design.md` section 11).

**Entry format:** what the original does, what we do, why, when decided, where it lives.
Add new entries at the end of their section; keep them short.

## 1. The AI and neutral players

Decided October 2026, `design.md` section 8.

- **Difficulty bonuses for the computer wizards are in (changed 16 October 2026, task 247).**
  The original gives computer wizards difficulty-based extras (gold, production, growth, mana,
  research, food, outpost growth, cheaper maintenance and unit upkeep, extra picks, starting
  gold). They are now the levels' settings (`game-settings.md`), applied to computer wizards only
  and changeable on the advanced screen; the default game (`GameSettings::default()`) is the Average level.
  Still skipped: other code that treats the human and the AI differently, and the neutral cities'
  halved growth. Difficulty also scales lair guards, lair treasure, neutral city population and
  the final score, and sets how well the AI plays (task 148).
- **The AI razes by choice, not by chance** (26 November 2026, task 824). The original scores a
  captured city and razes it on a roll against the score (see ReMoM `Raze_Check`); our AI razes
  it when what speaks against keeping it outweighs the rest, with no roll (`f4x-ai` `raze.rs`,
  `ai-design.md`).
- **No hard-coded AI decisions in the core.** What an AI decides lives in `f4x-ai` and reaches
  the core only as ordinary commands.
  The core asks nothing of the AI. It once asked **which unit steps off a full square** (17 November
  2026, `unit/crowding.rs`, removed 22 November 2026): a unit that is put on a square (finished,
  summoned, hired, freed, raised, recalled) is now never refused for a full one. Neither is a unit
  the game forces off its square (27 November 2026): a defender that sat out a lost battle and flees,
  a unit that scrambles ashore when its ship is lost, and the passengers of a ship drifting ashore.
  They still need a neighbouring land square with nobody hostile and no lair that they can enter.
  The dead a winner raises as undead all rise too (the same day; until then only as many as the
  battle side had room for). Three limits meet
  on a square instead: the battle side (`max_battle_side`, met when a battle starts), the walking
  limit (`max_tile`, met when units walk in, twice as high on a tower: `Economy::tile_limit`) and
  the sanity limit (`TILE_SANITY_LIMIT`, 100: past it `World::enforce_tile_sanity` disbands the
  cheapest unit of the square after any command and tells the player, `LossCause::Crowded`). The
  original has no such rule: its AI keeps its cities below the limit.
- **The AI sees only what a human player would (task 181).** What the original does (as
  `design.md` section 8 has it): its computer wizards use knowledge a human does not have;
  the section lists "AI knowledge of hidden information" among what we skip.
  **Not checked:** we have not looked at what the original's AI can actually see, so this is
  design.md's claim, not a finding; check it in the original's AI code (ReMoM) before relying on
  it. What we do: the AI reads the game only through `PlayerView` (`player/view.rs`): its own units and
  cities, the cities of others on squares it has explored, the units on squares it sees now,
  and the terrain, rivers, nodes and lairs of explored squares. Why: the decision of October
  2026 that the AI has no advantage; our first AI broke it (it chose city sites on terrain it had
  never explored, counted every city for names and asked what stood on squares out of sight).
  Effect on play: settlers whose explored land has no site walk to unexplored land first
  (`nearest_unexplored`), so the AI expands more slowly at the start than the first version did;
  in a 3-seed, 200-turn soak the first wizard ends with 7, 2 and 5 cities and the second with
  5, 9 and 8 (the first version: 10, 2, 9 and 6, 6, 8). Two things still pass for what a player
  would know and are looser: a square the AI has explored shows its current city, not what it
  last saw, and the path search (`can_reach`, `reachable`) knows the real terrain, as the
  order to walk somewhere does. Built October 2026, task 181 in `TASKS-DONE.md`.
- **Neutral cities and units get no special rules either:** no half growth, no half production,
  no population cap, no free upkeep (next section).

## 2. Neutral cities (task 31)

*Wording (23 November 2026):* these are the **independent** cities. Their player takes part in diplomacy with the full rules and an attack on them is a declaration of war (`diplomacy.md`); only the monsters are neutral. Older text below says "neutral" for both.

Decided with task 31; code in `f4x-newgame/src/neutral.rs`, `city/neutral.rs`, `player/mod.rs`, `turn.rs`, `wizard/fortress.rs`.

- **They pay upkeep.** The original gives a neutral garrison free upkeep. Ours pay food and
  gold like anyone's, which is design.md section 8 applied.
- **Weaker starting garrisons because of that.** The garrison is cut at generation to what the
  city can feed and pay for once its farmers feed it (`World::found_city`, the founding every city
  goes through; the race's player sets the farmers and taxes on its own turn), so neutral cities
  hold somewhat fewer units than the original's. They keep them for at least 60 turns (tested on two seeds).
- **Every race has one neutral player** (task 522, changed 14 November 2026; it was one player for
  each city). Ids from 100 plus the race's number (`player/race_player.rs`), all the race's cities on
  both planes, one treasury that starts with a computer wizard's gold, made when a city of the race
  turns neutral and removed at the round end when it has no city and no unit. The original has one
  shared neutral owner and no treasury.
- **Played by the standard AI, not a caretaker.** The race player runs the same `Ai::play_kept` as a
  wizard, without the wizard's parts (no spells, research, crafting or spell swaps): it builds,
  trains, explores, attacks and holds diplomacy by the ordinary commands and rules. The whole power
  of its cities is mana, which it turns into gold by Alchemy each turn at the standard rate. Offers
  (heroes, mercenaries, merchants' items), the vault, heroes and the trades of gold, items, units
  and heroes follow the same rules as for a wizard; only magic (spells, mana, research) is left out.
- **They are in diplomacy**: they can talk, make treaties and declare war like a wizard, with no
  spell trades (`diplomacy.md`), though they trade everything else. They are not wizards (`is_wizard`, `living_wizards`): no fog of
  their own beyond exploring, no victory. The monsters are always at war with every neutral player.
- **Monsters and lair guards keep the shared owner `MONSTERS`** (255, `unit::NEUTRAL`): they have no
  treasury and no upkeep to pay and are in no list of players.
- **Not copied:** the neutral cities' extra rules in the original's growth and production code
  (design.md section 8).

## 3. Sieges (task 41)

Decided with task 41; code in `city/conquest.rs`, `battle/`.

- **The field is mirrored in the rules:** the original has the defenders and the city at low x;
  the core has them at high x (the city at x 12 to 15, `x = 20 - cgx`). Only the code differs: the
  client draws each square where the original draws the mirrored one (`battle_screen.rs`,
  `battle_ground.rs`), so the picture is the original's.
- **An independent city's loot is its own treasury,** in proportion to the city's share of the
  citizens (all of it, as each independent city has one), where the original rolls a ten-sided die for each
  citizen. Our neutral cities have treasuries (section 2), so the wizard's formula fits.
- **Buildings are destroyed with the chance the original's documentation gives** (the city
  damage plus 10 percent). The ReMoM port of `Apply_Damage_To_City` reads as if the roll had to
  beat the chance, which would destroy nine in ten; this is taken to be a port slip.
- **Raze is always the second step** (the original's R key on the results scroll): the city is
  taken, fame is gained, and razing then costs the further fame. The original also has an
  immediate path (the first prompt, and the AI's `Raze_Check`) that skips the conquest fame; ours
  has the one path. The AI uses it too (section 1 for how it decides).
- **Outposts are destroyed when taken,** as in the original (a city with no citizens).

## 4. The starting setup (task 32)

Decided with task 32; code in `f4x-newgame/src/setup.rs`, `city/economy.rs` (`site_max_size`).

- **Starting gold follows the level (task 247).** The human gets `(5 - difficulty) * 25` (125 on
  Intro down to 25 on Impossible) and every AI 150, as in the original; both are settings.
  The internal `flat` settings (tests, soak, learning AI) give 100 to everyone.
- **Fortress sites are the nearest fitting site to a spread-out anchor**, not the original's
  random picks, so a seed gives a predictable, evenly spread start. The checks themselves are
  the original's (land, fortress distance 16 relaxing to 10, node/tower/lair distance 3
  relaxing to 1, room for 8 citizens or 7 from the fourth wizard). Distances use the
  original's `Range` throughout; the original uses a wrapping delta for fortresses, nodes and
  lairs. See task 155.
- **No two wizards share a race** while a free one remains; the original may repeat a race.
- **AI races are not limited by difficulty yet.** The original draws from nine races up to
  normal difficulty and from five (Klackon, High Elf, Halfling, High Men, Nomad) above it; that
  is a settings switch still to do (task 155 item 2).
- **A race from the wrong plane is refused** when the player names one (a Myrran wizard needs a
  Myrror race, anyone else an Arcanus one). The original's new-game screen just never offers
  it.
- **Twelve units on a square in v1.31** (decided by the user, 10 November 2026). The original allows nine. The v1.31 level figures (`rules_settings.ron`, `rules.max_tile: 12`) keeps the usability gain of larger stacks (freed heroes and the like) without changing play much; a battle side stays at nine (the `max_battle_side` setting, 1 to 9). The `max_tile` setting runs from the battle side to 20; v1.6 takes 20.
- **Upkeep before growth is *not* a departure:** the turn pays upkeep before cities grow, as
  the original does (`game-flow.md` section 4).

## 5. Special spells (task 56)

Decided October 2026, `spell/special.rs`.

- **Word of Recall into a full circle.** The original sends the unit anyway and then evicts the
  weakest unit of the stack (`Evict_Weakest_Unit`, lowest upkeep plus level). We make the spell
  unavailable while the summoning circle holds a full stack, so nothing is lost without the
  player choosing it. The check is made when the spell is chosen and again when it resolves (the
  circle can fill in between); then the spell fails with `SpellFailed` (`NoCircle` or `CircleFull`)
  and the mana comes back, as for Plane Shift (task 548). Revisit when evicting units has an interface.
- **Plane Shift's water rules.** The original has its own check (`Cast_Plane_Shift_Check`) for a
  destination square that is water. We use the normal movement rule: the shift is refused if
  any unit of the stack could not stand on the destination square. Not yet compared case by case
  with the original's check.
- **Earth Lore's block.** The original explores the map window on screen (12 by 10 squares).
  We explore a block of that size centred on the tile the wizard picks.

## 5b. Starting spells (tasks 252 and 315)

- **The AI's main-realm spells follow the wiki, not the code.** `INITGAME.c`
  (`Init_Magic_Personalities_Objectives`) indexes the spell list one place off, so it gives Sprites,
  Nagas, Hell Hounds, Guardian Spirit and Ghouls where its comments name Water Walking, Counter Magic,
  Fire Bolt, True Light and Black Sleep, and on Hard it tests the wrong spell before making the
  uncommon one researchable. We give the first five and, from Hard, Basilisk, Phantom Beast, Chimeras,
  Unicorns and Shadow Demons, as the wiki lists them. All of it is in `rules_settings.ron`.

## 6. The Spell of Mastery's research cost (task 226)

Decided October 2026, `Magic::research_cost`.

- **Starting spells count.** The original lowers a wizard's Spell of Mastery research cost by
  half the research cost of each spell as the wizard gains it (`Player_Gets_Spell`; the starting
  spells are set directly and do not count) and by 3,000 more for a wizard with every realm at
  rank 11. We take the listed 60,000 less half the research cost of every spell the wizard
  knows, starting spells included, worked out when asked, so it needs no saved field. The
  rank-11 reduction is not modelled (no wizard can have it yet). The difference is a few hundred
  points of 60,000.

## 7. The wizard sheet (task 75)

Decided October 2026, `wizard_screen.rs`.

- **The spell books on the shelf cycle through their pictures.** `MAGIC.LBX` has three pictures
  for each realm's book. ReMoM's code for the Mirror screen (`WIZVIEW.c`, `Mirror_Screen_Load`)
  picks the next one with `var_2 = (var_2 + 1) / 3`, which never leaves the first, so a shelf of
  ten books of one realm shows ten identical books. We cycle first, second, third, first...
  (`n % 3`), so a shelf looks varied. **Not checked:** whether the real game's shelf is varied or
  identical; ReMoM is a reconstruction and the line may be its own error. Decided by the author.
- Heroes are listed by their class only; the original prints "Name The Class" (no personal hero
  names are kept yet, task 219).

## 8. Item names (task 218)

The original has two pairs of items that share a name. They are different items with different
costs and bonuses, so the game keeps both and tells them apart:

| Original name | Items in `crates/f4x-def/content/items.ron` | What differs |
|---|---|---|
| White Lightning | `white_lightning_i`, `white_lightning_ii` | I: a sword, 2200 gold, +3 to hit and +2 defence. II: a wand, 1450 gold, +1 attack, spell skill 5, spell save 2. |
| The Resistor | `the_resistor_i`, `the_resistor_ii` | I: an axe, 950 gold, +5 attack. II: a shield, 1900 gold, +3 defence, 4 moves and +6 resistance. |

The numbering follows the original's table order. The original shows the plain name in both
places, so a player cannot tell them apart there; in ours the names carry I and II.

Two other points about the item data that are not departures but are easy to mistake for bugs:
movement bonuses of items are whole moves (`Moves`, as the original's data file holds them; the moves of a unit, its moves left, the cost of a step, the battle map's costs and the pathfinder's are all `HalfInt` amounts: 1 is one move), and
to-hit bonuses are in pluses (1 to 3), the same as the units' to hit everywhere in the content.
The power table's "+6 Defense" row stores 5 in its bonus byte while its name says 6; we import 6.

## 9. The Elven Archer and the Knight (task 218)

The original's unit table (`UNITTYPE.c`) gives hero type 30 the name "Knight" and hero type 31 the
name "Elven Archer". Type 30 is the hero with the bow (melee 5, defence 6, ranged 8 with 8 arrows,
hero kind Bow), type 31 the melee hero (melee 8, hit points 9, no ranged attack). The hero names
in `NAMES.LBX` (Alorra, a female blademaster, at 30; Sir Harold, a noble leader, at 31) and ReMoM's
comments on the premade table (`NewGame.c`: "Alorra Elven Archer", "Sir Harold Knight") say the
opposite, as does common sense about the weapons. We follow the weapons: `elven_archer` is type 30
(the bow, Alorra) and `knight` is type 31 (Sir Harold); the stats, pictures and starting records stay
with their numbers, only the two names and ids differ from the original's table.

## 10. Items and crafting (tasks 49 and 50)

Where the item rules differ from the original's code or are read from ReMoM with a doubt:

- **Attack powers go to both attacks.** The original puts a power such as Vampiric, Lightning or
  Chaos on the melee or the ranged attack by the item's kind (`Item_Powers_To_Attack_Attributes`).
  Ours give the carrying hero the matching ability (`life_steal`, `armor_piercing`, `doom_damage`,
  ...), which holds for both attacks; a hero with a sword and a bow gets a shot with it too.
  The attack and to-hit bonuses are kept apart by kind as in the original (`MeleeToHit`,
  `RangedToHit`).
- **The made item is the designed one.** ReMoM's `Cast_Spell_Overland_Do` calls `Make_Item` after
  the item screen, which reads as if the made item came out of the random generator; the help
  (207, 211) says the wizard designs it, so the design is what is made. Unresolved in ReMoM.
- **Charges.** The spell of a staff or wand must be known and castable in battle (the original
  excludes eligibility 1 and 5; ours has no such number). One to four charges.
- **The item keeps its full value.** Artificer and the books lower the mana of the cast, as in the
  original, but the made item is worth (to the anvil, to merchants) the full cost.
- **Default names** are cut at 30 characters; the original blanks a long one.
- **Item movement** in `crates/f4x-def/content/items.ron` was whole moves under the name of half-moves until
  task 49 doubled it.

### Random and prefab items (tasks 244 and 262): original bugs fixed

- **Books play no part in making an item (task 244).** `Make_Item` leaves out a prefab item when
  any of the five bytes that end its `ITEMDATA.LBX` record is above the wizard's books in nature,
  sorcery, chaos, life, death order. The bytes are not a per-realm requirement: each holds the book
  need of one power of the item in a position that follows no realm (137 of the 159 items with
  bytes carry exactly the needs of their powers; a Death 3 power sits in slot 0 on the
  Deathbringer, 2 on the Undertaker and 3 on a staff). The original therefore gives wizards items
  by books that have nothing to do with the item, and the merchant is asked for with twelve books in
  every realm anyway. Books are meant to limit what a wizard may *craft* (Enchant Item and Create
  Artifact, `crafting::check`), not what they are offered, found or given. **Ours:** the bytes are
  not kept in `items.ron` and `make_item` takes no books: any wizard can be offered or given any
  item, from the merchant, a lair or an event.
- **The value test.** `Make_Item` rejects a prefab item when `cost > value || value / 2 > cost`
  but only `if value == 0`: so with no value (the merchant) every prefab is rejected and a random
  item is always rolled, and with a value (a lair's 1200) the value is ignored. **Ours:** the test
  is what it was meant to be: with a value, the item's cost must lie between half of it and all of
  it; with none, any prefab item that fits the books may come. The merchant therefore also sells
  prefab items (their price is three times the cost, so the great ones are dear). **Check** with
  play.
- **A random artifact's power count.** `Create_Random_Item` reads the item kind before it is drawn,
  so every non-Enchant item gets four powers (its comment says melee weapons four, the rest
  three). **Ours:** the count follows the kind drawn (sword, mace, axe, staff and wand four; the
  rest three).
- **A merchant's prefab item not bought goes back** to the pool (declined, lapsed or too dear); the
  original keeps it taken once drawn. Prefab items are otherwise given once a game, as in the
  original.
- **The vault has no limit** (task 334). The original's fortress vault holds four items and six more wait on the award list, and items beyond that are lost. **Ours:** any number; the item screen shows four slots with an arrow on each side to scroll through them. Releasing heroes can therefore never leave items without a place, and there is no award list: a new item goes straight to the first free vault slot.
- **A lair's spell treasure is a spell the wizard can use** (task 305). `WIZ_RollSpellReward` marks a realm
  valid when the wizard has *no* books in it (inverted: it also looks for a spell the wizard "knows", which
  only a realm with books has, so it rarely finds one) and its index arithmetic is muddled. **Ours:** a
  random realm the wizard has books in, or arcane; one book gives up to uncommon spells, two up to rare,
  more up to very rare (the original's `Max_Rarity`), arcane up to rare; a spell not known yet (the
  rolled rarity, then dearer, then cheaper), never the Spell of Mastery or Return. A hoard with no such
  spell pays its value (rarity squared times 50) as gold and mana.

## 11. Heroes (task 219)

- **Availability is a state.** The original keeps whether a hero can be hired in its level (0 or
  more free, `-20` gone, other negatives dead). Ours has `Free`, `Serving`, `Dead` and `Gone` and
  keeps the experience separately, which gives the same results without the coding.
- **Arcane Power needs a magic ranged attack.** The original lets any hero but the Knight draw
  it (its own comment says the Elven Archer was meant), and doubles it only for the fireball,
  sorcery, death, ice, shaman and nature attacks, leaving the lightning attack out. Ours skips
  the draw for a hero with no magic ranged attack (lightning included) and doubles it for the
  rest.
- **Lucky stops at Lucky.** The original has no `break` after the Lucky case, so a Lucky draw
  also tries to raise Agility (a missing `break`, ReMoM's OGBUG note). Ours does not: Lucky, like
  Noble and Charmed, is open to every hero type and costs one pick, and Agility is a warrior
  ability drawn on its own.
- **Noble, Charmed and Lucky are general.** As in the original they ignore the warrior and mage
  budgets (any hero type can draw them); Torin never draws Noble.
- **One set of heroes for the game.** The original keeps a roster for each of its five wizard slots,
  so two wizards can both have the same hero. Here a hero is an individual: the 35 heroes are rolled
  once for the game, a hired hero serves one wizard and no other can hire it, a hero let go is free
  for anyone with the experience it has, and a dead one can be raised by any wizard with
  Resurrection. A hero's name is the first of the original's five. The roll comes last in `new_game`,
  after the map and the starting cities, so those stay as they were; every later draw of a seed
  moves once, and the soak numbers in `ai-design.md` were not regenerated.
- **A hero that flees and is lost, or is killed by a spell, is `Dead`** and can be resurrected
  (the design doc's open question 4: whether the original makes the fled ones revivable is not
  settled). Unpaid upkeep and dismissal make a hero `Free` (hireable again with its experience),
  as do a wizard's defeat and the loss of a city that turns neutral (task 844).
- **No limit of six heroes.** The original lets a wizard serve six heroes at most. Ours has no
  limit: a wizard may serve all 35. The hero screen scrolls six at a time. The chance of a hero
  offer still falls with the number of heroes served.
- **Free heroes are picked among all who qualify** (summoning, a freed prisoner); the original rolls
  up to 100 random types and may find nobody.
- **Hero spells are refused before they are paid for.** The help says Summon Hero, Summon
  Champion and Resurrection "fail" with six heroes. Ours does not start the cast when the wizard
  has no summoning circle, or nobody who could come (and Incarnation when Torin is
  serving or gone), so no mana is lost. A summoning that was paid over turns and then finds
  nobody is lost, with an event.
- **Resurrection names the hero.** The wizard chooses which dead hero returns
  (a `Target::Hero` target); the original lists the dead heroes for a human wizard
  (a single one is raised unasked) and a computer wizard takes the last in type order
  (`Units::ai_resurrection_pick`). Torin is never on the list, as in the original (only
  Incarnation brings him). The original also marks hero type 0 gone when the list is empty or
  there is no free place; that bug is not copied. Heroes arrive at the summoning circle (hired ones too).
- **Recall Hero is a battle spell that risks nothing**: the hero leaves the field and is at the
  summoning circle after the battle, not counted among the fleeing.
- **Heroes cannot be dismissed yet**: the Dismiss button refuses them until the items they carry
  have somewhere to go (task 221).
- **Names.** A hero's name comes from `crates/f4x-lang/content/text/en/name/hero.ron` (five a hero, one per wizard
  number).
- **Hero abilities (task 47).** Legendary adds fame (3 times level plus one; 4.5 times for the
  greater one): the original's fame code for it is commented out, the help promises it, so ours
  counts it (living hero units only). Charmed is +30 resistance as in the original, but ours is a
  real stat: the unit sheet shows it and overland spells honour it (the original adds it only
  inside battle checks, so its sheet shows nothing). A hero has one tier of an ability, never both the plain and the
  greater one as the original's two flags would allow. Leadership leaves out the undead as well as
  the fantastic creatures (the original tests the race only); the help says undead.

### Offers each turn (task 220): original bugs fixed

- **The computer wizards meet the merchant too.** The original offers the merchant's item to the
  human only, which leaves the computer wizards without a source of items. **Ours:** every wizard
  rolls it, with the same chance, price and Charismatic discount. A computer wizard buys when it
  has a hero to carry the item and the price is at most half its gold, and puts items on heroes at
  the fortress (`f4x-ai/src/offer.rs`; the first fit, a better choice is task 222).
- **Every wizard's chances use their own fame.** The original computes the fame once, in the
  human's merchant branch, and reuses it for every wizard's mercenary and hero chances, so the
  computer wizards were offered by the human's fame (or 0 when the human is skipped). **Ours:**
  each wizard's own.
- **The price is tested after the Charismatic discount** (the merchant's item and the
  mercenaries: the original tests the full price, then halves it). A wizard who can pay the half
  price is offered the item or company.
- **A level 2 company can be offered.** The original tests "above 90" twice, so the level is 3 or
  1. **Ours:** above 90 level 3, above 60 level 2, else level 1 (the same steps as the company's
  size). **Check** the intent against the help text.
- **The mercenary pool is drawn from a list.** The original draws a random unit number and tries
  again up to twenty times, with a test against an unset variable (`_turn / 2 < Total_Cost`, which
  reads an uninitialised cost) and tests on towers' owners that read as the wrong way round.
  **Ours:** a unit is drawn uniformly from the ordinary race units that are not settlers or
  boats and not the Draconian engineers (Draconians fly and need no roads; the original leaves out
  Draconian units with a construction value, which I take to mean these, not checked), of the races of the
  planes the wizard has a city or unit on (Myrror races need a Myrror presence). No offer before
  turn 30, as in the original; the unset-variable test is dropped; towers do not widen the pool.
- **The unit cap and eviction.** The original drops the weakest unit when the units at the
  fortress pass nine (`Evict_Weakest_Unit`). **Ours:** a company is not offered when the
  summoning circle's square cannot hold it, so nobody is lost.
- **The computer wizard's hero test** (`AI_Accept_Hero`): its comment says "cost less than 90% of
  gold", its arithmetic accepts a hero up to a ninth over the gold (`gold * 100 / 90 >= cost`) and
  reads the hero's base cost, not the price with its level. **Ours:** the price (with level and
  Charismatic) must be at most nine tenths of the gold. The computer wizards' mercenary test is the
  original's: from turn 50, a price of at most half the gold.
- **Offers wait for an answer** in `Player::offers` (saved) instead of being a modal call inside
  the turn change; what is not answered by the next turn change lapses. The computer wizards
  answer in `f4x-ai` at the start of their turn.
- **A hero's offer needs the fame the original asks of a hire** (`(cost - 100) / 10 < fame`) and is
  priced with the kept level, as `Hire_Hero_Popup` does; the offer is made even when the wizard
  cannot pay, as in the original.

## 12. Recorded elsewhere

Decisions already written down in `design.md` section 11 that depart from, or choose between,
the original's ways. Kept there; listed so this file is a complete index.

- Population is kept in citizens plus tens, and **surplus tens carry over** instead of being
  discarded.
- Economy and movement rules in "Economy and movement" (spare food sold two for one, a finished
  item leaves the city with no production until its owner chooses again, replaced buildings cost no
  upkeep, a unit with any movement left may always step): check each against the original before
  relying on it.
- Saves are snapshots, not command logs.
- Help text rewritten where it disagrees with the game's code (the game's own help is `crates/f4x-lang/content/text/en/help/help.ron`, edited by hand; the importer no longer reads the original's help).

## 13. Casting in battle (tasks 51, 159 and 265)

- **Life Drain gives a wizard mana, not skill.** The help says "converts the drained life into mana
  for a spell caster wizard"; the original's code adds three casting-skill points for each point
  drained (`Apply_Life_Drain`). Here a wizard gets 3 mana for each point; a hero or creature that
  cast it heals that many hit points, as in the original.
- **Every item's spell can be cast**, not only the first slot's (`COMBINIT.c`, bug H22), and the
  charges stay on the item after the battle.
- **A cast by a unit costs the spell's plain cost** in the unit's mana, as the original's does; the
  original's check that a unit has "at least 5 mana to cast anything" is not kept (the spell button
  needs only the mana of the spell).
- **Earth to Mud** follows the original's 12 half-moves (6 moves) to enter (the help says "all its movement
  points"), and turns open ground only, where the original tests the terrain group (grass and dirt).
- **Cracks Call** works on the one square aimed at (as `Apply_Cracks_Call` does); the help's
  "fissure" suggests more. It never swallows a unit with Merging (patch IW106; the original lets
  it, a logic error: such a unit moves through the ground). Fixed for every setting set, no setting.
- **Heroes' skill at the fortress** (`Player_Hero_Casting_Skill`): half a hero's mana for each
  hero on the fortress square, added to the skill that pays for a spell over turns, for that turn
  only. The spell book's displayed limit in the original includes it; the limit for casting at once
  here does not.

## 14. Advisors, the Chancellor and the Settings page (tasks 71, 89 and 272)

Decided 16 October 2026, from ReMoM's `AdvsrScr.c`, `Surveyor.c`, `REPORT.c`, `Settings.c`.

- **The Surveyor's numbers come from the rules' data**, not the original's fixed strings. The
  original writes each terrain's food and bonuses as text (`Surveyor_IDK_Print_Terrain_And_Effect`);
  we print the terrain's name, its food in halves and its production percent from the content, and
  the shore, river and river-mouth gold bonus (10, 20, 30) as a line of its own, since those are not
  terrain types here. Minerals and sites say what their `CityBonus` gives.
- **An existing city's survey shows its real maximum size** but not the original's added guild,
  road, Inspirations and Prosperity bonuses (`Compute_Base_Values_For_Map_Square`); the percent
  figures are those of the land around it.
- **A lair's guards show only on squares in sight now**; elsewhere the panel says "Unexplored". The
  original keeps a scouted flag per lair (`Misc_Flags`), which we do not have.
- **The Surveyor is a map mode** (the side panel over the right column, the map live), a click
  centres the map. The original is a screen of its own with the same panel; the look is the same.
- **The Astrologer is a subscreen of History** (task 881), reached by a link on the History screen,
  not an advisor of its own (F5 is the Diplomat, task 489). It does not show the original's three
  scores (army strength by upkeep, magic power, spell research); it shows what the AI weighs a wizard
  by (`docs/ai-diplomacy-b.md`, "Strength: two axes"): the military (the army, and in a lighter shade
  the share of its cities' output over `war_turns`), the army alone, and the turns to the Spell of
  Mastery ("never" when the wizard cannot reach it). The figures are those of the round's tally, all
  seeing, for every wizard met.
- **The original's Spell Research score** (still the third place on the Diplomacy list) counts a
  spell's place in its realm in the order of our content, not the original's spell table
  (`Astrologer_Research`); the scores are only a comparison. Only wizards are compared, never the
  independent players.
- **The History screen prints the real month** in its corner. ReMoM's reconstruction always prints
  the ninth month name (`months[8]`); we have not checked the original's code, so this may be its
  behaviour copied, or a reconstruction slip.
- **The Tax Collector's rows come from the rules' tax table** (`tax_unrest_percent`), gold a half per
  rate step, so a changed table shows up there. The original has the seven rows written in.
- **The Grand Vizier's question is the original's stone confirmation box** (`Confirmation_Box`, with
  its Yes and No buttons); switching it off asks nothing, as in the original. The list box marks the
  Vizier with a star while it is on (as the original's "Grand Vizier*").
- **The list box's colours are chosen by eye**: the original sets font colours by palette index
  (`COL_ListSel_Titles`), which we do not have.
- **The Chancellor's scroll** lists what the player has lost and gained, but not everything the
  original does: no per-unit names for drowned units and none for units killed by spells (our events
  count them and do not say whose they were), no dedupe of a city that grew and shrank in one
  turn, and no random events until task 68. Its building heading is "Destroyed Buildings", the
  original's unused string; the original's code prints "UNITS KILLED" over that list, which reads
  as a slip. U, D, the arrows and the wheel scroll a long scroll; the original has the keys as an
  empty TODO. Colours and the speed of the unrolling are chosen by eye.
- **The Settings page keeps its switches in `settings/preferences.txt`** (one `name=0|1` line each),
  not in a binary `MAGIC.SET` with the hall of fame and save names beside them. Escape saves them
  too; the original writes only on OK. A **Game...** button leads to the game's own settings
  (task 94), which the original keeps on the new-game screens. Random Events is a rules switch here
  as in the original, but it is stored with the preferences until task 274 decides where it lives.
- **An art scale (1, 2 or 4) is stored beside them** (`art_scale=N`, read at start-up, or
  `--art-scale N`): the screens keep the original's 320 by 200 layout and the art may be 640 by
  400 or 1280 by 800 for the same layout (`resolution.rs`, task 393). The original has one size.

## 15. Ice Storm and Fire Storm (task 56)

- **They follow the help text.** ReMoM has no code for either spell's effect (only their animations
  and the AI's wish to cast them), so there is no original rule to copy. Ice Storm is a strength 6
  magic cold attack and Fire Storm a strength 8 magic fire attack, each on every figure of every unit
  on the chosen square, the caster's own units and a city's garrison included, rolled with a battle's
  dice. Magic immunity and cold or fire immunity stop them. Decided 16 October 2026; they use the
  rules framework's `UnitsOnChosenSquare` selector, as Black Wind now does.

## 16. Wind Mastery (spell 57)

- **Our own rule, decided by the user on 16 October 2026.** The original scales only ships (the
  owner's Wind Mastery gives x1.5, each rival's halves; see B37 in
  `archive/help-vs-implementation-conflicts.md`). Here a wizard with Wind Mastery gets x1.5 movement for all
  their ships and flying units, overland and in battle (`unit_max_moves`). While any wizard holds the
  spell, every wizard without it gets x0.5 for ships and fliers. Nothing stacks: two holders both get
  the bonus and no one is halved.

## 17. The world-scale spells (Meteor Storm, Great Wasting, Armageddon, Call the Void, Nature's Wrath)

- **Great Wasting** strikes three to six random land squares on either plane each turn (ReMoM: four
  to six), **anywhere**, the squares round the caster's own cities included (changed by the user,
  17 October 2026). A corrupted square gives its city no food, production or mineral, as before, and
  now also adds one unrest (one more rebel) **per corrupted square in the city's area**. The
  wizard who **keeps Great Wasting going** is proof against all that: their cities' corrupted
  squares still yield, add no unrest, and give **one power each** (counted once per square for the
  wizard, added to the power base like a volcano's, not to the city's own mana); in a **battle on a corrupted
  square** that wizard's spells carry no range penalty (the cost of distance from the fortress is
  capped at the normal one for one). Every one of those benefits ends the moment the spell does,
  and someone else's Great Wasting protects nobody. Every corrupted square, from any source, has a
  two in a hundred chance each turn of healing by itself (like a cooling volcano; the original's
  corruption is permanent until purified).
- **Armageddon differs from the original's** (decided by the user, 17 October 2026; the sea, the
  unrest and the volcano power were set again on 23 October 2026): it raises three to six volcanoes a
  turn on **any** square of either plane, the caster's own cities included, but not on a square with
  a node or other site, or a volcano already; **the sea too** (a volcano island; a ship on the
  square sinks), where the original never raises one, but a sea square is kept only one time in five
  of the times it is rolled; and a volcano that comes up on a **city's own square** (not the
  squares around) kills each of the city's buildings, units and citizens with one chance in four
  (the original destroys nothing; never the last citizen). The original's **unrest** is a bug-looking
  assignment that sets the pacifying of every other wizard's city to minus two, which wipes out its
  buildings; as in the **community patch** the buildings (the religious ones too) keep working and
  **every city that is not the caster's has two more unrest** while the spell lasts. Each volcano
  is an entity with its owner, the caster, and gives its **owner** one power a turn, as the
  original's `Volcano_Counts` does (an earlier rule here paid the caster for every volcano in the
  world; it is gone).
- **Volcanoes in general** (also Raise Volcano's): each new volcano has a one in five chance of
  bringing a mineral, and each turn each volcano has two chances in a hundred of cooling (`cool_per_mille`; Caster of Magic: one in 200) into plain
  mountains (the original rolls `Random(100) < 3`, two in a hundred; its comment says three). Neither
  was in the game before.
- **Meteor Storm:** strength 4 fire attack on every unit outside a city, the caster's too, then
  1 percent for each building of other wizards' cities (`spell/world.rs`).
- **Call the Void:** no loss of citizens (the original loses half); the surrounding squares are
  corrupted at one in two.
- **Nature's Wrath** shakes the cities of the wizard who casts a death or chaos spell (not the
  holder's own).
- **Great Wasting's unrest:** like Armageddon's, the original's assignment (the pacifying set to minus
  one) is read as one more unrest in every city that is not the keeper's (24 October 2026); with
  Armageddon also up, only Armageddon's two count, as in the original, where it overwrites.
- Details and the original's numbers: conflicts B38 to B41.

## 18. Stasis and Time Stop

**Stasis in a battle.**
- Original: the combat code never reads the stasis flag, and the wiki says a unit in stasis moves and
  fights as normal in a battle (it stays frozen on the overland map after it). The help only says the
  spell "paralyzes" the units.
- Ours: a unit in stasis does nothing in a battle, on any of its turns, as if asleep: it has no moves
  and cannot attack (until 11 December 2026 only its first turn was held). A unit with Magic Immunity
  is not put in stasis (the spell's `harm_types` are Magic and the Sorcery realm); neither the help nor
  the wiki says so, the owner's ruling.

**Time Stop (spell 80).**
- Original: the help says time stops for the enemy wizards, their troops and spells, and only the caster
  moves units and pays maintenance, on this spell only. The wiki adds that no town makes gold, food,
  production or research for anyone (the caster too), that the caster's units heal and the others' do
  not, that battles are fought as normal, and that neutral monsters are still spawned. ReMoM lets the
  others' towns still grow and produce.
- Ours: as the wiki says (`reference/wiki/Time Stop ... .html`); the caster pays only the spell's 200 mana a
  turn, and the spell ends when it cannot. Founding a city is refused to the other wizards, and the AI's
  armies, settlers and ships wait. Production and casting orders are accepted and change nothing during
  the stop (the original skips the human's whole turn). Spawned neutral monsters cannot move.

## 19. Magic Vortex (spell 105)

- Cast on a free square of a battlefield; at most ten at once; units cannot walk through one. At the
  start of each turn every vortex makes three random moves; its owner may move it one more square on
  their own turn (click it, then the square; the console has `bvortex`). The computer's vortices never
  get that move, as in the original. A vortex deals 5 damage to a unit on the square it comes to
  (not Magic Immunity or Righteousness), strikes each unit next to the square with a lightning bolt
  (strength 5, one chance in three; the original's code says one in three, the manual one in four),
  and adds 5 to the city damage over the city area.
- The learned brains do not cast it (`f4x-learn` `NOT_TRAINED`), so their input shape is unchanged.

## 20. The Spell of Mastery announcement and the AI's answer (task 61)

- The original shows the announcement to every player as a full-screen animation. Here it is
  `Event::MasteryStarted`, a text notice for the human and a log line; the animation is task 287.
- The original's AI only reads that a wizard is casting it (hostility +50, peace no protection).
  Here the AI also reads how much mana the caster has left and weighs a race against a war
  (`ai-design.md` section 7, step 4). That is a deliberate extension.

## 21. Lo Pan's starting books

The original's Lo Pan has five sorcery and five chaos books and the Channeler retort, twelve picks. Ours has four sorcery books (`crates/f4x-def/content/wizards.ron`), eleven picks, as the other presets.

## 22. When mana, gold or food run short (tasks 62 and 292)

- The original disbands the newest units without asking, and only for the human wizard: its
  `Players_Apply_Upkeeps` calls `WIZ_MatchFoodUpkeep` and `WIZ_MatchGoldUpkeep` for player 0 alone,
  so an AI's gold is clamped at 0 and its army stays. It spares summoned creatures, heroes and
  anything with `Transport`, and the mana version (`WIZ_MatchManaUpkeep`) picks a random kind of
  asset and only the summons part is written.
- Here the human is asked before ending the turn (`upkeep_prompt.rs`): one list of the spells and
  summons that cost mana and of the troops that cost gold or food, the default marked: the highest upkeep in the missing resource, then the cheapest to make, then
  the newest (heroes and loaded ships last), for gold, food and mana alike, where the original
  takes the newest (and, for mana, only summons: its enchantment branches are stubs).
  The AI follows the same rules and answers through the same commands (`ReleaseUpkeep`,
  `ReleaseTroops`; `f4x-ai/src/shortfall.rs`: sell dispensable buildings, then let go of the
  cheapest units, loaded ships and heroes last). Independent cities pay upkeep like everyone and
  are settled by the turn change as they were.
- Food comes before gold, and a unit let go for food no longer counts for gold.
- Heroes can be let go (the original never does): they are free again, for any wizard to hire,
  and their items come home to the armory. Items that do not fit are the owner's to disband for
  mana (the AI: the cheapest). Task 293 (a bigger armory) and 294 (selling items) follow.
- A ship let go with passengers aboard turns neutral and sails, a turn's worth at a time, for the
  nearest shore with a free square, unloads there and is released. A ship in port or without
  passengers is released at once. If no shore is free the passengers are lost.
- Announced to wizards in contact: the shortage of mana, gold or food, and any hero who leaves.

## 23. Fame (task 72)

- The help (topic 765) says building a new city earns fame and any lost major battle costs a point.
  The original's code does neither, so the help now follows it (in our `help.ron`): founding gives
  no fame; the loser loses the fame of fallen heroes (half their level, rounded up) and of a lost
  city (its size), and a human wizard above 20 fame loses one more point for a major defeat.
- What counts as fame: earned fame, Legendary heroes (task 47), and 10 while Just Cause lasts
  (`World::fame`). Fame lowers gold upkeep one for one and raises the chance and the quality of
  hero, mercenary and merchant offers. Each wizard's own fame is used (section 11).

## 24. Terrain food, production and invisibility (task 78)

- **Square food and production** follow the original's `Square_Food_x2` and `Square_Production_Bonus`
  (`Economy::square_food`, `square_production`): river squares, shore water, lakes and river mouths,
  and magic nodes (whose square has a base terrain of its own, section 33) give the original's food; Gaia's Blessing doubles
  forests and nature nodes. A river square gives no production bonus, as in the original, where a
  river replaces the land. Details in `archive/help-vs-implementation-conflicts.md`.
- **Blur** is a flat -1 to the attacker's chance to hit (none for an attacker immune to illusions), not the original's 10% miss for each point of damage.
- **Invisibility in battle** (`Battle::seen_by`): as in the original, an invisible unit is hidden from
  the enemy (not drawn, not clickable, no ranged cursor) until an enemy unit is next to it or the
  enemy has a unit immune to illusions. Ours adds that a unit that attacks or casts shows itself
  until its side's next turn, and that the penalty to hit grows by one for each square of
  distance (the original takes a flat 1 off), none for attackers immune to illusions. A side's own
  invisible units are always targetable by it. Visible invisible units are drawn as ghosts. Area
  spells still reach hidden units. Scripted and learned battle AI see only what their side sees.
  Invisibility that begins mid-battle hides at once.

## 25. Banished wizards that resign (task 82)

- **Resignation** follows `Banish_Wizard`/`Resolve_Wizard_Conquest`: a wizard banished with
  cities left, whose casting skill with heroes is under 40 or whose mana is gone, is defeated at
  once (no -20 relations hit, only the final -40). This holds for the human too (task 341, the
  project owner's choice "as ReMoM"); a human who can pay is asked at the moment of banishment
  (`Command::Resign`, console `resign`; the client box shows the turns the spell needs).
- **The Spell of Return is paid with mana by every banished wizard** (task 341). The original lets a
  banished computer wizard pay its nominal skill every turn whether or not the reserve covers it, and
  floors the reserve at 0; ours does not. With no mana the spell cannot advance and the wizard can
  only resign. The computer wizard's script converts gold into mana to cover the payment (the
  original does it inside the rules, `AI_Update_Gold_And_Mana_Reserves`), with the AI work of task 339.
- **Conquest spells** are taken as in `Conquest_Spells`, including its quirk that a banished human
  keeps their spells (the original calls it only in the computer-wizard branch of `Banish_Wizard`).
- **Banished wizards and talk.** The original refuses the diplomacy screen to a banished human and
  has the computer wizards make no overtures to them. Ours refuses any banished wizard to start a
  proposal, a war, a treaty break or a gift (`DiplomacyError::Banished`), human or computer; an
  offer can still be answered. It does not copy the early return in `NPC_To_NPC_Treaty_Negotiations`
  (ReMoM marks it an `OGBUG`).
- **A defeat takes all the spell instances the wizard cast** (the original stores no caster for unit
  enchantments and so cannot end the loser's enchantments on other wizards' units; ours does).
- A resigned wizard's cities turn neutral and join the neutral player of their race, as the independent cities do;
  garrisoned normal units go with the city, heroes and conjured creatures are dismissed, all other
  units are dismissed, as in the original. The original halves the human's mana twice when they
  resign; ours halves it once.

## 26. Melee against fliers (task 107)

In the original a unit that does not fly deals no melee damage to a flying unit (`Combat.c`, `Battle_Unit_Process_Attack`; counter-attacks, thrown and breath attacks excepted). The setting `rules.melee_vs_fliers` chooses: `zero` (the default since 30 October 2026, the original's rule), `half` (the walker's melee strength halved, rounded up, so a walker that cannot be rid of a flier is not helpless; this was our rule before) or `full` (no rule). Only `half` and `full` diverge. "Walker" here is any unit that does not fly, ships and swimmers included. The flier's own blows are at full strength as before.

## 27. Enchanted roads can be dispelled (task 107)

Enchant Road is permanent in the original and nothing removes it. Ours is permanent too, but a dispel cast on a map square (Disenchant Area, Disenchant True) rolls against Enchant Road's difficulty (its cost, 100, times the usual realm multiplier) and on success turns that one square back into a plain road. The road keeps no caster, so the caster's own roads can be dispelled as well. Myrror's roads are magic by the plane and cannot be undone. Help topic 55 is corrected (`HELP_CORRECTIONS`).

## 28. Road building time (task 107)

`Turns_To_Build_Road` (`Terrain.c`) gives grassland 3, desert 4, forest, hills and tundra 6, mountains, swamp and volcano 8, a river square 5, and a node 4 (sorcery) or 5 (nature, chaos). Ours matches on all of these except the river: a node is a terrain of its own here too since task 338 (`terrain.ron`, section 33), and `turns_to_build_road` (`map/road.rs`) gives it the original's 4, 5 and 5 (tested). **The one departure is the river's bridge:** ours adds two turns to the time of the square's ground (grassland with a river 5, as the original; forest with a river 8, mountains 10), where the original gives every river square a flat 5. The turns are divided by the stack's construction points with a minimum of one turn, as in the original. (Corrected 10 November 2026: this section used to say a road on a node took the ground's time, which was true before task 338.)

## 29. The 100-turn battle limit (task 107)

A battle still going after 100 turns is won by the defender (`TURN_LIMIT` in `battle/mod.rs`). The original has a limit too, **50 turns** (`Combat.c`, `Combat_Turn_Check`: `_combat_turn > 50` gives the battle to the defender), and ends with the message "All units retreat exhausted" (`message.lbx` 8) on the defeat scroll. We had recorded the limit as our own invention, which was wrong; the owner decided on 17 October 2026 to keep 100 knowing this.

## 30. Spell Animations setting covers battle casts (task 280)

In the original `magic_set.spell_animations` gates only the overland spell animations (summons, city enchantments, Change Terrain, the learn-spell scroll: `Spells130.c`, `Spells137.c`, `Spellbook.c`); `Combat_Cast_Apply_Spell_Effect` is always called with `anims_on` true, so battle animations ignore it. Ours skips the animations of the human's own battle casts when it is off, as the help (690, "spells you have thrown") reads and as a player who switches it off would expect. The rivals' casts still play. Decided 18 October 2026; `battle_screen/spell_anim.rs`. The overland animations do not exist yet (task 306, `archive/overland_spell_animations.md`); when built they must check the same `Pref::SpellAnimations`, with the original's off path (the "You have completed casting..." box, which `spell_notices` already is).

## 31. Spells that are not cumulative (task 349)

The original refuses three pairs on the map only (`Cast_Spell_Overland`, `OverSpel.c`): Stone Skin
on a unit with Iron Skin, Resist Elements on one with Elemental Armor, and a third whose message
reads "Resist Magic is not cumulative with Magic Immunity". Its code for that third check tests
Resist Elements against Wraith Form and shows that message, which looks like a slip of the
reconstruction (ReMoM), since the asm is not at hand; **ours refuses Resist Magic on a unit with Magic
Immunity**, as the message says. The battle target check of the original has no pair check, so a
battle spell could be cast over its better twin; **ours refuses the pairs in battle too** (decided
23 October 2026), with `SpellError::NotCumulative`. As in the original (`COMBINIT.c`: Iron Skin
"else if" Stone Skin), the stronger spell wins when both are on a unit, whichever came first: Iron
Skin may still be cast on a unit with Stone Skin and replaces its bonus, and takes it back again if
Iron Skin is dispelled. The original asks the player to confirm a second cast of a global
enchantment (message 16) and refuses Holy Weapon while Holy Arms is up (message 17); ours refuses
Holy Weapon alike, for the AI too, and leaves the global's confirmation to the "continue casting?"
prompts (task 350).

## 32. Raise Volcano in the sea (task 348)

The original refuses Raise Volcano in water (message 36, "Volcanoes can not be raised in water").
**Ours allows it** (decided by the user, 23 October 2026): a volcano may rise in the sea and
makes a volcano island, as Armageddon's already do; a ship on the square sinks and those aboard
are left on the land. Mountains, hills and squares with a node or other site are still refused.


## 33. Node base terrains (task 338)

In the original a magic node is two things: the base terrain of its square (`tt_SorceryNode`,
`tt_NatureNode`, `tt_ChaosNode`) and the node record. Ours has both too: the node is a feature and
the placement step puts `sorcery_node`, `nature_node` or `chaos_node` terrain under it
(`crates/f4x-def/content/terrain.ron`). Food, production and movement are the original's (`Square_Food_x2`,
`Square_Production_Bonus`, `TERRSTAT.LBX`): sorcery 4 / 0 / 1, nature 5 / 3 / 2, chaos 0 / 5 / 3.

- **Nature node food is 5 in the original's half-food units, 2.5 food in `terrain.ron`** (decided by the user, 23 October 2026): the original's in-game
  `Square_Food_x2` gives 5, while its new-game code (`MAPGEN.c`, also marked there as a bug) gives 4.
  Until task 338 ours gave 4 (`B16`).
- **A river is cleared under a node**, since the original's node replaces the river tile.
- **A nature node is a forest and a chaos node a mountain** wherever the original asks
  (`Square_Is_Forest`, `Square_Is_Mountain`): Forester and Mountaineer movement, Gaia's Blessing and the
  battle ground. The original's `Square_Is_Node` tests the sorcery node three times and so finds only
  that one; ours finds all three.
- **A chaos node is not a volcano.** Both are drawn with similar art, but a volcano raised by a
  spell is a mountain square with an owner (a power point a turn for the owner, a 2% chance to cool
  each turn); a chaos node never changes and has no owner of its own.
- Change Terrain, Raise Volcano and Corruption refuse a node square, as the original does
  (Corruption with its own message 41; Change Terrain with the fixed-terrain words, task 350).

## 34. Terrain movement costs (task 240)

`TERRSTAT.LBX` entry 0 holds six bytes for each of the 770 terrain types of the map: the half-move cost
for the unused mode, walking, Forester, Mountaineer, swimming and sailing (255 is "cannot enter";
`Movement_Mode_Cost_Maps`, `MAPGEN.c`). Read on 24 October 2026 for the types a generated map uses
(ids as in `TerrType.h`; the Community Patch changes only the volcano, id 179, to a mountain's costs):

| Terrain | Original, walking | Ours (`terrain.ron`) |
|---|---|---|
| Grassland (162, 172 to 176) | 1 | 1 |
| Forest (163, 183, 184) | 2 | 2 |
| Mountains (164, 259 to 274) | 4 | 4 (changed 24 October 2026) |
| Hills (171, 275 to 291) | 3 | 3 (changed) |
| Desert (292 to 451) | 1 | 1 |
| Swamp (166, 177, 178) | 3 | 3 (changed) |
| Tundra (602 to 761) | 2 | 2 |
| River squares (233 to 258) | 2 | (the terrain's own) |
| Sorcery node / nature node / chaos node (168 to 170) | 1 / 2 / 4 | 1 / 2 / 4 (changed) |

So hills, swamp and mountains cost one more move in the original than in the game, and a chaos node
(a mountain) 4. The Forester column makes forests cost 1, the Mountaineer column hills and
mountains 1 (as ours does). Entry 1 (196 bytes) is the 14 by 14 racial unrest
table (`TBL_Unrest`), which `rules.ron` (`racial_unrest`) already holds, identical (the Klackon's -2 is
the byte 254); `TERRTYPE.LBX` is the generator's autotile lookup (task 150). **Changed on 24 October 2026**
(decided by the user, task 372): hills, swamp and mountains and the chaos node now cost the original's 3, 3,
4 and 4. **Swamp food** is half a food (`food: 1`), which the original's code gets wrong (`Square_Food_x2`
returns 0, `OGBUG`) and a later patch corrects; ours follows the patch.

**The Mountaineer slowdown is treated as a bug and not copied** (decided by the user, 10 November
2026; not finally confirmed). In the original's data the Mountaineer column also puts 3 on
grassland and 2 on forest, so the ability makes other ground harder to enter than it is for anyone
else. The Community Patch removes this, and we take the patch as the bugfix: a Mountaineer's cost is
capped at 1 on hills and mountains and is the plain terrain's cost everywhere else
(`unit/movement.rs`). This is a deliberate difference from the original 1.31 (a Mountaineer on
grassland costs 1 here, 3 there), so a v1.31 rule set keeps it.

**A river square does not slow walking** (checked in `unit/movement.rs` on 10 November 2026; kept by
the user's decision). In the original a river square is a terrain type of its own (233 to 258) and
costs 2 to walk, so a river on grassland costs 2 where plain grassland costs 1. Ours keeps the river
as an overlay on the square's ground, and the walking cost is the ground's own (`terrain.move_cost`,
with no river term): a river on grassland costs 1. Roads and the Pathfinding, Forester and
Mountaineer caps work on the ground as before. Only the road-building time has a river term (the
bridge, section 28). Sailing and swimming on a river are not covered here.

## 35. Immunity fixes (task 263)

Three places where the original's immunity code is a known bug and the game follows the fix
(`combat.md` section 2.1 has the whole audit): **ships and catapults** have no magical weapon, so
weapon immunity stops them; **Wraith Form** is no shelter from Wrack or Call Lightning; **death
immunity** protects against Terror. The other differences listed there are kept as the original.

## 36. Ships in battle, lost ships and lakes (tasks 233, 234, 235, 236, 253, 352)

- **Sea battles** (233, 352): the original keeps land units out of a fight on the sea unless a
  Floating Island or Wind Walking carries them, and has no ship on the field. Ours lays each
  ship out as a deck of brown squares with pointed ends (`units.ron` `deck`), with one square of
  water between ships that a walker may jump for two moves; the land units aboard fight on the
  deck, and the Floating Island is a ship here. See `combat.md` "Water battles".
- **Attacking from a ship** (234): follows ReMoM, which bars nothing.
- **A ship lost** (235): the original has no rule; ours lets the passengers use the fleeing odds
  beside land (some drown) and drowns them in open sea; fliers and swimmers always survive.
- **The stack limit** (236): unchanged, nine units a tile with passengers counted; a separate fix of
  the limits is planned.
- **Lakes with an inflow** (253): drawn with the original's `_1LakeRiv_*` pieces, but the map is
  not rewritten: a lake without an inflow stays a lake (the original makes it desert) and extra
  inflows stay rivers (the original turns them to grassland).
- **Selling an item** (294): the original's anvil only turns an item into mana. Ours adds a sale
  (`Command::SellItem`, S on the item screen, `sell-item` in the console): the seller is paid half
  the item's value in gold at once, and the item is offered at that price (`Offer::Resale`) to
  the other wizards in turn, those whose fortress is on the seller's plane first, each group
  starting after the seller; a wizard who cannot pay is not asked. A computer wizard answers
  through `f4x_ai::answer_resales` by the merchant's rule (a hero to carry it, the price at most
  half its gold); a human sees the merchant's box. The first to take it pays the same price to
  nobody (the gold the seller got is the market's); if nobody does, the item is gone.
- **Map sizes** (343): the original has one map size, 60 by 40; ours offers four (45 by 30 to
  90 by 60) and scales the counts per 2400 squares.
- **Neutral city placement** (user's design, 24 October 2026): the original rolls squares at random
  (1000 tries a plane), 15 cities for 2400 squares at most; that is kept with `original_map_generator`
  on. With the custom generator the plane is searched row by row from the equator outward (a row
  south, a row north, and so on, the four polar rows left out), each row from west to east: a city
  goes on the first square that feeds five citizens and keeps 6 squares from every city and fortress
  and 5 from a node, tower or lair (the original keeps 4, 5 and 4), or on the best square within two
  squares of it. It stops at 15 for every 2400 squares or at the last row, so the cities lie in the
  middle belt of the map (`f4x-tools start-stats` counts what a game gets).
- **No limit on the number of units** (decided by the user, 24 October 2026, task 144): the
  original's unit table holds `MAX_UNIT_COUNT` entries, so production stops and says "Maximum number
  of units exceeded" (`NEXTTURN.c`, message 66) when it is full. Ours has no such table: the only
  limit is nine units on a square (`archive/large-stacks.md`). The warning and every check for it are not
  built and will not be.
- **Raiders and rampaging monsters** (task 376, `threat.rs`; the owner's design, 24 October 2026): the
  original's raiders are copies of a neutral city's garrison that walk out beside the city, with a
  third of the garrison removed to pay for them, and then head for a player's city; its monsters are
  made beside a lair and rampage. Ours raises the raiders *in* the city as new troops that cost no
  upkeep, and puts the city at war for good (`Aggressive`): all its spare soldiers take lairs and
  cities near it. Our new monsters take over the lair they are made in, the old guards are driven out
  and roam, settle in empty stands and attack the cities they find; the monsters that win a city
  vanish, as the original's message says, and the lair choice has no bias to the human's plane (the
  original rerolls towards it). A city a raiding city conquers is its own, not a new independent city
  (task P33's design is not built as written: the race players play instead). Both are on at every level.

The sea raid (task 683, setting `sea_raids`, off by default) has no counterpart in the original: a free party of a random race (a ship, one to four fighters and a settler) lands on the coast furthest from any city, instead of a raid out of a neutral city. Its fighters and the ship have no upkeep, as the other raiders' have not.

## 37. The three event switches the original never reads (tasks 269 to 271, 276 to 278)

In the original `magic_set.city_spell_events`, `overland_spell_events` and `summoning_events` are set
by the Settings screen and by the defaults (`Settings.c`) and read nowhere else (a search of ReMoM
finds only `MOX_SET.h`, `Settings.c`); their help (topics 678 to 680) promises what no code does. What
the original really does: `enemy_spells` gates every other wizard's spell animation (`OverSpel.c`,
`Spells129.c`, `Spells130.c`, `Spells132.c`, together with contact and, for summons, Detect Magic),
`enemy_moves` moves the view while a rival's detected troops move (`MainScr.c`), and
`auto_unit_information` shows the hovered unit's figures in a battle (`Combat.c`).
Ours reads all six. Enemy Moves centres the map on a rival's step and slides it (`map_slide.rs`), Enemy
Spells hides a rival's global-spell mirror and spell sound, Auto Unit Information hides the battle's hover
window (the right-click sheet stays), and Overland Spell Events turns the global-spell mirror off
for every wizard, as its help reads. City Spell Events and Summoning Events turn off the city-spell scroll (`city_scroll.rs`) and the summon scene
(`summon_scene.rs`). Overland Spell Events and, for a rival, Enemy Spells turn off the scene of Nature's Wrath striking a wizard (`wrath_scene.rs`; the original plays it every time, whoever sees it). The scene shakes only the mirror frame and the text for the first 16 stages, not the whole screen. A rival's summon needs Enemy Spells, Detect Magic and contact; its spell on a unit, a square or a city
needs Enemy Spells, Detect Magic and the square explored (a cast on the human's own city is always shown),
as in the original (`spell_sight.rs`). The global-spell mirror needs Enemy Spells only: the original tests nothing there. Decided 30 October 2026.

## 38. Refusals of the original that we added, and those we leave out (task 350)

Added (30 October 2026): a wizard target needs contact (line 27); Spell Blast needs the mana to match
the spell (68); Disenchant Area needs something of another wizard's on the square (28); Change Terrain on
a node says nodes may not be changed (34); a volcano cannot rise on a river (86); Lycanthropy refuses a
unit that Chaos Channels has already changed (64; the original's test forgets the wings, `CC_FLIGHT`,
so it lets a winged unit through); Lycanthropy refuses a catapult, which our data counts as a
fantastic unit (the wiki lists catapults as valid targets, which we take for a bug); a summoning needs room on the square (21); Web is refused on a
non-corporeal unit (71); a mass spell with no unit it can touch (79 to 83) is refused at the cast
(`NothingToHit`). Floating Island (58 to 60) was already refused by `check_floating_island`.

Left out on purpose:
- **"Continue casting?" prompts (12 to 16).** The original lets the wizard cast anyway after a warning
  (Planar Seal up, hero limit reached, no global enchantments to dispel, no contact, already cast). Ours
  refuses the cast outright with the reason, which is the safer rule and the same for the AI; no prompt.
  The second cast of a global enchantment is refused by the stacking check (task 349).
- **No settlers from a fortress's last citizens (11).** Settlers now cost a citizen (setting
  `rules.settlers_cost_citizen`, on by default) and need a city of two; the original's special line for a
  fortress's last citizens is covered by that same rule, with the general text.
- **Line 73 (Sorcery-immune unit).** I could not find which spell the original refuses it for; ours casts
  and the unit resists. Task 351 covers the lines whose trigger is not traced.
- **Dispelled-enchantment notices (18, 19, 20, 45, 46) and the rampage (10):** task 351.
- **The human-only branches of the diplomacy rules (task 368).** The original's code treats the human differently
  in five places; this game decides each. **Army size and city count** (`Diplomacy_Growth`): the original lowers
  the AI wizards' relation to the *human* when the human's army is stronger or the human holds too many
  cities; **ours:** the city count holds for every wizard, so an AI that spreads too far is disliked by the others;
  the army's is dropped (4 December 2026): a weaker wizard liking a stronger one less worked against the AI's own
  diplomacy, which meets a stronger neighbour by its fear (`ai-diplomacy-b.md`).
  **Peace duration** after a war: the original leaves only the human alone for `7 + Random(6)` turns; **ours:** each of
  the two is left alone by the other, and an AI wizard does not start a war of its own accord on a wizard with
  time left (`f4x-ai` `diplomacy::quarrel`). **Peace patience** wears down by a quarter of what an attacker does
  in a war: the original for a human attacker only; **ours:** for every attacker, so AI wars end by peace offers
  too. **Kept as rules:** the strongest recent action (`last_action`) is still recorded for a human attacker only,
  because it exists so the AI can remark on it to the human.


## 39. Random events: the quirks decided (task 303)

Rules of `events.md` where the original's code, its manual and our game part ways, and which side the game follows.

- **Population Boom with Stream of Life.** Both are a +100 percent on the city's growth here, so together they triple it; the original doubles twice and quadruples. Kept as it is: the sum of bonuses is how every growth modifier of this game combines.
- **Piracy.** The reconstructed code of the original computes `gold * 100 / (29 + d21)`, over three times the reserve, which the cap at zero turns into a theft of the whole reserve or nothing. The game follows the manual: 30 to 50 percent, rounded down to tens (`pirates_take`).
- **When a lasting event ends.** The manual says 5 percent a turn for all of them. The original's code does that for Plague and Population Boom only (after turn 3) and gives the six world events a chance that rises with their age (`d20 <= turns run - 2`). The game follows the code (`flat_end`, `world_end`), as it plays; the help text is the part that is wrong.
- **Depletion and New Minerals.** ReMoM stubs both and the original's are said to be bugged, so we use our own rule: a square in the area of one of the victim's cities, and for New Minerals a mineral by the spawn weights of the square's terrain (`find_deposit`).
- **Plague.** No unrest: the +2 unrest belongs to the Pestilence spell only, as in the code.

## 40. Army strength in diplomacy is the whole empire's (task 530)

- **The original** compares two wizards by the value (unit cost) of **their units on the second wizard's home continent**, i.e. the landmass of his fortress, on that plane only (`Invader_Army_Strength_Comparison` in `DIPLOMAC.c`, "invasion strength" against "defense strength"). It feeds the AI's rating of a threat, the human's threat screen and the AI's "superiority war" roll (one turn in twenty). A wizard with no units there is rated as having none, even with a large army elsewhere. The Insecticide notes (IW043) describe the bugs this code had: the roles were swapped, and it crashed when the AI had no units on its home continent. Patch 1.50 replaced the fix.
- **Ours** sums what **all** of a wizard's units on the map are worth in a fight, wherever they are, in spearmen (`diplomacy::army_strength`: the measured ratings, `UnitView::unit_power`, 4 December 2026; it was the unit cost before). The threat rating (`threat_modifier` in `f4x-ai/src/diplomacy.rs`) and the AI's reaction to a grown human army (`diplomacy_growth`) use that sum. Every division is guarded (`theirs > 0`, `mine > 0`), so a wizard without units cannot crash it.
- **Why we keep it:** the rating is the AI's own judgement (the AI is not a port, `design.md` section 8) and the sum of an army is what the player can see and reason about; an army that sits across the sea does not make a wizard look weak. No rule set changes it. If the home-continent measure is wanted later, only `army_strength`'s two arguments change.
- **The superiority war** of the original (`G_DIPL_SuperiorityWar`, rolled with the same measure) has no counterpart here: our AI decides on war by its own rules (`need_for_war` in `f4x-ai/src/diplomacy.rs`).

## Unit enchantments for normal units (tasks 433 and 452)

- **Which spells.** Heroism, Holy Armor, Holy Weapon, Eldritch Weapon and Flame Blade carry `unit_only: [Normal, Hero]` in `spells.ron` (the wiki's "Target Normal Unit or Hero": three Life and two Chaos spells; the original's spell type `scc_Unit_Enchantment_Normal_Only`). Fantastic and summoned creatures and undead are refused, overland and in battle, for the player and the AI. The AI's own list in the original (`Select_Unit_For_Enchantment`: Giant Strength, Eldritch Weapon, Chaos Channels, Flame Blade, Holy Weapon, Lycanthropy) is a choice of the AI, not a rule of the spells: it leaves out Heroism and Holy Armor and puts in Giant Strength, which the player may cast on a creature. Ours follows the player's rule for both.
- **Constructs.** Ships, the catapult and the steam cannon are normal units, as in the original, and also carry a kind of their own (`Construct`; a ship is `Ship`, which is a construct too), which spells and mods can single out. Lycanthropy refuses every construct (the original's `Cast_Lycantrophy` in ReMoM refuses heroes, fantastic creatures, the undead and Chaos Channeled units, not ships or catapults). Zombie Mastery makes no zombie of a sunk ship, and the autobuilder plans no ships.
- **Torin.** He is a hero and a Life creature. A spell may be aimed at a unit when any one thing the unit is passes, so Torin takes the normal-unit spells as a hero. The original is inconsistent: overland `Unit_Is_Normal` counts him as normal, but in battle the test `race >= Arcane` refuses him, a programming oversight. Ours accepts him in both. Darkness and True Light reach him as a Life creature (tested).
- **Spells that need a normal unit only** (Lycanthropy, Chaos Channels) refuse heroes and Torin as well, as they did (`check_become_werewolf`, `check_mutate`).
- An enchantment a unit already carries is not removed if it stops being a valid target: only casting is checked.
- **Chaos Channels takes heroes** as well as normal units (the original's test refuses only fantastic units and units already mutated or undead; the wiki says "Normal Unit or Hero").
- **Resist Elements** gives way to Wraith Form as well as Elemental Armor (`OverSpel.c`).
- **Curses a unit is immune to are refused before they cost mana.** The original does so for Sorcery spells against illusion immunity and Death spells against death immunity (`Combat_Spell_Target_Screen`); ours also refuses the immunities a spell names in `spells.ron` (Mind Storm). No mana is spent.
- **Warp Wood and Warp Creature** take a unit of any kind: Warp Wood needs a ranged missile attack with ammunition, Warp Creature a unit not warped already. Nothing in the original's code restricts the unit type. **Possession** takes heroes (it refuses fantastic units only).

## Doom Bolt, Star Fires and Warp Lightning are combat spells only (task 441)

The wiki pages in `reference/wiki/` (Doom Bolt, Star Fires, Warp Lightning) say all three "may only be cast during combat" and "must be targeted at an enemy unit". Our earlier note that the original lets them hit an enemy stack on the main map is dropped: **no overland cast**, as the content has it (`contexts: [Battle]`). The pages also fix the numbers, which `spells.ron` now follows: **Doom Bolt** (Chaos, rare, cost 40, research 1,120) deals exactly 10 points, with no roll to hit, no defence and no resistance roll; only Righteousness and Magic Immunity stop it. **Star Fires** (Life, common, cost 5, research 40) is one strength 15 magical attack on a creature of the death or chaos realm only (undead count as death, units made chaos creatures by Chaos Channels as chaos); the target rolls its defence. **Warp Lightning** (Chaos, rare, cost 35, research 880) is ten magical bolts of strength 10 down to 1, armour piercing: the target rolls half its defence against each. None of the three is a resistance spell (`resistible: false`).

## 41. A hero's abilities list shows eight lines on its first page

The original shows only four lines on the first page of a hero's sheet (the three item slots and one more), so the abilities start on the second page. Ours shows eight in two columns, as on every other page: the items and the level line in the left column, the hero's abilities (with their values for its level), the unit's own abilities and spells in the right one (`unit_screen::page_len`). Asked for on 10 November 2026.

## 42. A flying unit that is also non-corporeal moves as a non-corporeal one

The wiki page on Non-Corporeal (`reference/wiki/`) says Flying overrides it on the overland map: such a unit pays one move a tile but may use roads. Ours does the opposite: **non-corporeal comes first**, so a flying non-corporeal unit pays half a move onto any square and no road helps it (`step_entry` in `unit/movement.rs`). Decided by the user on 13 November 2026: a flying, incorporeal unit is treated as incorporeal. The rest follows the wiki: a walking or swimming non-corporeal unit enters water as well as land for half a move (changed 13 November 2026; before, water was refused), and it gets nothing from enchanted roads. A ship made non-corporeal (Wraith Form) crosses land the same way: the wiki's Wraith Form page names no exception for ships (decided by the user, 13 November 2026). **A ship's extra movement modes** (flying, non-corporeal) let it enter land and do not change its being a transport. When the movement ends while the ship is on land (Wraith Form dispelled or run out, the flight lost), **the ship is destroyed and its units stand on that square** (`World::drown_stranded`, `Event::ShipStranded`); a ship in a city of its owner is never stranded.

Two things the wiki calls bugs of the original, which we do not copy (the rule is that a bug the wiki lists is fixed, `design.md` section 11): **Wraith Form gives no shelter** from Call Lightning, Wrack, Flame Strike, Death Spell or Holy Word (tests `wraith_form_is_no_shelter_from_flame_strike_death_spell_and_holy_word`, `call_lightning_strikes_a_unit_under_wraith_form` and the Wrack test in `battle/tests.rs`), and **mud does not slow a non-corporeal unit** in battle (`ignores_mud` in `battle/mod.rs`), where the original's Earth to Mud does, which the wiki calls an oversight.

## 43. When Wrack strikes: at the start of each combat turn, not at the end of its caster's turn

The wiki page on Wrack (`reference/wiki/`) says Wrack strikes at the end of each of its caster's combat turns, "right before the enemy army makes its moves", and that the first strike comes as soon as the caster's turn ends. The original's code does not (ReMoM, `Begin_Combat_Turn` in `Combat.c`, checked 13 November 2026): at the start of every combat turn it applies Mana Leak, then Call Lightning and then Wrack, the attacker's before the defender's. So a defender's Wrack strikes right after the defender's turn, as the wiki says, but an attacker's strikes only at the start of the next turn, after the defender has moved. **Ours follows the original's code** (`Battle::turn_effects` in `battle/field.rs`): the wiki's timing is taken to be loose, and play and balance come before the wiki. The strikes per battle are the same, only the attacker's first one comes half a turn later than the wiki says.

What ours does differently from the original, and in agreement with the wiki, is not copy its two bugs (`Apply_Wrack` in `Spells133.c` marks both): Wraith Form gives no shelter from it, and n failed figures deal n points, not n x n (tests `wrack_deals_one_point_for_each_figure_that_fails_its_roll_and_not_the_square_of_that` and the Wrack test in `battle/tests.rs`).

## 44. Merging: a unit sinks into the ground and comes up a turn later (task 602)

In the original the Merging ability is a teleport that the great wyrm alone has (a move to any free
square for one move), and the item power Merging, which would give it to a hero, does nothing
(`reference/wiki/Merging (Item Power)`): it needs 22 books, so nobody can craft it, and the two items
that carry it cannot turn up. The rules we use instead (asked for by the user, 14 November 2026):

- A unit with Merging that has half a move left may **merge**: it leaves the field. Nothing can
  attack, see or spell it while it is under the ground, and its square is free.
- At the start of its side's **next** turn its controller may place it on **any free square** of the
  field. That costs no moves, and the unit has its whole turn (it may attack at once). It is not
  forced to come up.
- A unit that came up **cannot merge again on that turn**, so it is open to attack after it
  appears: a strong defence, not a safe one.
- If the battle is lost while a unit is under the ground, it **flees with certainty**: it is not
  killed or left behind, and the flight costs it nothing (an ordinary flight loses half the units
  and a quarter of the heroes). If the battle is won, it comes up again.
- A side whose units are all under the ground has lost the battle.

The item power is **craftable**: it needs 6 books of Nature and costs 1500 (the original's 22 books and 300), in line with the other powerful abilities (Regeneration 1500 and 6 books, Phantasmal 1500 and 6, Haste 2000 and 7), so it is made with Create Artifact.

Walking is the same as for any unit: the great wyrm no longer jumps to any square for a move. Teleporting
units (unicorns, djinn) do as before. The Item of Merging now gives its carrier the ability, so the
two prefab items with it work, and as books play no part in finds (section 10) they can be found.
The computer wizard merges a unit that is hurt (under half its hit points) with an enemy near, and
brings it up beside the enemy it would hurt most, or, if it is still hurt, as far from the enemy as it
can. The human's screen for it is task 603.

## 45. A unit with no hit points left is dead, whatever took them (1.50 note 138)

In the original a spell that gives hit points (Lionheart, Charm of Life) can end while the unit has
taken more damage than it can stand without it, and the unit stays alive at zero hit points or less;
the 1.50 patch only stops the crash by setting such a unit to one hit point when it enters a battle.
Here the damage a unit has taken stays when its maximum falls, and a unit left with zero or less is
dead and removed: in a battle at once (`Battle::rebuild_unit`, which a dispel calls, and
a dispel that kills a unit reports `UnitDied`), overland after every command
(`World::remove_units_without_hit_points`, reported as a `UnitLost` with the cause `Wounds`).
The figures of a unit only show its hit points, so the whole unit dies, not a figure. Entering a
battle still clamps to one hit point (`battle_unit_from`) as a last guard; no unit should reach it.

The end of a battle is the same: the hit points a spell cast in the battle gave (Lionheart) go with
the battle, the damage taken stays, and a unit that was standing on them is dead (the write-back in
`battle/world.rs` leaves it with none and the sweep removes it, as `UnitLost` with the cause `Wounds`).
The 1.50 patch would leave it on one hit point. The extra hit points of life steal were never the
unit's, so they do not count for or against it.

One exception: Lycanthropy. It does not end an effect, it replaces a unit with Werewolves that keep
its wounds, so a body too small for them is left on its last hit point (`spell/wizard.rs`, test
`lycanthropy_leaves_a_werewolf_that_cannot_take_the_wounds_on_its_last_hit_point`).

## 46. A finished road reaches the towns beside it

In the original a town has a road under it only if the world generator gave it one (`Generate_Roads`, setting `roads_at_start`), so engineers who build a road up to a town beside it leave the town unconnected until they also build on the town's own square (a road halves a step only between two road squares, and the trade bonus needs a road under the town). Ours: when engineers finish a road on a square, every town beside it (any owner, diagonals too) that has no road under it gets one, whatever the setting says (`map/road.rs` `road_under_towns_beside`, test `a_finished_road_makes_a_road_under_the_town_beside_it`). A road that was already there when the work reached the square does not do it.

- **Battle casting pays the exact price in mana (1.50 note 720).** The distance multiplier (x0.5 to x3) makes half-point prices; the original rounds them down, and its affordability check disagrees with its payment. Here the battle reserve and the price are `HalfInt`, a 5-point spell at x1.5 costs 7.5 mana, and a reserve that holds that casts it. Spells at x0.5, x1.5 and x2.5 cost up to half a mana more than in the original.

## 47. Independent cities: the races go to the land that suits them

The original rolls a race for each independent city on the square it has just chosen: High Men have two of the nine slots and the second is High Elves where the land is forest; then three times in four the roll is replaced by a favourite race of the continent, so a continent's cities are mostly one people (`Generate_Neutral_Cities`).

Ours (`f4x-newgame/src/neutral.rs`, 15 November 2026) works in four steps: the squares of a plane are chosen first; each rolls a race from the plane's races, one slot each; each race with a `home_terrain` in `races.ron` takes the free square with the most of that terrain among the 21 round it, in the order the races were rolled; the cities are founded last, so their size, buildings and garrison suit the land. The favourite race of a continent is gone. The favoured terrains: Barbarian tundra; Nomad desert; High Men, Orc and Gnoll grassland; High Elf and Dark Elf forest; Halfling and Klackon hills; Lizardman, Troll swamp; Dwarf mountains; Draconian desert; Beastmen hills (each Myrror race has a terrain of its own). A race whose terrain is nowhere left takes what remains. The neutral cities keep out of the four polar rows, so tundra is seldom near one and the Barbarians often take what is left.

The computer wizards' races above Normal difficulty follow the setting `limit_ai_races`: on in v1.31, as in the original, off in v1.6 and the MK mod.

The setting `mix_neutral_races` (off by default) rolls the independent cities' races among all 14 races on both planes, by `neutral_weight` in `races.ron`: ten in all for each race and seventy on each plane. Arcanus, Myrror: High Men, High Elf, Halfling 8, 2; Barbarian 7, 3; Gnoll, Lizardman, Nomad, Orc 6, 4; Klackon 5, 5; Dwarf 4, 6; Beastmen, Troll 2, 8; Dark Elf, Draconian 1, 9. With it off each plane rolls among its own races, all equally likely, as before.

## 48. The damage types and immunities follow the logic the names promise (task 708)

The original's immunities work from a few special cases in the code (`Battle_Unit_Attack_Immunities`, `Battle_Unit_Defense_Special`) and are patchy: which immunity stops which attack depends on which ability happens to set which flag, not on what the attack is. Some of the results look wrong to a player who reads the names (a fire attack that fire immunity does nothing against), even where nobody reported them as bugs. This game does not copy those interactions. An attack is made of damage types (`abilities.ron` `attack`, `f4x-def/src/rules/damage_type.rs`), a unit's abilities give it defence rules against types (`abilities.ron` `defence`), and an immunity stops an attack made of its type. Where that differs from 1.50 the game follows the expected logic and not the original.

Changed so far:

- **A unit's Fireball and Ice Bolt are fire and cold.** In the original, fire immunity stops fire breath only, and cold immunity stops nothing a unit does: the Fireball and Ice Bolt attacks of units (magicians, warlocks, efreet, wind mages, djinn and others) are plain magical shots, stopped by magic immunity alone. Here the unit Fireball is fire, chaos and magic, and the unit Ice Bolt cold, nature and magic, so fire immunity stops the one and cold immunity the other, as they already stop the spells of those names.
- **Flame Blade and the Flaming power deal fire damage.** In the original their bonus is plain extra attack strength, so a fire-immune target takes the whole blow. Here the dice they add are fire dice: a modifier of `Melee` or `Ranged` carries damage types (`types: [Fire]` on the Flame Blade effects in `spells.ron`, `bonus_types` on the Flaming power in `item_powers.ron`), and the dice stay a part of the stat: a defender immune to fire loses them and takes only the rest of the blow. The weapon stays magical, so it still overcomes weapon immunity, and a fire-immune unit is not made weak to anything else.
- **An immunity means no damage, whatever the delivery and whatever else is true of the attack.** The original makes an immune unit's defence 50 (so a thousand dice of blocks), only against attacks that are not melee, lets a defence floor (weapon immunity) overrule it, and lets an attacker that ignores defence (doom damage, a sleeping target) hit through it. Here an immunity to any type of the attack (`Immune` in `defence`, `damage_type.rs`) drops the attack outright: melee is not an exception, a floor does not beat it (a unit with weapon and missile immunity takes nothing from a normal arrow, where the original gave it defence 10), and doom damage or Black Sleep do not bring the damage back (provisional: the original lets Black Sleep override immunities, see task 714). The `immune_defense` setting of 50 is gone.
- **Delivery is a damage type.** Every attack carries `Melee` or `Ranged` with the rest of its types, and a defence rule matches on any of some types and all of others (`against`, `with`), so no rule asks how the attack was delivered in code. A Large Shield is `DefenceBonus(2)` with `Ranged`; Elemental Armor, Resist Elements and Bless are bonuses against their realms; Righteousness is immunity and +30 resistance against chaos and death (`defence` on the spells in `spells.ron`, no longer the `unit_effect` hook). The original restricts Elemental Armor and Resist Elements to ranged attacks and Righteousness to ranged chaos and death; here they work against the realm however it arrives (a melee blow has no realm, so only typed melee parts, such as a Flame Blade's, are touched).
- **Missile immunity stops every missile.** The original stops arrows and sling stones, not boulders (Rock Throwing) or thrown weapons. Here all four are `Missile` (and `Weapon`, unless the weapon is magical), and the immunity stops them, magical or not.
- **The unit Death Bolt is a death-realm attack.** The original files it with the chaos bolts, so Elemental Armor and Resist Elements help against it and a Death spell's realm does not. Here it is `[Magic, DeathRealm]`. The Drow bolt stays chaos realm, as in the original. The multiple gaze of the Chaos Spawn stays chaos realm until it is rewritten (task 715); the stoning gaze (nature) and death gaze (death) are as in the original.
- **A unit with several ranged abilities is stopped by the immunities of all of them.** The original took the first of a fixed order.

- **Doom damage is a damage type, and Black Sleep a rule on it (tasks 714, 715).** `Doom` is a damage type; all its dice hit and no defence is rolled. Black Sleep (`BecomesDoom` in `spells.ron`) turns a sleeper's melee and ranged conventional damage into doom damage, as the wiki says: a sleeper's reductive immunities and bonuses (missile, fire, weapon immunity, Bless, Resist Elements) stop helping; only the nullifying ones (Magic Immunity, Righteousness) still stop it. Touches, gazes and poison are not converted. The Chaos Spawn has three gazes as three abilities (Doom Gaze 46, Death Gaze 15, Stoning Gaze 64), and the special case for a "multiple gaze" is gone. The hidden one-die attack of the Night Stalker, Basilisk and Gorgon keeps its Magic and realm types (the wiki: Bless and Resist Elements help against it, magic immunity stops it).
- **Magic immunity exceptions are a setting (task 711).** On in v1.31, off in v1.6 and the MK mod. Off: magic immunity stops every spell that harms units and every attack of the magic type. The setting "1.3 Magic Immunity exceptions" brings back the original's list: True Light, Prayer, High Prayer, Cracks Call, Earth to Mud, Entangle, Web, Blur, Warp Reality, Warp Wood, Black Prayer and Darkness; illusion; the Chaos item power; the Doom Gaze (`magic_immunity_exception` in the content). Prayer, High Prayer and Earth to Mud have no effect on a unit's damage in our model, so their flag changes nothing yet.
- **Immunities work like hexproof: enemy spells fail, your own beneficial spells land.** Decision of the project owner, 19 November 2026. A friendly spell is never stopped by an immunity of its target, so Black Channels works on a friendly unit that is already undead, has death immunity or is a fantastic creature such as the Night Stalker. The original refuses Black Channels on fantastic units that are not undead (`OverSpel.c`), and the wiki says it does not work for the Night Stalker; here it does. See also the immunity entries around this one (tasks 711, 712, 713).
- **A gaze works at attack strength zero (Unofficial Patch 1.50, notes 153 and 154).** The wiki describes the original, where a Night Stalker, Basilisk or Gorgon whose hidden one-die attack strength is brought to 0 (Black Prayer, Mind Storm, True Light) loses its gaze entirely, because the kill checks only run together with the conventional damage. We implement the patch: the kill checks of a Death or Stoning Gaze happen whatever the strength is (`thrown_combatant`, `process_attack`; test `a_gaze_works_when_the_attack_strength_is_down_to_zero`).
- **Death immunity exceptions are a setting (task 713).** In the original, death immunity stops Weakness, Black Sleep, Possession, Wrack and Death Spell, and stops Animate Dead and the raising of the dead, but not Black Prayer, Life Drain, Word of Death and Terror in battle, nor Death Wish and Black Wind overland (the wiki's Death Immunity page, checked against ReMoM: `Apply_Life_Drain`, `Cast_Death_Wish` and `Apply_Black_Wind` roll a plain resistance check, Terror and Black Prayer have no test, Wrack and Death Spell skip the immune). Here every spell of the Death realm that harms units is of the death type (`harm_types: [Death]`, or `types: [Death]` on a curse or a Slay in `spells.ron`), and a unit with a defence rule against death is not harmed by it; raising the dead is refused too. The six spells above (`death_immunity_exception: true` in `spells.ron`) ignore the immunity only with the rule setting **1.3 Death Immunity exceptions** (`rules.death_immunity_exceptions`, on in v1.31, off in v1.6 and the MK mod). Life Drain's body-realm check is gone, since every creature of the Death realm carries the immunity. Heal and Dispel Evil still read the creature's realm, not its immunity; that is a different rule (a Death creature cannot be healed).

- **Magic immunity (task 711), decided on 19 November 2026 and kept as the original has it.** It means no damage from spells and from magical ranged attacks (bolts, breath, gazes, Fireball, the Vortex, Wall of Fire, Call Lightning), where the original raises Defence to 50 against them: flat immunity is the rule here, so no freak hit gets through. +30 resistance against the curses and Slay spells that do no damage. Every melee touch (dispel evil, stoning, death, life steal, destruction, power drain, create undead) is switched off, as in the original and on the wiki; thrown attacks, the poison touch and doom damage are not. Harmless magic lands as on any unit: friendly spells, and the battlefield enchantments that work through the battlefield (Black Prayer, Warp Reality, Entangle and the like). Tests: `ability_tests.rs` (touches, poison, thrown), `tests.rs` (vortex, enchantments, friendly spells).

- **Which spells illusion immunity refuses is a setting (task 712).** The original refuses every Sorcery curse; here four spells name the illusion type in `spells.ron` (Confusion, Vertigo, Mind Storm, Creature Binding), and the rule setting **Illusion Immunity protects from sorcery battle spells** (`rules.illusion_immunity_protects`, on) switches all four. Off, the spells affect an illusion-immune unit; the immunity still sees through illusion attacks.

Open and decided later: doom damage and Black Sleep (task 714) and which spells are illusions (task 712). Decided and still to come (task 708): magic immunity is defined as no damage from spells and from magical ranged attacks, plus 30 to the resistance against the enemy's spells (the edge cases are refined later); a magical weapon overcomes weapon immunity without being weak to magic immunity; the damage of a unit is kept in parts by source, so Holy Weapon and Eldritch Weapon follow the same way (Flame Blade and Flaming already do).

## Battle moves and Wind Mastery

A unit's battle allowance is its overland allowance with the same parts as `Battle_Unit_Moves2` in ReMoM `Combat.c`: the Flight spell's floor (3 moves), the floor of Chaos Channels wings (`wings_moves`), Endurance (+1) and Haste (x2) all work the same way. One difference: the original applies the Wind Mastery factor of a ship in combat before those floors and bonuses (the source marks it an original bug, and overland it comes last); ours applies it last, in `unit_max_moves`, in combat and overland alike.

## Confusion: when the enemy commands a lent unit

In the original a confused unit that rolls "controlled by the enemy" is handed to the enemy at the start of its owner's own turn (`Combat.c`, the confusion roll at the turn start, which swaps `controller_idx`). The enemy commands it during that turn, after its own units have moved, and the owner's other units may strike it back in the same turn. Ours hands it over at the start of the enemy's next turn (`side_turn_effects`): the unit loses its own turn, then acts for the enemy in theirs and goes home as the next turn begins. So the owner's units get no chance to hit it before it acts. The chances (a quarter each), the loss of a side whose every unit is lent at once and the other outcomes are as in the original. Task: none yet.

## 49. A battlefield bonus goes the moment its source is gone (task 753)

In the original the Holy Bonus, Resistance to All and the leaders' bonus (Leadership, Prayermaster) are worked out only at the start of each side's turn and when a creature is summoned, so a bearer that falls keeps giving its bonus to its side until the next turn. We count that as a bug (project owner, 21 November 2026): a unit's numbers are a function of the battle as it stands, worked out when they are asked for (`Battle::now`, `Battle::field_bonus_for`, `UnitNow`). The bonus goes the moment its bearer dies, comes the moment a bearer is summoned, and a field taken down or dispelled takes its numbers with it, with nothing stored on the unit to revert. `docs/combat.md` (battlefield enchantments).

## 50. Cavalry and halberdiers by type (tasks 728, 1009)

The shipped unit rows (`units.ron`, taken from the original's table) give First Strike to every cavalry unit but the orc cavalry, and Negate First Strike to the halberdiers of the gnolls, lizardmen and trolls only: the beastmen, draconian, dwarven, high elf, Klackon and orc halberdiers lack it. We have not checked the wiki's unit pages or ReMoM's unit table for whether that is the original's intent or a slip of the table, so the rows stay as they are. Until task 1009 a setting (`cavalry_halberdier_abilities`, off by default) gave the missing abilities; it is now the mod `mods/cavalry_halberdier_abilities` (`docs/modding.md`, "The mods the game ships"), a patch that adds First Strike to the orc cavalry and Negate First Strike to the seven halberdiers that lack it. It adds the ability and never removes one. The estimate (`unit_estimate.ron`) rates the units with the abilities their rows have, so a game with the mod rates them with it.

## 51. A wizard of diplomacy system B makes peace by one score (tasks 761, 762)

The original's AI ends a war in three places with three formulas (its peace patience against a roll, the peace
patience against `30 + Random(100)` towards the human, and a loss test of this game's own `statecraft`). A wizard of
**system B** (the only one since task 779, `ai-diplomacy-b.md`) has one score for offering and accepting peace, for the AI
wizards among themselves and for the peace the human offers it or asks of it: the weariness of the war (what the
battles and cities it was told of moved it by, and the turns since the last clash), the gap in strength, fear,
friendship, the strategic value and its temper. A human who offers peace to a wizard of B is answered by the score, not
by the original's patience and a roll, and the wizard offers the human peace by it, with a cool-down, not one turn in
eight. System A, the original's way and our first design, was removed on 23 November 2026 (task 779): B decides every answer and every offer, with no dice (`diplo_b_talk.rs`).

## 52. The AI's table of relations has no dice (task 780)

The original rolls inside `Change_Relations` and its callers (`Random(3)` for a pact's growth, `Random(20)` for a broken oath, `Random(25)` for a war, `Random(10)` for a refused demand, `Random(8)+Random(8)` for a gift of a spell, and so on). The AI of this game keeps its own opinion of each player (`f4x-ai/src/opinion.rs`) and uses the average of each roll, rounded: a war sets the feeling to -87, a broken oath takes 10, a refused demand 6, a threat 7, a gift of a spell `base * 7 / 10` and a regard of 5. The same events always give the same opinion. The per-turn rules (task 783) do the same: a pact's growth is one point a turn and an alliance's one and three quarters (the original's averages, `pact_growth` and `alliance_growth`; smaller as the feeling rises), those, an army or empire too large and trespass without a treaty are parts of a point added up from turn to turn, the drift back to the start is the average of its roll.

## 53. Trespass warnings, counter-offers and the call to arms

- **Warnings.** The original warns and breaks treaties for its computer wizards only (`DIPL_GetOffMyLawn`). **Ours:**
  every player with a wizard pact, human or computer, is told of a partner's units near its cities, turn by turn,
  and at the last warning chooses itself: break the treaty, declare war, or overlook it. Settlers and engineers do
  not count (`diplomacy.md` section 6).
- **Allies.** The original holds trespassing against allies too; its 1.50 patch does not. **Ours:** it does not,
  unless the setting `allied_trespass_penalty` is on (on in v1.31, off in v1.6 and the MK mod).
- **Call to arms.** An ally asked into a war joins it, ends the alliance by refusing, or first names a price, once; a
  price not paid leaves joining and refusing. The caller thinks a little less of an ally that names one. The original
  has no price (`diplomacy.md` section 6).
- **Counter-offers.** The original's are not written (`IDK_Npc_Counteroffer`). **Ours:** a pact, an alliance or a
  peace may be answered with a price, and haggled over as a trade is.
- **One diplomacy.** The computer player approaches, answers and warns another computer player as it does the human;
  only where the question goes differs.

## 54. Expanded diplomacy options

The original offers no exchange of maps, no trade pact and no research pact. **Ours**, under the setting
`expanded_diplomacy` (off under v1.31, on under v1.6 and the MK mod): partners of a wizard pact or an alliance may swap
what they have explored, agree a trade pact (a neutral race too), which raises the trade with the partner's connected
towns and the most a town earns from trade, and agree a research pact, which gives both a share of their combined
research, more for shared spell books (`diplomacy.md`, "Expanded diplomacy options").

## 55. Build queues and surplus production

The original's cities build one item, and what is made above its cost is lost (`NEXTTURN.c`, "surplus
production units will be lost"). **Ours** (task 573) gives every city a build queue (`design.md`, "Build
queue"), and under the setting `keep_surplus_production` (off under v1.31, on under v1.6 and the MK mod)
what is above a finished item's cost goes to the next one. As in the original, changing the item keeps the
production gathered.

## 56. Change Terrain on rivers and movement costs

The original refuses Change Terrain on a river square (a river is a terrain of its own there).
**Ours allows it** (decided by the user, 29 November 2026: the refusal counts as a bug): a river is
a layer over the terrain, so the ground under it changes and the river stays. The original also
keeps a changed square's old movement cost (a bug the wiki describes); ours reads the cost from the
new terrain. As in the original, a mineral or a site on the square stays, whatever the new terrain,
and a volcano becomes mountains.

## 57. The Miners' Guild's land

The original's Miners' Guild needs a hills square in the city's area and nothing else counts
(`BUILDDAT.LBX`: `btp_BREQ_Hill`; ReMoM `Building_Terrain_Type_Prerequisite`). **Ours follows the
wiki** (decided by the user, 4 December 2026): hills, mountains (a volcano included) or a chaos
node (`terrain` in `buildings.ron`). The Sawmill is as in the original: forest or a nature node.

## 58. Caster of Magic: what the mod leaves as ours

The mod (`mods/caster_of_magic`) follows Caster of Magic's spell help except here:

- **Aura of Majesty and Altar of Peace** shift and read a relation score in Caster of Magic. Core keeps treaties and no
  score (and never changes diplomacy by itself), so Aura of Majesty is only what the AI makes of it, and Altar of
  Peace's research goes by treaties.
- **Fairy Ring**: `WIZARDS.EXE` rolls for a computer wizard with its casting skill scaled down by the difficulty
  and five rolls more; ours rolls the same for every wizard (`design.md` section 8).
- **Famous and heroes**: Caster of Magic keeps a pool of heroes for each wizard; our heroes are one set that all
  wizards hire from, so the levels a Famous wizard's waiting heroes gain (`hero_growth`) count only when that wizard
  brings the hero in.
- **Runemaster's books**: the program also lets one spell that is not a global enchantment (number 76) through its
  draw as if it were one; ours does not.
- **Phantom Beast** still needs a square it can stand on, so at sea it comes on a deck or not at all.

## 59. The community patch's difficulty levels (task 1083)

Read from `MAGIC.EXE` and `WIZARDS.EXE` of the 1.6 folder against the Official Release's (`scripts/exe_routines.py list|diff
--other cp`, `--prog MAGIC.EXE` for the other program). The patch has five levels, Easy, Normal, Hard, Extreme and
Impossible: Intro is gone and Extreme is new. The files of `Patches.zip` (1.40 to 1.52) describe how it got there but
are not the program (1.6 changed more: the table below differs from `IW005`); the program wins.

- **What the patch shifted so that a level keeps its own behaviour** (the code reads the index plus one, or its
  thresholds moved down one): the monsters' clock (`50 - 5 * (index + 1)` and a roll of 1 to index + 2), the raiders'
  clock and party (`(index + 1) / 6` of the troops), the computer wizards' picks (13 on Hard, 15 above), erasure
  dice (the block of the original's Normal, Hard and Impossible, Extreme getting Impossible's), consolidation and the
  Myrran rule (from Hard), the safe flee (Easy only). The mod gives each level the `rank` the original's formulas
  read, so Easy is rank 1 and Impossible rank 5, as in the base's list.
- **What it left by index** (the code is the original's, so Easy takes what Intro had): the score (50, 75, 100, 200, 300
  percent, a switch in `End_Of_Game_Score_Draw`'s neighbour), the event pressure (50, 66, 75, 80, 100) and the human's
  starting gold (125 down to 25).
- **The AI table** (`WIZARDS.EXE` file offset 0x2b48a, eight words a level: growth, outpost growth, production, gold,
  mana, research, food, maintenance) is the patch's own: Easy 100, 100, 100, 100, 125, 100, 100, 75; Normal 125, 125,
  125, 140, 150, 100, 100, 60; Hard 150, 150, 150, 180, 200, 110, 100, 50; Extreme 200, 200, 200, 225, 250, 130, 100, 40;
  Impossible 250, 250, 275, 320, 320, 150, 100, 30. The computer's units cost the full upkeep (`IW075`).
- **Not copied**: the new turn ramp of the raiders (a party under turn 80 is cut by the turn over 80, halved under turn
  200 on Myrror), the flag that adds two to the party and sets the clock to 12, the monsters starting at turn 40 under
  a condition that is not clear, the lair routines of `MAGIC.EXE` overlay 51 (rewritten; task 1136), and the land sizes
  and magic strengths (Tiny to Huge, 0.5x to 2.5x; task 1137).
