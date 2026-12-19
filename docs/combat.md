# Combat

Code: `crates/f4x-core/src/battle/` (`mod.rs` the battle, `attack.rs` the dice, `map.rs` the
grid, `game.rs` the link to the overland game). Original rules were taken from the help text
and the reverse-engineered code (`Battle_Unit_Process_Attack`, `Battle_Unit_Attack_Target` in
ReMoM's `Combat.c`).

## 1. The model (task 33)

A **battle is a separate record**, not part of the overland `hecs` world. `Battle` holds the
two players, a `BattleMap`, a list of `BattleUnit`s, the turn, whose side is active, and its
own seeded random generator. A `BattleUnit` is a *copy* of an overland unit with every
modifier already applied (melee, ranged, defence, resistance, hit points per figure, figures
alive, damage on the front figure, moves, ammunition, flags for flying, first strike, long
range, the ranged attack kind), so combat needs no access to the world and can be tested, replayed or driven by
an AI alone.

`World` links it in (`battle/world.rs`):
- `Command::BeginBattle { attackers, defenders }` copies two stacks into a battle
  (`World::start_battle`): wounded units start wounded (`Hurt` becomes figures and front damage),
  the defenders' square gives the terrain, the sides are deployed on opposite edges.
- `Command::Battle(BattleCommand)` carries out an order and returns `Event::Battle(..)` events.
- When a side has no active unit left the results are written back (`finish_battle`): dead
  units are despawned, survivors keep their wounds as `Hurt`, `Event::BattleEnded` names the
  winner. The overland `AttackRequested` event is what a client or AI turns into
  `BeginBattle`.
- A battle in progress **is saved**, with the world it is fought in: `Snapshot.battle` holds the
  `Battle` (units, map, fields, casters, the random stream as seed and draws) and the creation
  numbers of the overland units, items and lair it refers to (`battle/save.rs`). A save outside a
  battle holds no battle. Spells in a saved battle are written by id, not by number; a load
  refuses a battle that disagrees with its world (a unit gone, a unit of the wrong owner).

Not yet written back (task 42): experience, fleeing losses, loot, fame, summoned units
vanishing, moving the winner onto the square.

## 2. Attack resolution (task 34)

Everything is in `attack.rs` as pure functions over numbers and a random generator.

**The numbers are content.** The text here states them as shipped; the game reads them from
`crates/f4x-def/content/battle.ron` (dice, to-hit changes, weapon metals, Lucky, field spells,
touches, the battle spells, vortices, fleeing), from `abilities.ron` and `spells.ron` (what an
ability or a spell does, such as magic immunity's resistance) and from `rules.ron` (Wind Mastery,
Charm of Life, Crusade, Evil Omens, fame). What it costs to cross the squares of the field is
`movement` of `battle.ron`.

- **A die** has a hundred sides (percent). It hits on 71 to 100 (30 percent); each plus to hit lowers the
  number needed by ten sides (`plus_sides`, +10 percent), a 100 always hits (so at least 1 percent). Finer bonuses (Warlord's
  percents: Chosen, Goblin Horde, Night Vision) are counted in sides (`FieldBonus.hit_sides`, `block_sides`), so 3% is 3 sides. The sides and
  the number needed are `combat_die` of `battle.ron`, which the battle and the battle AI both
  read.
- **An attacking figure** rolls its strength (melee, ranged or thrown) in dice. The defender
  then rolls its **defence** in dice, blocking on the same terms, and only the hits left
  over do damage.
- **Damage lands on the front figure first.** A figure that dies hands the rest of the
  damage on to the next, which makes a **fresh defence roll** against it. Figures are
  `hits` hit points each; the front figure's damage is carried between attacks.
- **Melee exchange order** (`melee_exchange`): the attacker's thrown or breath attack with
  all its figures; then, if it has first strike (and the defender no negate first strike),
  its blows; then the defender hits back with the figures it still has; then an attacker
  without first strike swings with the figures it still has.
- **Ranged attacks** draw no reply. Arrows, slings and boulders take -1 to hit for every
  three squares of distance (at most -1 with long range) and use one ammunition; spell shots
  take no distance penalty. A shot costs ten moves, or all that is left (see "Attacks cost moves" below).
- A walking unit's melee against a **flying** unit follows the setting `rules.melee_vs_fliers`:
  `zero` (the default, the original: nothing), `half` (half strength, rounded up) or `full`. The
  flier still hits back at full strength; thrown and breath attacks are unchanged. Divergence 26.
- **Doom damage** (the `Doom` damage type: Doom Bolt, the Chaos power, the Doom Gaze, and what Black Sleep turns a sleeper's melee and ranged damage into) skips both the to-hit and the defence rolls: all dice hit. It is stopped only by an immunity to what else it is made of (magic immunity for a spell).

Ability rules (task 37): **large shield** adds 2 to the defence against anything but a melee blow
(arrows, thrown weapons, breath, spell shots and damage spells; before armour piercing halves it).
**Lucky** adds 1 to hit, to block and to resistance in battle. **Regeneration** (the ability, or
the Regeneration spell, which grants it) heals one hit as the unit's side's turn begins, heals the
unit fully after the fight and brings back a slain one (not drained or destroyed) if its side won.

**Spell shots** (task 38): ammunition is taken from the unit definition for each battle, so the
quiver is full again after every fight. A spell caster (`spellcaster` 20 mana, `spellcaster_major`
40) with a magical ranged attack shoots with its mana instead, 3 a shot (`BattleUnit::mana`,
`shoots_with_mana`; shots = mana / 3). Mana Leak takes 5 mana from each unit and one shot from a
unit with spell shots but no mana. Heroes' mana waits for task 51.

Not yet: fear.

### After the battle (task 42, `battle/spoils.rs`)

Each of the winner's surviving normal units and heroes gains 2 xp for every enemy unit that died
(summoned ones too; fled ones give nothing), up to the last level experience gives. The winner
gains 1 fame for four or more kills and 1 for a very rare foe (a dead fantastic unit, summoned or
built, that costs 600 or more); the loser loses the same two points for the same dead units, and
`(level + 1) / 2` fame for each hero it lost (half the level counted from 1, rounded down: a
Myrmidon or Captain 1, a Commander or Champion 2). These are the rules of the Master of Magic wiki's
article on Fame (`reference/wiki/Fame ... .html`, 7 November 2026); the original's extra point for a human
loser above 20 fame is gone. A neutral race player earns no fame of its own: it counts as the average of the living wizards' (`Units::fame`), so its offers keep pace with the game. The fallen heroes' items are loot in the original (task 221).

### 2.1 Immunities and resistance (task 35)

`battle/immunity.rs` holds the rules as pure functions; the dice code asks it for the defence
to roll against each attack (`attack::process_attack`).

- **An attack has a nature** (`AttackNature`): the immunities that stop it, and its realm if it
  is magical. Melee blows, arrows and slings, boulders and thrown weapons are *normal weapons*
  unless the attacker's weapon is magical. Arrows and slings are also *missiles*, fire breath
  is *fire*, every spell shot (fireball, lightning, ice, nature, sorcery, death, drow, sprite,
  shaman bolts) is *magic* with its realm, lightning breath has a realm but no immunity, and
  the `illusion_attack` ability makes any of a unit's attacks an *illusion*.
- **A unit's immunities** are its abilities `weapon_immunity`, `magic_immunity`,
  `missile_immunity`, `fire_immunity`, `cold_immunity`, `poison_immunity`, `stoning_immunity`,
  `death_immunity` and `illusion_immunity` (`Immunities::of`). Lasting spells can grant them:
  a passive `GrantAbility` effect on a spell is read by `World::unit_abilities` (Magic Immunity
  grants `magic_immunity`, Guardian Wind `missile_immunity`).
- **The defence rolled** (`effective_defense`, the original's `Battle_Unit_Defense_Special`):
  1. An illusion rolls no defence at all (0) unless the defender has illusion immunity.
  2. Against anything but melee, an immunity in common with the attack makes the defence 50.
  3. Weapon immunity against a normal weapon (melee, arrow, boulder or thrown) makes the
     defence at least 10, and this *replaces* the stop in step 2: a unit with both weapon and
     missile immunity gets 10, not 50, against normal arrows (the original's order, kept).
  4. Magic immunity makes the defence 50 against any non-melee attack that has a realm (spell
     shots and breath).
- **Magical weapons** (`World::unit_has_magical_weapon`) ignore weapon immunity: heroes,
  fantastic and summoned creatures, and units with the `magical_weapon` ability (Flame Blade
  and Holy Weapon grant it) and units trained with magic, mithril or adamantium weapons (task 18).
  The original also uses a Chaos or Black Channels race change and Eldritch Weapon.
- **One fix from ReMoM's `OGBUG` notes is used:** thrown normal weapons *are* stopped by weapon
  immunity (the original's test for them can never match). Cold immunity is not set by any unit
  attack in the original, only by the Ice Bolt and Ice Storm spell data, so a unit's ice bolt is
  stopped by magic immunity alone.
- **Spells** (`Effect::Damage`): the spell's data lists who it cannot hurt (`immune`, read from
  the spell table's immunity byte: Fire Bolt stops fire and magic immunity, Ice Bolt cold and
  magic, Psionic Blast illusion and magic, Life Drain magic and death immunity), and Righteousness
  makes a unit proof against chaos and death spells outright (`EffectHost::protected_from`).
  In a battle the damage is dice against the defence (section 8); overland it is still the
  spell's flat amount.
- **Resistance** (`effective_resistance`, `resistance_failure`): a ten-sided die rolling above
  the resistance fails, by the amount it beats it. A spell's `resist_modifier` (negative for a
  spell that is hard to resist) is added first. Magic immunity adds 30 against any realm;
  Righteousness +30 and Bless +3 against chaos and death; Elemental Armor +10, or else Resist
  Elements +3, against chaos and nature; Resist Magic +5 against any realm. They are read from
  the unit's lasting spells by name (`World::unit_resistance_against`), so Resist Elements and
  Resist Magic have no flat resistance modifier any more.
- **Spells read by name** (Resist Elements, Elemental Armor, Resist Magic, Spell Lock, Bless, Heroism,
  Righteousness) have no rules of their own; cast in a battle, the unit carries them and the checks above find
  them by name. Heroism also raises the unit to the level it gives (`heroism_modifiers`).
- **Not here:** the defence bonuses the same enchantments give against ranged magic (Elemental
  Armor +10, Bless +3, Resist Elements +3, task 156), armour piercing and large shield (36, 37),
  gazes and touches that call a resistance check (36).

- **The audit of 24 October 2026 (task 263).** Sources: the code of ReMoM (`Combat_Effective_Resistance`,
  `Battle_Unit_Attack_Immunities`, `Battle_Unit_Defense_Special`, `Compute_Battle_Unit_Damage_From_Spell`),
  the immunity byte of `SPELLDAT.LBX` for the eleven damage spells (strength, immunities and attributes
  of every one equal `spells.ron`), the help, and the bug lists of the Insecticide and Unofficial Patch 1.50
  pages saved in `reference/wiki/`. The pure cells (defence and resistance by immunity and attack) are tested
  in `battle/immunity/tests.rs`, the rest in `battle/tests.rs`; where the original is a known bug, this is
  what the game does:

  | Known bug of the original | Here |
  |---|---|
  | Thrown normal weapons ignore weapon immunity (ReMoM `OGBUG`) | stopped by it (fixed before) |
  | Ships and catapults ignore weapon immunity (patch 635): they are `Fantastic` in the data, and fantastic creatures have magical weapons | **fixed 24 October 2026**: a `Fantastic` unit that sails or is a wall crusher has no magical weapon (`unit_has_magical_weapon`), so weapon immunity stops its blows and boulders |
  | Wrack skips units with Wraith Form (ReMoM: "BUG: this enchantment should not help here"); Call Lightning does the same (patch IW112) | **fixed**: Wraith Form is no shelter from either; magic immunity still is, through the spell's damage roll |
  | Wraith Form protects against Flame Strike, Death Spell and Holy Word (patch 318) | never was: the spell grants only non-corporeal and weapon immunity |
  | Undead lack cold, poison and illusion immunity (patch 144) | they have them (task 29, `unit/undead.rs`) |
  | Death immunity does not stop Terror (patch 440; the help: it "negates all spells which cause death and fear") | **fixed 24 October 2026**: a unit with death immunity is not frightened (`field.rs`); Terror, Black Prayer, Life Drain, Word of Death, Death Wish and Black Wind follow the rule setting `death_immunity_exceptions` (off: stopped; on, as in v1.31: the original's gap), `docs/divergences.md` 48 |
  | Wall of Darkness is no hindrance to a shooter that sees through illusions (patch 470) | it is none (task 25) |
  | Righteousness does not work against ranged attacks (patch 694) | it does (the `defence` rules of Righteousness in `spells.ron`: immunity to chaos and death and +30 resistance) |
  | Blur rolls the defender's illusion immunity (patch 156) | the attacker's (task 13's rule, simplified) |
  | Weapon immunity overrides missile immunity (Insecticide IW083) | **kept as the original**: weapon plus missile immunity gives 10 against arrows (tested) |
  | Weapon immunity gives 50 against thrown, boulders and missiles (Insecticide, reverted by patch 637) | 10, the original's |
  | Create undead is stopped by magic immunity and not by death immunity (patch 496, 498) | **kept as the original** (`attack.rs`); the help has no word on it |
  | Entangle holds non-corporeal units (the original; patch 045 removed it, the Community Patch put it back) | not on them (the help says so, `field.rs`) |
  | Merging gives no immunity to Cracks Call (patch IW106 adds it) | **fixed 10 November 2026**: a merging unit passes through the ground and never falls into the fissure (`battle/spell.rs`); a bug fix, no setting |
  | Invulnerability cannot be dispelled in combat (patch 261, 444) | it can, like any other unit spell |

  The help says Magic Immunity raises the defence to 50 against magic *melee* attacks too (topics 468 and
  556); the code (kept) does it for ranged ones only, and our melee blows have no realm.

- **Weapon quality** (task 18, `unit::WeaponQuality`): set where a unit is trained (an alchemists
  guild gives magic weapons, mithril or adamantium in the city's area raises them, the Alchemy
  retort gives at least magic) and copied into `BattleUnit::weapon_quality`. Mithril adds one and
  adamantium two to melee, thrown and missile attacks and to defence (magic adds nothing to
  these); all three add a plus to hit with those attacks and make the weapons magical.

### 2.2 Special attacks (task 36)

`battle/special.rs` and `attack::process_attack`, following the original's
`Battle_Unit_Process_Attack`. The unit's `Stat::Poison` is the strength of its poison touch, and its
`Stat::SpecialLevel` (the original's special attack number, kept positive) is the resistance penalty of
its gaze, touch and life steal (task 1134: the two are separate numbers, as in Warlord's `UNITS.INI`;
the poison is `SpecialAttacks::poison`, `Stat::Poison` needs the Poison Touch ability and the ability
needs the stat, which the loader checks). Every attack of the unit (melee, thrown, ranged) carries its special attacks, as in
the original; a gaze only counts in the thrown and breath step.

Per attack, in order:
1. **Gaze** (stoning or death: the Chaos Spawn has both as separate abilities, next to its Doom Gaze), once, against *each of the target's
   figures*: the figure resists at the gaze's penalty (stoning is nature, death is death) or
   is killed. Stoning immunity, death immunity and magic immunity stop the matching gaze. The
   damage of a multiple gaze's ranged strength ignores defence. A defender with a gaze gazes
   back at the attacker after the attacker's thrown step, with the figures it has left
   (`melee_exchange`).
2. **For each attacking figure**, if the target is not magic immune:
   - *Dispel evil*: against creatures of chaos or death (the unit's realm), resist at -4 (-9
     for the undead) or lose a figure.
   - *Stoning touch* and *death touch*: resist at the penalty or lose a figure (stoning
     immunity, death immunity).
   - *Life steal*: resist at the penalty; every point by which it fails is a point of damage no
     defence blocks, and the attacker heals the same (death immunity stops it).
   - *Destruction*: resist (no penalty) or lose a figure.
3. **The blows**, as before. `doom_damage` makes the attack strength the damage, with no to-hit
   or defence roll (the original halves it when it comes from an item or a spell; nothing
   here is not innate yet).
4. **Poison**: one resistance check per point of strength, each failure a point of damage
   no defence blocks (poison immunity; magic immunity does not stop it).

A failed check "kills a figure" by dealing a whole figure's hit points of damage no defence
blocks, so a figure already hurt dies sooner, and the damage that is left spills on to the next.
Armour piercing halves the defence (`armor_piercing_defense_percent` of `battle.ron`, rounding
down) before the immunity floor of 10 is applied;
lightning breath pierces armour too. Healing (`DefenderState::heal`) mends the front figure,
then brings dead figures back, and nothing over full strength is kept.

Power drain (an item's: the target resists or loses 2 to 20 of its own mana, `Damage::mana_lost`) and
the weaker touches and half doom damage of attacks granted by items and spells (`BattleUnit::granted`:
stoning touch resists with 1 more, death touch with 3 more; life steal has no extra, as in the original and on the wiki) are in (task 157).

Damage is sorted by what dealt it (`Damage::drained` and `gone`, kept per unit in
`BattleUnit::damage_kinds`). A unit that dies mostly of life steal, or of the blows and poison of a
creator of undead (a victim with magic immunity is spared), has fallen `Fate::Drained`: the
winner takes it after the battle as an undead unit, full strength, unless it was a
creature of the Death realm or a hero (`raise_drained`, `battle/world.rs`); this holds for a fight at a lair too. All of them rise, however many units the square then holds (they are forced there, so neither the stack limit nor the battle side stops them). If the guards or monsters win, the drained attackers are raised for the shared neutral owner `unit::NEUTRAL` and stay on the site as permanent neutral units: the guards made for the fight go, those units do not (`finish_site_battle` removes only the fight's guards), and a later stack that walks in meets them as an enemy stack. What a destruction
attack or a severing spell (Disintegrate, Dispel Evil, Petrify and the other slaying spells)
kills is `Fate::Gone`. Animate Dead raises one of the casting wizard's own dead (not a hero,
not summoned in the battle, not gone) on a free square of their half of the field, undead for
good.

## 3. The tactical map and the turn (task 40)

- The grid is **24 by 24** squares, every one enterable (task 735). The original's 21 by 22 cells keep their
  places in the core's frame (`x = 20 - cgx`, `y = cgy`) and generate exactly as before (same draws); the new
  squares are columns 21 to 23 (`cgx` -3 to -1) and rows 22 and 23, filled from a second random stream seeded
  from the original's field (`layout::expand`). Their ground repeats the nearest original cell mirrored outwards.
  Trees and rocks are scaled to the field's area, and `scenery` in `battle.ron` thickens forest trees and
  mountain rocks. The view scrolls (arrow keys, mouse wheel) and turns about the field's middle. A square is open, rough (forest,
  swamp, rubble: two moves to enter), or blocked (trees, rocks: walkers cannot enter). Flying
  units pay one move everywhere. Moves are `HalfInt` amounts (1 move, 1.5, a road half a move) like the overland map; a unit with
  any move left may take a last step that costs more. **A diagonal step costs half a move more**
  than a straight one, for walkers, swimmers, ships and fliers alike (wiki "Movement Type";
  `movement.diagonal_extra`); mud, which takes all the moves left, stays as it is. One search gives both the
  squares a unit may reach and the cost of walking there (the original adds the half move only when
  it plots the path, not when it marks the reachable squares: 1.50 note 445). The setting
  `diagonal_extra_cost` is for the overland map only.
- **Teleporting** units (`teleport`: unicorns, djinn) skip the path
  search: they may go to any free, unblocked square for one move (task 13).
- **Merging** units (great wyrm, and a hero with an Item of Merging) walk like any other unit, and
  may also sink into the ground (`BattleCommand::Merge`, with half a move left): off the field,
  out of every attack and spell, until their side's next turn, when they come up on any free
  square at no cost in moves and with their whole turn (`Surface`). A unit that came up cannot go
  down again that turn. A side with only merged units has lost, and they get away whole
  (`BattleUnit::slipped`: no loss to the flight). A divergence, `divergences.md` section 44.
- Movement is in eight directions, cannot enter an occupied square, and is found with a
  cheapest-path search (`BattleMap::reachable`, `Battle::reachable`).
- The map is generated from the overland terrain of the defenders' square (more rough ground
  in forest and swamp, rocks in mountains); the columns around the deployment edges stay open.
  Attackers stand on the west edge, defenders on the east, in blocks centred on the middle.
- **Turns:** the attacker plays all its units, then the defender; a new turn starts when the
  defender ends its turn. **Attacks cost moves** (ReMoM `Combat.c`, `Battle_Unit_Attack`; wiki "Melee Attack"): a melee attack costs half the unit's move allowance (rounded up to a half; a hasted unit's allowance is doubled), a shot ten moves (all of them for almost every unit; a Hasted or heavily equipped unit may keep some), a spell all the moves left. Sources: ReMoM `Battle_Unit_Attack` (20 half-moves for a shot) and wiki "Ranged Attack". A unit may attack as long as it has any move left, even when less than the blow costs (it then spends what is left), and with none left it cannot attack. So a unit with 2 moves strikes twice, or moves and strikes once, and a unit with a lot of movement strikes more often (`BattleUnit::can_attack`). `Done` ends a unit's turn, `EndTurn` the side's.
- **A side loses when it has no active unit.** `Flee` hands the battle to the other side
  (the losses of fleeing units are task 42). After **100 turns** the defender wins (the original: 50; divergence 29).
- Casting is in section 8; battlefield spells are section 9. City walls and gates are in
  (section 7).

## 4. Orders and events

| Order (`BattleCommand`) | Rule | Refused when |
|---|---|---|
| `Move { unit, to }` | Walk to a square in `Battle::reachable`; costs its path. | no moves left, unreachable |
| `Attack { unit, target }` | Melee exchange with an adjacent enemy (thrown/breath first); ends the unit's moves. | not adjacent, already attacked |
| `Shoot { unit, target }` | Ranged attack at any distance (`Missile` or `Magic` kind), uses one ammunition. | no ranged attack, out of ammunition, already attacked |
| `Cast { spell, aim, mana }` | The wizard casts a spell (section 8). Only through `World::battle_command`: `Battle::apply` needs the rules and refuses. | no wizard, already cast this turn, not known, not a battle spell, not in the game yet, too dear, bad target |
| `Done { unit }` | Gives up the rest of the unit's turn. | not the active side's unit |
| `EndTurn` | Hands play to the other side; the turn number rises when the attacker is up again. | |
| `Flee` | All the side's active units leave; the other side wins. | |

Events: `Moved` (with the path), `Attacked` (damage and kills both ways), `Shot`, `UnitDied`,
`TurnStarted`, `Fled`, `Ended`, and for spells `SpellCast`, `SpellCountered`, `SpellDamaged`,
`SpellImmune`, `SpellHealed`, `SpellEnchanted`, `SpellDispelled`, `Summoned`, `CounterMagicRaised`. `World::battle_command` wraps them as `Event::Battle(..)` and,
when the battle ends, adds `Event::BattleEnded` and the results of `finish_battle`. A unit's
ranged kind comes from its abilities (`ranged_kind_of`): bows, slings and rock throwing are
`Missile`; the bolt attacks are `Magic`; thrown weapons, breaths and gazes are not a shot at all but the
`Thrown` attack (used inside melee, no ammunition, see "The two ranged attacks").

## 5. Battles against sites (task 8)

`Command::EnterSite` copies a lair's guards into neutral units (`NEUTRAL`) on the site's square
and starts a battle against them (`ActiveBattle::site`). When it ends, `finish_site_battle`
removes the neutral survivors, and if the attacker won, clears the lair, gives the treasure
and moves the survivors in (see `docs/lairs.md`). A lost fight leaves the lair as it was.

## 6. The battle screen (task 45)

Code: `crates/f4x-client/src/battle_screen.rs`.

- **Start:** the client turns `AttackRequested` and `SiteEncounter` events of the human player
  into `BeginBattle` / `EnterSite` at once (a confirm box is task 133 and 128). Any time
  `World::in_battle()` is true the screen shows.
- **Projection:** the original's: a cell is 32 by 16 pixels, a step in x moves (+16, +8) and a
  step in y moves (-16, +8) (`Combat_Grid_Screen_Coordinates`). The core's x is the original's
  mirrored (`x = 20 - cgx`), so a square is drawn where the original draws the mirrored one and
  the picture is the original's (the city and the defenders at the upper left). Like the
  original it draws only the band of 200 squares it plays on, scaled to fit the window.
- **The field** (`f4x-battle/src/map/layout.rs`, in the original's frame; tasks 110 and 131) is built from
  the square: terrain set, roads on it and its eight neighbours, the city with its houses and
  walls. Rough ground, dirt, roads, trees and rocks are laid as the original lays them; walking
  costs are grass and dirt 1 move, rough 2, road half a move, plus half a move for each tree or rock on the
  square (to 2); the structure square (an outpost's, a lair's,
  a tower's, a node's, a wizard's fortress) are shut to everyone. The seed comes from the
  square (`x * y * (plane + 5) + 10039`), as in the original, so a fight on one square is
  fought on the same ground.
- **A wizard's fortress** (task 290): the capital's field has the fortress (`cmbtcity` 17) on the
  structure square, which is shut; houses keep off that cell (eleven fill the area from eleven
  citizens, below that as many as the citizens) and the defenders' deployment skips it.
- **The fortress' bolt** (`fields.fortress_lightning` of `battle.ron`, only in the versions that have it, Caster of Magic): at the start of each of the first turns of a fight at the defender's fortress a bolt strikes a random enemy (`Battle::fortress_lightning`); its strength and the number of turns come from the wizard's casting skill, and a computer wizard's bolt is scaled by the game's difficulty.
- **Rivers** (task 255): the original has `Carve_River_Terrain` and never calls it. Ours does: a
  battle on plains with a river on the overland square (and its neighbours deciding which way it
  runs) has a river walked across the field. A river square costs a walker 2 moves and a
  ship 1; a road over it is a bridge (half a move); trees, rocks and the city's ground keep off it. The
  files hold only six of the twelve river pictures (`cmbtcity` 103 to 108; 97 to 102 and all of
  Myrror's `chriver` 0 to 11 are empty, which is why the original never shows one), so both
  planes use those six, which are saved as PNG files in `crates/f4x-client/assets/rivers/`
  (`river_<shape>_<frame>.png`, embedded by `river_art.rs`) and committed, the one piece of the
  original's art in the repository, at the project owner's choice (17 October 2026); Myrror's
  (`river_myrror_<shape>_<frame>.png`) were generated once from them, the blue water repainted in
  the colour of Myrror's ocean (`chriver` 12, purple) and the grassy banks in that of its
  ground, and are kept as files too. Deviations: the first kind of river starts at (6, 15) and the second at
  the band's top edge, because the original's start squares lie outside the playable band (or
  end after one step).
- **Water battles** (tasks 254, 233, 235, 352): a fight on a sea square is all ocean. Walkers cannot
  enter it, ships sail it (1 move a square), swimmers take the cheaper way, fliers cross it.
  **Ships are decks** (our own rule; the original has no such thing: it keeps the land units out
  of a sea fight unless a Floating Island or Wind Walking carries them). Each ship of a side that
  has a deck (`deck` in `units.ron`, width by length: trireme 2 by 7, galley 3 by 8, warship 4 by 9,
  Floating Island 5 by 5) is laid out by `layout::ship_decks` as a deck with pointed ends:
  the first ships of the two sides face each other across one square of water, further ships are
  taken in turn from the two sides and lie as near their side's first ship as they can, with a
  square of water between decks; the others move where that makes room for one more. The field is
  a diamond of about 200 squares, so the decks are far smaller than the 5 by 15 and 10 by 30 first
  asked for, and a large fleet does not fit (any five ships of the shipped sizes do; six may not).
  A ship that finds no room sails as a unit, and the units it carries stand on another deck of
  their side. Everyone who can be in a sea fight is in it: a unit on no deck (a flier, a swimmer, a
  water walker, a ship without a deck) always gets a square, and deploys clear of the ships: not on
  a deck, not in the water at its narrow ends (`hull_cells`) and not beside either, as a hull's
  picture reaches over those squares; beside a ship only when no clear square is left. Only the
  deployment keeps off, a unit may move there in the battle. The ship (and the island, which is a
  ship here) is a fighter that stays at its bow and cannot sail off (the client draws no figure for
  it on its deck, only its owner's base and its health bar); the land units it carries stand on the
  rest of the deck and fight. A walker on a deck may **jump** the single square of water to another
  deck (diagonals too) for two moves, always possible with any move left, as with rough ground
  (`BattleMap::reachable_as`, `movement.jump`). A ship in a city or on land (a fight that is not on
  the sea) sits out unless it has Flight or Wraith Form (1.50 note 458). Land units not aboard a
  ship sit the fight out and go down with their side if it loses (`ActiveBattle::left_out`); Wind
  Walking still carries a stack through the air. The client draws a deck as a hull and planks, the
  Floating Island's as an island (`ship_art.rs`, pictures made by `scripts/make_ship_art.py`; a size
  without pictures is drawn as brown diamonds). Summoning onto the sea is not possible.
  **Who can attack where** (`World::can_attack_onto`): an attack is a move onto the defenders'
  square, as in the original (see ReMoM `Make_Move_Path`, `Army_Movement_Modes`). A sea square
  is attacked only by a stack that can go there as a whole: every unit flies, swims, sails, walks
  on water or is non-corporeal, is carried by a Wind Walker, or is aboard a ship of the stack or
  has a place on one. A land square (a city too) is not attacked by a stack with a ship that
  cannot go ashore (no Flight, Wraith Form or Wind Walker). So land units cannot attack a ship
  from the shore, the passengers of a ship attack at sea only with it and the land only without
  it. Water walkers and non-corporeal units fight on the sea and cross its water in battle as
  swimmers do. The computer player and the monsters pick their attackers with the same check
  (`World::attackers_reaching`).
  **A ship lost** in a fight, or removed or dispelled at any time, leaves its passengers at sea:
  beside free land each scrambles ashore on the fleeing odds (half of the troops, three in four of
  the heroes make it, `World::drown_stranded`), anywhere else they drown; fliers, swimmers and
  water walkers never needed a ship. The land square may be full: a unit the game forces there
  ignores the stack limit (so do fleeing defenders, `World::free_landing`). Attacking from a ship follows ReMoM: nothing bars the
  passengers of a ship from attacking a land square, and in the original only a coastal city is
  fought with ships in the stack (they sit out). The nine-unit limit counts passengers as before
  (a separate fix of the limit is planned).
- **The two ranged attacks** (task 1130): `Stat::Ranged` is the strength of a shot (a bow, a sling, a rock,
  a spell; `RangedKind` is `Missile` or `Magic`; it needs ammunition and spends it). `Stat::Thrown` is
  the strength of a thrown weapon, a breath or a gaze, made first in melee with no ammunition; the
  abilities 14, 19, 36, 45, 63 and 68 give it (`AbilityDef::thrown_attack`, its types and its armour
  piercing; the shot's are `AbilityDef::attack`), and a `Thrown` without such an ability is refused by the
  loader. A unit has either or both, and up to two thrown or breath attacks: the abilities that are a breath or a thrown weapon take the strengths `Thrown` and `ThrownSecond` in the order of the unit's list (`weapon::thrown_slot`, gazes belong to the first), and the second is made after the first (`Fighter::thrown_second`, task 1167). What changes `Ranged` (levels, retorts, items, spells, field
  bonuses) changes `Thrown` too for a unit that has one (`thrown_modifiers`); the bonus to a ranged
  attack counts for a unit that has either. The sheet shows the shot, or else the thrown attack, in the
  ranged row, and the ability's line shows the strength of the thrown one. Focus Magic turns a thrown
  weapon into a bolt; Shadow's throw and Chaos Channels' breath are a `Thrown`.
- **Deployment order** (`deployment_order`): units without a ranged attack take the front squares,
  shooters the squares behind; with more than five shooters the strongest in melee move forward
  until the front has four (the original picks the wrong list for that search; ours picks the
  shooters, as meant). At a wizard's fortress the defenders also keep off the fortress's square.
- **Nodes** (task 160): a fight in a node's aura gives its realm's creatures, on both sides,
  +2 to melee, ranged (if any), defence and resistance (`Battle::node_aura`); a fight on the node
  itself also dispels every spell of another realm against a strength-50 dispel, unless the
  caster has Node Mastery (`node_site`, `battle_spell_stopped`). A nature node's ground is
  forest, a chaos node's mountains and a sorcery node's grassland, as in the original.
  The side panel names the node and the aura.
- **Art** (`battle_ground.rs`, task 112): ground from `cmbgrass`/`cmbdesrt`/`cmbmount`/`cmbtundr`
  (Myrror: the `c` variants), entries 0 to 47 picked by the field (grass 0-3, dirt 4-7, grass
  edged by dirt 8-31, rough ground edged by its neighbours 32-47), trees 48-52 and rocks 53-57 at
  their offsets in the cell; `cmbtcity` for roads (69-96, five frames), houses (2-16), the city
  base (0) and an outpost; `citywall` for the walls (twelve to a bank, frame 1 is rubble). Units are drawn as their figures (`figures1` to
  `figure16`: fifteen unit types to a file, eight directions per type, four frames; the type number
  is the unit's `units1` entry, or 120 plus its `units2` entry) at the original's positions for
  the number of figures, on a diamond in the owner's banner colour, with a health bar and the
  number of figures. `f4x-extract art` writes a `_banner.png` mask beside every figure frame (palette
  indexes 214-218) so the client can paint the owner's banner shades.
- **Animation** (`battle_anim.rs`): the core finishes an order at once; the screen keeps the battle
  from before it and plays the events one after another (walk 0.2 s a square with the walk
  frames 0,1,2,1; a lunge and a red flash for a blow; a missile for a shot; a fade for a death),
  then shows the real battle. Input and the opponent wait meanwhile. Facing follows the original
  table (`facing`).
- **Controls:** click one of your units to select it; blue squares are where it can walk; red
  outlines are enemies it can hit (adjacent: melee, otherwise a shot if it has ranged attack and
  ammunition). Click a blue square to move, an enemy to attack. Space or D is `Done`, Tab picks
  the next unit that can still act, Enter or E ends the turn, Flee asks twice. The **Game** button at the map's top left (or the game menu's key) opens the save slots, and quick save and quick load work too (task 867). The two **turn arrows** at the map's bottom left (upright half circles, drawn by `battle_icon_button`; R and Shift+R) turn the view of the field a quarter turn the way they point, the right one clockwise and the left one back, four views in all, kept for the battle (task 450, `battle_turn.rs`): it is only a view, the squares, clicks, units and animations keep the field's own coordinates and ask `Turn` where a square is drawn. The field turns about the middle of the playable band, so it stays where it is on the screen, but a turned band is wider (336 pixels, not 320): the outer squares are cut at the window's edge unless the window is wider than 16:10. Units, trees, rocks and houses stand upright on the turned squares and a unit's figure looks the turned way; rivers, roads and the edges of the ground are swapped for the original's pictures that join the turned neighbours (checked against the field generator in a test); the city's walls are the same ring turned about its own middle, so each wall square shows the picture of the same place of the ring. The city's base picture (`cmbtcity` 0, a road lattice over 4 by 4 squares) is cut into its 16 squares about the edge between pixel columns 63 and 64 at the middle of row 31 (there the roads are exactly 8 pixels wide and centred on the squares' edges) and each square of a turned view takes the piece, or the mirror image of a piece, that has the turned road edges and middle (task 732, `battle_city_base.rs`; built at load time, since the pictures are not in the repository; the half turn is the picture turned pixel for pixel about that point; every square of a quarter turn has an exact twin). `--battle-field KIND@N` (or `@N` alone) opens the test fight with the view turned N times. The buttons are the original's `compix.lbx` pictures (Spell, Wait, Done, Auto, Info, Flee; Wait picks the next unit); Auto and Info are drawn greyed until auto-play (133) and the info window exist; Spell opens the wizard's spell list (section 8). End turn is a plain button, as the original ends a turn when every unit is done. The panel shows the
  hovered (else selected) unit's melee, ranged, defence, resistance, figures, hit points, moves,
  ammunition and abilities, and the last combat lines.
- **The other side** is played by `f4x-ai/src/battle/order.rs` after a short delay per order: each unit attacks
  an adjacent enemy, else shoots, else walks to the reachable square nearest the closest enemy,
  else is done. This is a placeholder for the real battle AI (task 46).
- **Draw order** is the original's (`Set_Entity_Draw_Order`): every picture (tree, rock, house, structure, wall section and each *figure* of a unit stack) sorts by its anchor point, row by row (`cgy`), then column by column (`cgx`), then by the offset inside the cell (`battle_ground::draw_order`). Not along the diagonals, as we did before (units were drawn under houses). Curses, health bars and counts, missiles, vortices and spell animations are drawn over the lot.
- `--battle` together with `--shot FILE` opens a test fight for screenshots. `--battle-field vortex` adds a Magic Vortex (the
  original's whirlwind, `cmbtfx` 18, role `Vortex` in `spell_art.ron`; the cast picture is `cmbtfx` 25);
  `--shot-after 0.45` takes the shot once its animation has moved past the first, small frame.

## 7. Differences from the original and open work

- Wall-rise animations: Wall of Fire and Wall of Darkness play the original's `wallrise` pictures (entries 36 to 63, embers that grow into the wall). The original's own Wall of Stone frames (`WALLRISE` entries 0 to 35) are empty in the file, so ours raises the city wall's pictures (`citywall`) from the ground up over ten frames (our own addition). Check with `--shot F --battle --battle-field fx-wall_of_stone` (or `fx-wall_of_fire`, `fx-wall_of_darkness`) and `--shot-after 0.6`.
- No unit figures, animation, projectiles or combat frame (task 132); the field's art is task 112 (done).
- No experience/fame/loot write-back (42).
- The attacking stack does not move onto the defenders' square after a win; no attack prompt and
  no AI-versus-AI resolution (task 133).

## 7. City sieges (task 41)

Code: `f4x-battle/src/map.rs` (the city and its walls), `battle/mod.rs` (wall attacks, the defence bonus,
city damage), `battle/world.rs` (starting a city battle), `city/conquest.rs` (what a fallen city
costs). The numbers are the original's (`Generate_Combat_Map`, `Deploy_Battle_Units`,
`Update_Move_Map_City_Area_Restrictions`, `Battle_Unit_Attack`, `End_Of_Combat`); the field is
mirrored, so the defenders are at the east. **What the walls and the units do is in `battle.ron`**
(`crates/f4x-def/content/battle.ron`, `BattleRules`: the battle rules stand by themselves and none are in `rules.ron`); the
tests read the rules from it and never carry a coordinate, a count or a chance of their own.

- **A fight at a city or outpost is a city battle**: the city area is open ground, the original's four
  by four squares of houses. A city with the City Walls building has its wall on the twelve squares round
  the edge of the area; the four inside are the city. Outposts have no walls. `city_wall.ring` moves the
  walls out from the houses (0 as shipped; the mod `large_city_walls` has 1, a six by six with twenty wall
  squares, task 733). The gate (a feature of the wall, `city_wall.gate`), the towers and the rest of what
  the walls do are `city_wall` rules too.
- **Deployment** is `deployment` of `battle.ron`: four blocks of columns and rows, for the units of a
  field battle and of a city battle, each side. The defenders of a city start inside its walls or on
  them, never on a tower's square (walled or not yet).
- **Movement** (`city_wall`): a unit on foot cannot step onto a standing wall section from outside
  (`section_enterable`), except onto the gate (`gate_enterable`); nobody enters a standing tower
  (`tower_enterable`); a unit inside, or on the wall, cannot leave the city area except through the
  gate; fliers, teleporters and the non-corporeal cross the sections (`passers_cross`), but not the
  towers. A fallen section (`Wall::Broken`) is open ground again.
- **Wall crushers** (the attackers' units with `wall_crusher`) strike a standing section with
  `AttackWall` from next to it (`crush_melee_percent`, and the blow costs half the allowance like any
  melee attack) or `ShootWall` with a ranged attack (`crush_ranged_percent`, one shot). A wall crusher that
  hits a unit standing on a wall section may bring that section down too, by the melee chance.
- **Defence:** a unit in the city, hit by an attacker outside it, has `wall_defence` on a standing wall
  section and `city_defence` elsewhere in the city. Only a city with walls gives this, and attackers that
  have come inside get none of it.
- **City damage:** at the start of each turn of the battle every attacking unit inside the city area adds one
  (`Battle::city_damage`): a siege that gets into the city and stays there costs the city more when it falls.
- **Taking the city** (`World::conquer_city`, `city/conquest.rs`): an outpost is destroyed; any other city
  changes hands with the loser losing fame equal to its size (1 to 5), the winner gaining the size less
  two, and the winner looting the loser's gold in proportion to the city's share of their citizens.
  The fighting kills each citizen but one with a chance of 10 percent plus twice the city
  damage (at most 50), and destroys each building nothing else needs with a chance of the city
  damage plus 10 percent (at most 75). The old owner's spells on the city end, production
  starts at trade goods. A fortress city's wizard is banished (`wizard/fortress.rs`).
- **Razing:** until the turn ends the taker may `RazeCity` (console `raze <city>`, the client asks): the size in fame
  lost, a tenth of every building's cost looted, and the city is destroyed. This is the original's
  path when the player presses R on the results scroll. The client asks at once; an AI never razes (no
  decision exists for it yet).
- **Console:** `battle` lists the walls and the city damage, `bwall <unit> <x,y>` and
  `bshootwall <unit> <x,y>` strike a wall, `bvortex <n> <x,y>` moves a Magic Vortex one square, `raze <city>` razes.
- **City enchantments** (task 25, `spell/city.rs`; read when the battle starts, `World::start_battle`):
  - *Wall of Fire* (`Battle::wall_of_fire`): a walker (not a flier, not a teleporter or merger) that steps
    from outside the city area into it, or strikes into it from outside, takes the original's Fireball of
    its base strength 5 (fire, each figure, stopped by fire and magic immunity). Shots are not affected.
  - *Wall of Darkness* (`Battle::wall_of_darkness`): no ranged attack from outside the city area on a unit
    inside it (`BattleError::WallOfDarkness`), unless the shooter has illusion immunity (the help; the
    original's code only lets True Sight through, B23). The AI does not try.
  - *Flying Fortress* (`BattleMap::with_flying_fortress`): every square of the city area is shut to walkers
    outside, and the squares round it to walkers inside, the gate too; fliers, teleporters, mergers and the
    non-corporeal pass. No wall defence bonus.
  - *Cloud of Shadow*: the city's owner has Darkness up for the whole battle (a field spell of the defender).
  - *Spell Ward* (`Battle::warded_realms`): the attackers cannot cast spells of a warded realm.
  - Walls from *Wall of Stone* are the City Walls building, built overland (the spell is instant).
- **Not here** (tasks 158, 163, 164): Wall of Stone cast in battle, the AI's decision to raze,
  the diplomatic effects of attacking a city, monsters and raiders taking a city, and Heavenly Light's True
  Light.


## 8. Casting in battle (task 43)

The wizard does not stand on the field: each side with a wizard (not the independent cities and
monsters) has a `BattleCaster` (`battle/casting.rs`) and casts through `BattleCommand::Cast`,
which `World::battle_command` carries out (`battle/spells.rs`) because it needs the spell rules.
It follows the original's `Combat_Cast_Spell` and `Combat_Cast_Apply_Spell_Effect`.

- **Skill and mana.** The wizard has their whole casting skill to spend over the battle (none
  while they are on the way home from banishment, `casting_return`). A spell costs its price
  (`casting_cost(.., in_battle)`: the base cost, not the overland five-fold, less the usual
  reductions) in skill, and the reserve pays that **times the range multiplier**: half at the
  fortress itself, one for one up to five squares from it, then half as much again for each five
  squares more, up to three times (and three times on the other plane or with no fortress). A
  Channeler counts as two squares away anywhere but at the fortress. A spell can be cast when its
  cost is at most `min(skill left, mana x 10 / multiplier)` (`BattleCaster::affordable`). The
  reserve is paid at once (the game's `mana` goes down as the spell is cast).
- **Once a turn.** One spell for each turn of the wizard's side, whatever it did.
- **Which spells.** The ones the wizard knows with a `Battle` context whose effects are in the
  game (`World::battle_spells`): bolts and other damage (`Effect::Damage`), `Heal`, `Summon`,
  `Dispel`, Counter Magic and the lasting spells on one unit that only change numbers (Giant
  Strength, Stone Skin, Iron Skin, Flame Blade, Holy Weapon, Holy Armor, Lionheart, Haste, ...). The
  rest wait for their effects (task 159); they are not offered and `Cast` refuses them.
- **Extra mana.** Fire, Ice and Lightning Bolt add a point of strength for each extra mana,
  Psionic Blast one for each two and Fireball one for each three (`DamageTraits::mana_per_point`,
  set by the importer); a dispel's strength is the mana put in (three times for the "True"
  spells); Counter Magic's reserve is the mana. The `mana` of the command is the total in the
  spell, from its cost up to what the wizard can afford (`battle_spell_most_mana`); `0` is the
  least. The skill cost is the least cost plus the extra less the realm reductions.
- **Web** (`BattleUnit::web_hits`, `web_strength`, `field.rs::side_turn_effects`). The web is a lasting
  spell on one unit with 12 hit points (`WEB_HITS`). It cannot be resisted; Non-Corporeal units
  are not a target; Counter Magic can stop it. At once the unit loses its moves and its attack, and
  flight (the `webbed` ability). At the start of each of its side's turns the held unit spends the
  whole turn striking the web (no roll, full damage; a unit in a web still counter-attacks in melee).
  What it takes off: its melee strength; a bow, a sling or a magical ranged attack with a shot left
  counts as the better of that and melee; a thrown weapon, a fire or lightning breath or a gaze
  (its `Ranged`, 1 for most gazes) is added to melee; Immolation's fire (4) is added too. A boulder
  does not count. When the web is gone the unit acts from its next turn, but it cannot fly until the web
  is dispelled (which also ends the hold) or the battle ends. A web cast again on a unit that broke
  free closes round it anew; a unit that flees held by an unbroken web is always lost.
- **Damage spells** (`Battle::spell_damage`, `attack::spell_attack`): the spell attacks with its
  strength in dice (hit on 8 or better, as for a blow) against the target's defence, which its
  realm and immunities change as for any ranged magic. They are not resisted. Magic immunity
  and Righteousness (against chaos and death) stop them outright. The spell data's attributes
  come through the importer: Lightning Bolt and Warp Lightning halve the defence, Doom Bolt ignores it,
  Fireball hits each figure separately (none loses more than one figure; the damage short of a
  kill pools over the unit), Warp Lightning is a chain of bolts one die weaker each (the
  damage pools; the overflow is not blocked again). Star Fires can only be thrown at chaos and
  death creatures.
- **Counter Magic.** The caster's enemy's reserve tries to stop every spell: a dispel of the
  reserve's strength against the mana put in (times the caster's mastery, as in `spell/dispel.rs`);
  the attempt drains the reserve by five whether or not it works, and a stopped spell still
  costs its mana and the wizard's turn.
- **Lasting spells** change the unit's numbers for the battle only: the original keeps them on
  the battle unit and they are gone afterwards. A battle unit stores only what is real state, and
  every number it shows (melee, defence, hit points, figures, moves left, mana, ammunition) is
  worked out when it is asked for (`unit/stats.rs`, `Stats`, behind `Deref`; a memo that is never
  saved is cleared by every write). The state is: the `Sheet` the game handed over (the base unit by
  id, its modifiers with their sources, its experience, a hero's abilities and casting skill, the
  enchantments it carries), the wizards' global enchantments and retorts by id (`WizardSheet`,
  `Battle.wizards`), its list of lasting spells (`lasting`, in the order cast; each entry is a
  `Lasting` with the spell, its caster and what it does), the field request, life steal's
  `extra_hits`, and what it has lost: hit points (`lost`), moves (`moves_spent`), mana
  (`mana_used`), ammunition (`ammo_used`). Level, Crusade, Warlord, Heroism, Holy Arms and the
  rest of what a global enchantment gives are read from `f4x-def` when asked, as overland; the
  game hands over nothing that has them baked in. A cast adds an entry, a **dispel**
  (`World::dispel_battle_unit`) removes entries (`Battle::rebuild_unit`), and nothing is ever
  subtracted. A dispel works on the spells cast in the battle and on the lasting spells of the
  overland unit the fighter was copied from (those *are* taken off the overland unit), only those
  cast by another wizard; the sheet is re-read from the overland unit if that changed. Life
  steal's extra hit points belong to no spell and stay through any dispel. Since the damage is
  kept as `lost`, a spell that gave hit points leaves the unit with fewer when it goes, and a unit
  left with none dies (`rebuild_unit`, `divergences.md` 45). A unit cannot be given a spell it has.
- **Haste** doubles the unit's moves and grants the ability `hasted` (`BattleUnit::is_hasted`, `Fighter::hasted`). Its attack is doubled inside the one exchange, not as a second exchange (so the opponent does not get two chances to counter): a hasted attacker makes its thrown and breath attacks twice (with their touches), its melee blow twice, and a hasted defender counter-attacks twice. Gazes are made once, and fear is rolled once and holds for both blows. First strike covers only the first blow; the second blow is made together with the counter-attack, with the figures the attacker had before it (after a gaze and the first blow), so it is struck even when the counter-attack kills the attacker. A hasted shooter fires a second volley in the same shot while it has ammunition (or mana) and the target stands. Haste doubles the allowance, so a blow costs a hasted unit twice as much and the number of blows a turn stays the same. Sources: the wiki's Haste article and ReMoM `Combat.c`, `Battle_Unit_Attack`.
- **Confusion** (`Battle::confusion`, `check_winner`): at the start of each turn of its side a confused unit does nothing, wanders to a random free square, is lent to the enemy for their next turn (it may strike its old friends, who may strike it back, and it goes home after), or acts as usual, a quarter each; it can still counter-attack when idle. When every unit a side has left is lent at once the side loses on the spot and those units are destroyed. Sources: the wiki's Confusion article. Not copied: the original's bugs there (the lent unit sometimes stays lent, the AI ignores the wandering).
- **Possession and Creature Binding at the end** (`check_winner`): a taken unit counts for the side it fights on, so taking a side's last unit wins the battle. When the battle ends, a unit still taken is destroyed if its taker won and goes back to its owner if its taker lost (ReMoM `End_Of_Combat`, which treats both spells alike). A taken unit that Confusion lends back to its owner for a turn is still its taker's: the end undoes the lending first and judges it as taken, and a dispel of the binding in that turn leaves it at home (task 976 reviews the rule).
- **Summons** appear on a free square of the caster's half of the field, at most nine units a
  side, ready to act; they are made like any unit and the overland copy is dropped at once, so
  nothing is left on the map afterwards.
- **A spell that kills the last enemy ends the battle** at once, with the usual results.
- **Console:** `battle` shows each wizard's skill, mana and range cost; `bspells` lists the
  spells that can be cast; `bcast <spell> [unit:N | tile:x,y] [mana:N]` casts; `uspells <unit>` lists what a unit can cast on its own and `ucast <unit> <spell> [aim] [mana:N]` casts it.
- **Client:** the Spell button opens the list (cost, `+` where extra mana helps); picking one
  waits for a target (purple squares), Up/Down or Page Up/Down change the mana, Enter casts a spell
  with no target, Esc cancels. The panel shows the wizard's skill, mana and range cost.

**Not here** (task 159): the spells that need new effects (Magic Vortex, ...),
the battlefield node counter (a node of another realm may stop the spell), the AI wizard's
casting (task 46), and the original's rule that Hit points added by Lionheart are lost with the spell.

### Units casting (task 265)

A battle unit casts on its own with `BattleCommand::UnitCast` (`battle/spells/unit_cast.rs`), not
using the wizard's skill or reserve, and not the wizard's one cast a turn:

- a **hero** casts its four innate spells for the spell's plain cost in its own mana
  (`World::hero_mana`), and the spell of an **item** for one charge, from any slot; the charges left
  are written back to the item after the battle;
- a **creature caster** (`spellcaster` 20 mana, `spellcaster_major` 40) casts the spells of its realm;
- a unit with `casts_doom_bolt`, `casts_fireball`, `casts_healing` or `casts_web` casts that spell
  once a battle, for no mana (Counter Magic does not stop the Web);
- a unit with Creature Summoning (`summon_demon`, the Demon Lord) calls a demon with
  `BattleCommand::SummonDemon`, three times a battle, for no mana (console `summondemon <unit>`);
- a cast uses up the unit's turn; the items' spell save makes the resistance checks of the unit's
  spell harder; extra mana makes a bolt or a Life Drain stronger, up to the unit's mana.

`World::battle_unit_spells(unit)` lists them, `legal_unit_casts()` the legal casts for the AI and the
console (`uspells`, `ucast`, `blegal`). Spells of the other kinds added with it: Earth to Mud (a 5 by 5
area of open ground; walkers pay 6 moves to enter, fliers and the bodiless do not), Cracks Call
(one square: a walker or crawler there is destroyed one time in four (`fissure_one_in`), a wall on it falls), Disrupt
(one wall section), Life Drain and Word of Recall (any of the wizard's units, not only a hero).

## 9. Battlefield enchantments and destroying spells (tasks 44 and part of 159)

**Battlefield enchantments** (`battle/field.rs`): fourteen spells with the `battlefield` hook and
target *Battlefield*; the battle knows what each does by the hook's argument (`Field::of`, e.g. `Custom(name: "battlefield", args: ["blur"])`). Each side can have each one up once (a second cast is refused,
`SpellError::AlreadyUp`); they last the battle. What they ask of a unit is a `FieldBonus` request
on it, worked out when it is asked for (`Battle::now` returns a `UnitNow`: the unit's own numbers,
which hold its sheet and its lasting spells, with `Battle::field_bonus_for` added). Nothing is stored on
the unit and nothing is subtracted when a field goes down or a source dies, so the changes never
pile up, never linger and never push a stat below nothing:

| Spell | Effect |
|---|---|
| True Light / Darkness | creatures of life (death) gain 1 to melee (if it has any), ranged (if any), defence and resistance, creatures of death (life) lose 1 of each; the two cancel, whoever cast them |
| Warp Reality | -2 to hit for every unit but chaos creatures, both sides |
| Black Prayer | the caster's enemies: -1 melee, ranged and defence, -2 resistance |
| Prayer | the caster's units: +1 to hit, +1 to block, +1 resistance |
| High Prayer | instead of Prayer: +1 to hit, +1 to block, +3 resistance, +2 melee (if it has any), +2 defence (the code; the help said more) |
| Holy Bonus (a unit ability: Angel, Arch Angel, High Men Paladins; level `SpecialLevel`) | the unit's side, from the highest level among its standing units (never added up): +level melee (if it has any), defence and resistance, the same bonus also counting as Resistance to All. Only the attack of melee, as in the original (the help says "attack strength") |
| Resistance to All (Unicorns, Guardian Spirit) | the unit's side: +level resistance, highest level only, on top of any Holy Bonus. The bonus is worked out from the units standing now, so it goes the moment its bearer dies and comes the moment a bearer is summoned (the original updates it only at the turn start and on a summon, which this game counts as a bug, decided by the project owner, 21 November 2026) |
| Metal Fires | the caster's units that are not fantastic and have no Flame Blade: +1 melee (if any), +1 missile and thrown attack, magical weapons |
| Mass Invisibility | the caster's units are invisible: attackers not immune to illusions are -1 to hit them (also the `invisibility` ability, the Invisibility spell: its game name is `Invisiblity`) |
| Blur | each point of an enemy attack's hits against the caster's units misses one time in ten, from attackers that do not see through illusions (the original checks the *defender's* immunity, an OGBUG) |
| Terror | at the start of each of their turns, each of the caster's enemies must pass a resistance check at +1 against death or loses its turn (it can still strike back) |
| Entangle | each of the caster's enemies that walks and has a body (not fliers, not the non-corporeal) loses one whole move at the start of its turn (the help is right; the original's code takes it from every unit, treated as a bug) |
| Mana Leak | at the start of each turn the caster's enemy wizard loses 5 mana (the game's reserve is kept in step, `sync_battle_mana`), and each enemy unit with spell shots loses one |
| Call Lightning | at the start of each turn three to five bolts of strength 8 (armour piercing, stopped by magic immunity) at random enemy units |
| Wrack | at the start of each turn each figure of each enemy unit without death immunity (or Wraith Form) must pass a resistance check at +1 against death or the unit loses a hit point |

The turn's order is the original's: Mana Leak, Call Lightning (attacker's, then defender's), Wrack,
then each side's Terror and Entangle as its own turn begins.

**Instant spells on the whole field**: Flame Strike (strength 15 fire, area, on every enemy
unit), Mass Healing (five hit points to every unit of the caster's that is not a death creature),
Death Spell (each figure of each enemy unit without death immunity resists at -2 or dies), Holy
Word (the same on fantastic creatures; its resistance check is against life, the spell's own
realm, where the original's code uses death, an OGBUG; the undead resist at an extra -5, as the help says: the original has it reversed) and Call Chaos (each
enemy unit gets one of: nothing, 5 healing, Chaos Channels, Warp Creature, a strength-15 Fire Bolt,
Warp Lightning, Doom Bolt, Disintegrate; Chaos Channels and Warp Creature are skipped on a unit they cannot take). **Chaos Channels** can also be cast in a battle on one of the caster's own normal units: it mutates the overland unit for good (as overland, `unit/mutation.rs`) and the unit in the battle is rebuilt from it as a creature of chaos.

**Destroying and cursing one unit** (`Effect::Slay`, `SpellDef::save`): Word of Death (-5), Petrify
(stoning immunity stops it), Dispel Evil (-4, on chaos and death creatures only, undead -9),
Banish (-3, fantastic creatures only, each 15 more mana one point lower), Disintegrate (the unit is
destroyed if its resistance is under 10), and the curses Weakness (-2 melee and ranged; a resistance
check at -2), Vertigo (-2 to hit, -1 defence; a check at 0) and Mind Storm (-5 to everything, no
check, but not on units immune to illusions). A unit protected by Spell Lock is spared the
mass spells that destroy.

Console: `battle` lists the field enchantments' effects through the units' numbers; the spell events
are described. The client's panel names the enchantments over the field.

Dispel Magic (and True) also tries each battlefield enchantment of the caster's enemy
(`World::dispel_battle_fields`; task 161), at the spell's difficulty with the masteries of its caster.
Counter Magic cannot be dispelled, and the dispel still aims at a unit.

**Not here** (task 159): Disenchant Area and True in battle, the node auras and counter, Wall of Stone in battle (tasks 158 and 163),
Entangle's exemption for fliers in the help text.
