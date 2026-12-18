# Lairs (guarded sites)

Source: ReMoM `Create_Lair`, `Generate_Lairs`, `Lair_Make_Guardians`, `Lair.c`. Code: `crates/f4x-core/src/feature/lair.rs`; the numbers are data: `crates/f4x-def/content/lairs.ron` (struct `LairRules`, `crates/f4x-core/src/rules/lair.rs`, whose defaults are the original's; a test keeps the file equal to them, a mod may change the file or leave it out).

- Every tower, node and encounter site gets a `Lair` component (guards + hoard) on its terrain-feature entity at map generation (`docs/ecs-structure.md` 3.6); a tower is one entity, found on both planes. A cleared encounter site is despawned; a tower or node stays.
- Guards are units of the monsters' player standing on the site, **hiding** (`unit::Hiding`, task 829): nobody else sees them. `Command::EnterSite` fights all of them with the battle model (the battle takes nine a side, the rest wait as a reserve like other defenders); the dead are gone, the living stop hiding and await orders on the site with their wounds: the monsters' player garrisons the site with them (`f4x_ai::monster`: a stack on an intact lair stays), and a stack that meets them fights them as any hostile stack. Winning takes the hoard when no monster is left on the square and clears the site (encounter sites vanish; towers and nodes stay).
- **Wounded guards.** The dead stay dead and the wounded stay wounded: guards are units and mend as any unit does (the setting `lair_full_heal` is gone). The AI's guess of a lair's strength (`guard_strength`) does not count wounds yet.
- Moving onto a guarded site gives `Event::SiteEncounter` and nothing moves; an unguarded site pays out on arrival.

Differences from the original (gap tasks in TASKS.md):
- Strong/weak split of encounter sites is random (25:32), not fixed counts; site types follow the data, not a random 7-way roll.
- The lair-race switch fall-through (ReMoM-marked bug) is fixed: death 2, chaos 2, nature 1 in five.
- Spell rewards (task 305): a spell of a realm the wizard has books in, or arcane, with the original's rarity caps; see `divergences.md` section 10. Book and retort rewards follow the intent, not the original's muddled index arithmetic.
- Items are real: each hoard value is made into an item (`make_item`, `Grade::Any`) and goes to the armory (vault first), and the client opens the item screen after the treasure box. A prisoner is a free hero on the lair's square, picked among all the winner can have. A book or retort hoard is paid pick by pick (two books, a book and a retort, two retorts or one two-pick retort); if a pick gives nothing, the hoard pays one item of 1200, or 1000 mana.
- The client shows the original's boxes (`site_prompt.rs`): the Yes/No question with the site's picture, and the treasure box (`--site ask|found|treasure` for screenshots). The node boxes slide the colours of palette entries 247 to 254 (`reload_NNN_00_slide_K.png`, task 357).
- Checked against `Create_Lair` and `Lair_Make_Guardians` (17 October 2026): the guard choice (dearest unit under a share of the budget, first of equals, up to 8 of the first kind, the second kind from what is left, nine in all), the hoard rolls and the treasure box texts follow the original; the differences are the ones above. The battlefield of a site has its building in the middle (`Structure`), which nobody can enter.
- A winner takes only what it can use (task 353, `claim_lair`): what it cannot (a spell, book or retort for a neutral city's player, items for a player with no hero, a freed prisoner when no hero is left for it) is rerolled from its value with the hoard's table (`reroll_hoard`), as gold, mana and (with a hero) items.
- Neutral cities raid (task 354, `f4x_ai::assault`): a city with a site it has explored within 8 squares builds a party of 3 beyond its garrison, sends it to a free square next to the site, assaults it with the battle AI playing both sides, and goes home. Caveat: a city sees only about 2 squares, so raids are rare until neutrals scout.
- Who knows the guards: a player knows what guards a site once they have fought for it (win, loss or flight; `Lair::fought_by`, saved with the site), or while a spell shows them the units there: Nature Awareness (the whole map) and Nature's Eye (the squares of its city's sight). Awareness shows only cities and True Sight only unmasks illusions, so neither counts. The map shows the guards for such a site: the hover text lists them (`ui.lair_guard`) and the surveyor names them, else it says "Guards unknown" (`surveyor.guards_unknown`). The question box on entering still names the first guard kind, as the original does. The neutral cities' raids skip a known site whose guards are too strong for the party (`PlayerView::lair_guards`).
- The rules as data (task 355, checked against `Generate_Lairs` and `Create_Lair` on 23 October 2026): the tower budget (650 + 50 x Random(11)), the node budget (power squared x (4 + Random(11)) x (magic + 1) / 2), the strong and weak encounter budgets for each plane, the realm splits, the share of the budget for each guard kind, the cap of 9 guards, the plane multipliers of the hoard and the 15-slot hoard table are in `lairs.ron`. Differences kept: the node budget is capped at 32767 where the original's 16-bit value would wrap; a version can read the node's size instead of the magic level (`node_tiles`, Caster of Magic's) and set its own tower and site tables; the strong/weak counts are `GenParams` (25 and 32), placed by the map generator and not by `Generate_Lairs`; the reroll table of task 353 (`reroll_hoard`) keeps its own numbers.
- The wizards' AI raids sites (task 356; started from the site since task 849, `f4x_ai::raid` and `f4x_ai::site`): once a turn it goes through the explored, intact sites it can reach (lairs, nodes, and the towers of planes where no rival city stands in the way), the closest to a free soldier first. A site gets the strongest free soldiers within `sites.range` (30, `ai_strategy.ron`) that have a way to a square beside it, at most what a battle holds. They set off only if they are at least `site_party` units, as strong with the wizard's spells as `attack_force` times the guards it knows (`PlayerView::lair_guards`) or the site's apparent strength, and much stronger than a force that lost there. Soldiers standing apart muster first (one raid muster at a time, none while the empire is being built). A party out keeps its site while that holds and else goes free. Sites across the sea are not yet raided (task 850). Loot is used by what the AI had: items are equipped, the free prisoner is hired, gold and mana go to the plans. The learned battle player (`f4x-learn`) is a battle brain and plays these battles like any other; its mirror test (`-- --ignored`) was not run for this task.
- Raiders and roaming monsters (task 376, `threat.rs`, built after `Make_Raiders` and `Make_Monsters` of `AIDATA.c`, with the changes the owner asked for). Two clocks grow by a roll of 1 to difficulty + 1 each turn (`world.raiders_enabled` and `world.monsters_enabled` switch them; the Average level, which tests and the soak play, has both on).
  - *Sea raids* (task 683, `threat/sea_raid.rs`, setting `world.sea_raids`, off by default; the chance, the ships and the scaling are `threat.sea_raid` in `rules.ron`). With the setting on, a raid is a sea raid in 25% of the cases, instead of one out of a city (and the clock then runs without any neutral city). A plane is rolled, then a race by its `neutral_weight` there; the party is a ship (trireme, galley from turn 120), 1 to 4 fighters and a settler. The military units of the race (no settlers or engineers) are sorted by cost, and the turn sets the step (`parties`): from the start 1d2 fighters, each rolled among the 2 cheapest; from turn 121 1d2+1, each among the 4 cheapest; from turn 251 1d3+2, each among all of them. Experience is what the other raiders have (turns 41, 121, 251). Four coast squares (land with open sea beside it, no lake, free of units, cities and sites) are rolled and the one furthest from the nearest city is the landing; the fighters and the settler stand on it and the ship lies on the sea square beside it. All are `Unpaid` and the race player's own AI plays them (the settler founds a city when it finds a site).
  - *Raiders.* At 30 a random neutral city on a landmass with a wizard's city raises a party: new troops of the kinds in its garrison, `troops * raider_percent / 100` of them (`raider_percent` is the original's `troops * d / 6`; two thirds when a computer wizard's fortress is on the landmass, half on Myrror before turn 200, at least one, at most what the city has room for), at the level the turn gives (turn 41, 121 and 251 raise it). They stand in the city and are `Unpaid`: no gold and no food (`unit::Unpaid`). The city's player is marked `Aggressive` for good, and `f4x_ai::neutral::war` plays it: one unit scouts, every soldier but the garrison (one) hits what stands next to it when it is 1.2 times as strong as it expects the defence to be, and otherwise marches on the nearest lair or city (anybody's, other independent cities included) within 14 squares of one of its cities, or goes home; it also builds a bigger party. A city it conquers becomes its own: the original's rule, and not task P33's "a new independent city" (`TASKS-DONE.md`), which stays a planned change. When no city can raise a party, the monsters' clock gets 15 (as the original).
  - *Monsters.* The monsters' clock runs only while an intact lair with guards of a realm other than Life exists. At 50 - 5 x difficulty (from turn 50) a random such lair on a landmass with a wizard's city is chosen, and a stack of its realm bought with a budget of `(Random(d+1) + Random(d+1)) * turn / 5` (halved on a landmass with a computer wizard's city and none of the human's) raids from it (task 829): the stack appears as new units of the monsters' player on the first free square beside the lair and awaits orders (`MonstersRaided`); the lair's guards stay hiding where they are and nobody has to learn them anew. A lair with no free square beside it is passed over.
  - *The roaming monsters* (`f4x_ai::monster`, the monsters' jobs in the standard turn of their own `Ai`: `dispatch::moves`): a stack next to a city attacks it when it is as strong as the defence it expects (an empty city is walked into); next to an empty stand it settles in it; otherwise it heads for the nearest stand or city it knows and is strong enough for, and scouts when it knows none. A stand is empty when it is an intact lair with no guards, or a cleared node or tower nobody holds (`World::vacant_zone`): the stack arriving there stops on the site, hiding, as its guards (`Lair.intact` again, with a new hoard made from their cost).
  - *A city the monsters win* (`World::rampage_city`, after `Rampage_Combat_City`): it keeps its owner but loses citizens and buildings (the toll counts 40 more damage than the battle did: the original adds 50 percent to both); half of the time, never for a wizard's fortress, it is razed instead and the two dearest kinds of the monsters settle in a `ruins` site on its square with the city's share of its owner's gold as the hoard. The monsters are gone from the map either way (the original's "disappear into the wilderness"). Monsters never hold a city.
  - *Messages.* `RaidersRaised`, `MonstersRaided`, `MonstersSettled` and `CityRampaged` are news lines in the log where the human has explored (`log.*`), and the Combat results scroll has a line for a rampage, ruins and raiders (`combat.*`, results 666 to 668; `--results rampage|ruins|raiders`). Battles of these attackers against the human are fought by the human: the host passes `[HUMAN]` to `play_neutrals_for` and gets the attacks back.
- The settings `world.lairs_enabled` and `world.heroes_enabled` (tasks 587, 586): without lairs a map has no encounter sites and no monsters roam; without heroes and items a hoard holds neither an item nor a prisoner (`docs/game-settings.md`).

## Apparent strength

Not in the original. Whenever a site gets a new set of guards (a new world, a lair added later,
monsters that settle in it or hold a ruined city), it is also given what the guards **look** to be
worth (`feature::lair::apparent_strength`, kept as `Lair::apparent` and in saves): their strength
(`Rules::unit_worth`, the measured rating) times one of the percentages of `apparent_percent` in `lairs.ron`,
each as likely. The percentage follows from the square and the guards, so it draws from no stream
of the game; a save from before the number was kept gets it when loaded. Guards that die in a
failed assault do not change it. The computer player judges a site it has explored by it until it
knows the guards (`PlayerView::lair_apparent`, `f4x-ai` `site.rs`). The client does not show it yet
(task 851).

## Patch 1.50 (settings `stronger_lairs` and `treasure_patch_150`)

Source: the wiki's Encounter Zone article (`reference/wiki/Encounter Zone ...html`, sections "Encounter
Zone Budgets", "Primary Creatures", "Treasure Budget", "Treasure Types") and the 1.50 release notes
(001, 013, 015 to 025). Both switches are off in v1.31 and in v1.6 (the community patch reverses
the budgets and the treasure). The numbers are in `lairs.ron`, `patch_150`; the code reads them
through `LairStyle` (`f4x_def::rules::lair`), which the new-game setup takes from the two settings.

**Stronger lairs** (`stronger_lairs`). What changes: the budget of a tower and of strong and weak
encounter sites (nodes keep theirs); the primary divisor, which is `Random(6)` (not 4), and at most
six of the first kind; the divisor of the second kind, nine less the first kind (not ten); the
creature costs of the lairs' guards (11 units: Gorgons 600, Cockatrices 300, Giant Spiders 225,
Earth Elemental 150, Phantom Warriors 50, Air Elemental 200, Phantom Beast 325, Guardian Spirit 75,
Demon 125, Night Stalker 200, Werewolves 300), which makes the costs of a realm all different so
that the units with equal costs, which could never be a primary guard, can be one; and the share of
the budget the guards get by difficulty level, 25, 50, 75, 100, 125, 150 percent for Intro, Easy,
Average, Hard, Extreme, Impossible (the setting `lair_guard_percent` is not read).

- *Budgets.* The article gives only ranges for the patch (towers 700 to 3,050; weak sites 30 to 600
  on Arcanus and 900 on Myrror; strong sites 300 to 4,250 and 4,750). The steps are those that
  fit them: tower `650 + 50 x Random(48)`, weak `30 x Random(20)` and `30 x Random(30)`, strong
  `250 + 50 x Random(80)` and `250 + 50 x Random(90)`. A different formula with the same ranges
  would give other averages; replace the numbers in `lairs.ron` if the patch's code is found.
- *Costs.* The article lists the costs of a realm in order, not by unit. The Night Stalker and the
  Werewolves, both 250 in 1.31, are 200 and 300 in some order; this is a guess (Night Stalker 200).
  The costs change only the guards of new lairs, not the units' own cost, and not the monsters a
  rampage buys (`threat/monster.rs` keeps the 1.31 costs).

**Patch treasure** (`treasure_patch_150`, `fill_hoard_150`). The hoard's value is the guards' full
cost (the second kind at 100 percent, not 50), times 100 percent on Arcanus and 125 on Myrror (towers
count as Arcanus), plus 75: nothing random and no reverse of the difficulty. (The article says the
patch's code adds only 30, so a site can be empty; the notes say 75, which is used.) The table is of
15: gold 3, mana 3, item 3, prisoner 1, spell 4, book or retort 1. Gold is `50 x Random(20)` and mana
`40 x Random(20)`, at most what is left, and cost exactly what they give; an item is worth
`100 + 100 x Random(50)` at most what is left and is made at up to 120 percent of that; a prisoner
costs 400; a spell of rarity r costs `150 r r`, there is one at most and the rolls do not add up; a
book or retort costs 800 (two picks from 2,000 left), 44 percent of the rolls for it are thrown
back, and it takes the place of a spell but no longer clears the gold, mana, items and prisoner. A
tower rolls a spell first, without the 100 discount, and has none when it cannot afford the rarity.
Not done: letting a prisoner be freed with a full stack of nine (the notes' 021 is about the
cost), and the 1.51 fix of the empty sites.

- A hiding guard is no target of a spell aimed at one unit (`TargetError::Hiding`) until a spell shows the units on its square (Nature's Eye, Nature Awareness); a spell aimed at the square works on it like on any unit there. The random events pass hiding units by. The monsters' player keeps a ledger record of each unit that leaves it, like any player.
- The treasure goes to whoever beats the last monster on the square, a garrison that holds the site included (`overland_aftermath` collects it), and a site its monsters have left pays out on arrival.
