# How the AI values its overland spells

Draft of task 879: the decisions taken with the user (4 December 2026) on how each overland spell gets a
value in spearmen, scored over its lifetime mana (`spellhelper::rate`, `lifetime_mana`). The table of every
spell follows once each family is decided. `f4x-tools spell-values --from SAVE` prints what the AI weighs
each spell at in a saved game.

## The measure

- **Output** (a city buff, a curse, a lost citizen or square): X resources a turn are worth
  X × `upkeep_turns` × `output_time_value` ÷ `resources_per_rating` spearmen.
  - `resources_per_rating: 50` (`ai_strategy.ron`, `spell_value`): what a spearman of rating costs over its
    service, the median over the rated normal units of (cost + 50 turns of upkeep) ÷ rating, 4 December
    2026. Written, not read from the unit table, so that a change of units does not move it; adjust by hand.
  - `output_time_value: 0.5`: an army that output builds comes later than a summon that fights the turn it
    is cast.
  - `output_weight` is gone (only the spells used it; task 884). The diplomacy's military (`war_turns`,
    `gold_per_rating`) is a different question and stays.
- **Defending a city** (walls, Spell Ward, Flying Fortress, Heavenly Light, Consecration, Cloud of Shadow):
  the spell's own share × (the city's worth + its garrison's worth), × `calm_defence` while no enemy is
  near. The shares are a table in `spell_value`, every one 0.25 until measured; a test keeps a row for every
  spell `spell::city::defends_in_battle` names.

## Strikes

Ice Storm, Fire Storm, Black Wind, Earthquake, Call the Void, Chaos Rift, Great Unsummoning, Death Wish,
Meteor Storm, Great Wasting, Armageddon. A strike is worth the losses it is expected to cause:

1. Core previews the expected losses of a spell on a target (for a lasting spell, of one turn) with the
   numbers the spell uses: each unit's chance to die and its expected damage, each building's chance to fall,
   the citizens and the land lost (`World::strike_preview`, `spell/strike.rs`, task 886; `PlayerView` keeps
   what the player sees). The resistance checks are counted as odds; a damage roll is drawn 64 times on copies
   of the unit, from a stream of its own. The tests hold each spell's preview against the mean of 400 casts.
2. The AI prices them: a unit killed its worth; wounds the share of hit points lost × its worth ×
   `wound_share` (0.25, wounds heal); a building its cost ÷ `resources_per_rating`; citizens and land the
   output lost, as above.
3. The caster's own losses count in full against the spell (Meteor Storm, Great Unsummoning, Great Wasting,
   Armageddon strike it too); a wizard at war with it at `harm_weight`; anyone else not at all.
4. A lasting strike: one turn's loss × `upkeep_turns` × `output_time_value`.
5. Rated at its best target. "An enemy stack threatens our city" becomes a need multiplier (task 877).

Nature's Wrath goes with the magic contests (it acts when a rival casts a Death or Chaos spell).

## Spells on every unit

Crusade, Holy Arms, Charm of Life, Herb Mastery, Chaos Surge, Eternal Night, Wind Mastery, Doom Mastery,
Zombie Mastery.

1. The `army_spells` table (`spell_value`) holds each with a share for each group of units it changes:
   negative shares too (Eternal Night: + on Death creatures, − on Life creatures) and a group for ships and
   fliers (Wind Mastery). The shares are placeholders until measured with the duels (as task 870 does for the
   unit buffs).
2. A spell that changes every wizard's units counts the rivals' too: a gain to a wizard at war against the
   spell at `harm_weight`, a loss to it in its favour (Chaos Surge, Eternal Night, Wind Mastery).
3. Doom Mastery is valued as Altar of Battle: the fighters the cities train over the horizon, each worth
   the mean gain of a mutation (Chaos Channels through `unit_power_with_spell`). Altar of Battle came to
   100 to 900 spearmen in the games of 4 December 2026, more than a Sky Drake (354): it counted as many
   fighters as the production paid the purchase of, upkeep left out. Since task 883 it is the army the
   military share of production buys by the output measure, grown by the rating the spell adds: 3 to 70
   (median 20) in four games of 150 turns.
4. Zombie Mastery: nothing while the wizard is at war with no one; at war, `zombies_at_war` (a lever,
   zombies a turn, a placeholder) × a zombie's worth × `upkeep_turns` × `output_time_value`. No battle
   record is read. The fallen rise as themselves, so a zombie is worth the mean of the wizard's normal
   fighters.
5. Done (task 890): `army_spells` rows have a `rivals` share (`spellhelper::army_share`), counted for each
   wizard at war over the units of it the wizard sees (`PlayerView::seen_units_of`); `ShipsAndFliers` is
   the group of Wind Mastery; Doom and Zombie Mastery in `spellhelper::mastery_worth`.

## One appraisal a turn

The AI works out the value and the best target of each spell it can cast once a turn, in one call, and
keeps it for the turn: the ranking, the aim and the need multipliers (task 877) read that, and nothing works
a value out twice. Research (task 878) values the spells it could research once, when it chooses.

Research (done, task 878, `wizardry::research_value`): each candidate by what it is worth as of now for one
cast (`worth_at` at its aim × its lifetime mana) for each point of research, a liked sort `like_share`
cheaper; a spell for battle only by what the mana adds to a fight with a first battle spell
(`spellhelper::battle_spell_gain`, nothing once one is known); of equal worth the cheaper first; the Spell of
Mastery first within `mastery_turns` (or racing), last before. The flat weights (`new_fighting`, `new_buff`,
`owned_buff`, `owned_other`, `road_new`, `road_never`) are gone. In 4 soak games of 150 turns the wizards
learned 71 spells instead of 119 (they go for their strong summons early: Unicorns, Chimeras) and cast 62
instead of 69. A second or later battle spell is worth nothing to research, so the wizards take them last.

Done (task 896): `wizardry::appraise` finds each known spell's aim once (`aim_for`) and values it there
(`spellhelper::worth_at`); the choice of a cast reads both. A spell the pool cannot pay is neither aimed
nor valued (the summons are, for saving up). `rate` is `worth_at` at the aim without the wizard's plans
(`plain_aim`), for the reports. The finders of Change Terrain and Raise Volcano value each candidate
square by core's one-square preview (task 888, no copy of the world). The aim's finder
values its candidates and the appraisal values the chosen one again, once. A test holds every overland
spell to a kind `worth_at` names or to the rules below.

## One score (task 877)

The ladder of kinds is gone (`ai_strategy.ron` `ladder`). The cast loop ranks every known spell it may cast by
one score: its worth for its lifetime mana at its aim (the appraisal, task 896), times `need_multiplier` (3,
the user 4 December 2026: one for every need, to be tuned) where it answers what the wizard needs done now
(`wizardry::in_need`: a spirit for a node being cleared; walkers waiting for a ship; a hurt or stranded stack;
an enemy stack by a city, for the strikes on it, Stasis and the defending spells; a curse on a city; a rival's
cast it sees; the summons while at war with an army under `army_cap`), times the objective's liking of the
sort (`wizardry::liking`: 1 + `boost_step` × the objective's boost of the sort). The Spell of Mastery goes
first; Time Stop is a rule outside the score. The limits that are no ranking (the mana room, the upkeep
share, saving up for a summon, the army cap) stay. In 4 soak games of 150 turns the change cast the same 69
spells as the ladder (few spells are known so early); an AI battle checks it (it needs a hand fork of the
reference AI, CLAUDE.md).

## Sight, diplomacy and fame

- **Nature's Eye**: a defending spell (the table of shares above), counted only at war and at a city with an
  enemy near: the wider sight warns of an attack. Nothing in a calm city.
- **Detect Magic**: a lever value once the wizard knows Spell Blast, nothing before; no other measure of
  the game's stage.
- **Awareness, Nature Awareness**: worth a lever value until the wizard has cast it once; once cast (and
  if dispelled later) next to nothing.
- **Aura of Majesty**: a lever value times a factor of the wizard's personality (`Personality`: more for
  Peaceful and Lawful, less for Maniacal and Ruthless), a table in `spell_value`.
- **Just Cause**: the change of unrest in the cities only, as now (`city_change`); its fame is not counted.
- Done (task 891): `spellhelper::standing_worth` (Detect Magic, Awareness, Aura of Majesty, with a lever
  for each personality, `majesty_*`); the AI remembers the spells it has begun (`Ai::spells_cast`).
  Subversion: `subversion_per_wizard` for each wizard the caster has met that has met the victim too
  (`PlayerView::met_by_both`: the wizards' screen shows whom a met wizard knows), at war; Planar Seal
  `planar_seal` at war; Summoning Circle `summoning_circle` when the fortress logic finds it a city.

## Magic contests

- **Time Stop** is outside the score, a rule: a wizard casts it when it can pay the cast and then keep it
  `time_stop_turns` turns (3, a lever) from its mana and income, unless it is going for the Spell of Mastery
  itself (researching or casting it). Every other wizard stands still while it lasts, which almost always
  wins the game. Done (task 895): `wizardry::stop_time`, before the score: the pool pays the cast, and the pool
  less the cast plus `time_stop_turns` turns of the net income less Time Stop's upkeep stays at 0 or more;
  not while it researches the Spell of Mastery (while casting anything it begins nothing). The score
  leaves Time Stop out.
- **Ending a rival's spell**: Disjunction, Disjunction True and Disenchant (Area, True) are worth the value
  of what they end, priced by the rules above from our side (a rival's Meteor Storm its cost to us in full,
  a rival's Crusade what it gives the rival at `harm_weight`; a curse on our city its cost to us), times the
  chance of success (core's dispel odds). Spell Binding: that, and what the spell is worth to us once held.
  Spell Blast: the full cost of the spell the rival is casting, at `harm_weight` (the AI sees it only with
  Detect Magic); blasting the Spell of Mastery is a rule outside the score.
- **The counter spells** (Suppress Magic, Life Force, Tranquility, Evil Omens, Nature's Wrath): a lever value
  times the share of spellbooks in the realms they act on held by the rivals at war (the books show on a
  met wizard's sheet), less the caster's own share where it is struck too (Evil Omens).
- Done (task 892): `spellhelper::held_spell_cost` prices a rival's lasting spell from the wizard's side (its
  cities without it, `Supposed::LiftedCity`/`LiftedGlobal`; its units by the `rivals` share; its losses to
  the rival's lasting strike, `PlayerView::strike_preview_by`; its books under a counter spell; the
  caster's gain at `harm_weight`), times `World::dispel_odds` (core's formula, `dispel_chance`). Spell
  Blast aims at the costliest cast it sees (`PlayerView::casting_of`: Detect Magic, or the Spell of
  Mastery); without Detect Magic it no longer aims blind. `counter_spell` (30) is a placeholder. Not
  counted in what a dispel ends: a rival's masteries of units to come and its spells of standing.

## The land

- **Change Terrain, Transmute, Raise Volcano, Corruption, Warp Node**: the change of a city's output a turn,
  priced by the output measure above; our own cities in full, an enemy's at `harm_weight`. Core gives the
  one square the spell changes (`World::square_change`, `spell/suppose.rs`, task 888, from the spell's own
  rule) and the economy reads the land through it (`economy::Supposed::Square`, `map::ground::Changed`):
  only the cities the change reaches are worked out again (`SquareChange::reaches`: those that work the
  square, and for a new terrain those one square beyond, for the shore's food), with no copy of the
  world. The power outside the cities (a volcano, a warped node, Great Wasting's blight, the fortress on
  Myrror) is `World::power_change`. Move Fortress is `Supposed::Fortress` (the capital race sets the
  racial unrest). Not previewed: Raise Volcano's new mineral (one time in five) and the buildings that
  collapse in a city on the square. The target finders stay and pick by that value, every candidate.
- **Enchant Road**: a lever value (`road_square`) for each road square it enchants on the route its target
  finder picks.
- **Earth Lore**: a lever value (`explored_square`) times the unexplored squares it would show.
- Done in `spellhelper::land_worth` (task 889). A foe's city figures are hidden: its spoiled square counts
  its share of the city's output as the wizard guesses it (the citizens at what its own make).

## Curses on a wizard

At `harm_weight`, on a rival at war only.
- **Drain Power**: the mana it is expected to take (10 to 200, no more than the victim has) ÷
  `resources_per_rating`, as a building's cost.
- **Cruel Unminding**: the casting skill it is expected to take for good, as a flow of mana a turn, priced
  by the output measure.
- **Subversion**: a lever value for each wizard that has met the victim.

## Moving

- **Word of Recall, Plane Shift, Earth Gate, Astral Gate** join the logic that casts the crossing spells
  (Water Walking, Wind Walking, Floating Island, `cross_target`): one logic that helps units get where they
  are going, choosing among the spells that do it, and valuing them alike.
  Done (task 894) as one value: `spellhelper::move_worth`, `move_share` (0.1, a placeholder, in place of the
  old `cross_rate`) of the worth of the wizard's units the spell carries (the unit alone for Water Walking
  and Flight, its stack for Wind Walking, Word of Recall and Plane Shift, the units waiting for a ship for
  Floating Island, the fighters in the city for the gates), so the cheapest way for the same units ranks
  first. Each spell still finds its own aim (`cross_target`, `stranded_unit`, `shift_target`,
  `gate_target`, `earth_gate_target`).
- **Move Fortress**: the change of output of all the wizard's cities with the fortress in the target city
  (its race is the capital race, which sets each city's racial unrest, `racial_unrest`), priced by the output
  measure; core previews the economy with the fortress moved.
- **Summoning Circle**: a lever value when the fortress logic picks a better city for it.
- **Planar Seal**: a lever value, at war only.

## Units and economy

- **Nature's Cures**: the hit points it heals, as a share of the stack's worth, × `wound_share` (the mirror
  of a wound).
- **Stasis**: the worth of the enemy units it holds × a lever share, at `harm_weight`.
- **Spell Lock**: a share of the worth of the enchantments it guards on our unit, at war only.
- **Chaos Channels**: a unit buff, the mean gain of a mutation (`unit_power_with_spell`).
- **Dark Rituals**: a city buff, by the city preview.
- **Resurrection**: as Summon Hero, the worth of the hero it brings back.
- Done (task 893): `spellhelper::wizard_curse_worth` (core's `World::expected_drain` and
  `expected_unminding`, the averages of the rules' rolls; a rival's skill is guessed as the wizard's own),
  `cure_worth`, `stasis_worth` (`stasis_share`, the foe's units seen there), `lock_worth`
  (`spell_lock_share` of the guarded enchantments' cost), Chaos Channels as a unit buff, Dark Rituals by
  the city preview, `resurrection_worth` (the fallen hero core would raise). Since task 877 Resurrection
  is a kind of its own on the score (`Kind::Resurrection`, aimed at the hero core picks).

## Outside the score

Rules, not values: the Spell of Mastery (cast once the wizard goes for it), the Spell of Return (when
banished), Spell Blast on a rival's Spell of Mastery, Time Stop (above), Enchant Item and Create Artifact
(their own logic).
