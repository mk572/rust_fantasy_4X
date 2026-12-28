# Community patch 1.6

What the mod `community_patch` takes from the programs (`MAGIC.EXE`, `WIZARDS.EXE` of the 1.6 folder), read in their
code; the patch notes and the change history (`whatsnew.pdf`) explain it, but the program decides. The index of a level is 0 (Easy) to 4 (Impossible). The AI table
and the other figures of the levels are explained in the mod's `rules_settings.ron`.

- **Land sizes:** 300, 500, 800, 1200 and 1600 squares for both planes. **Magic:** the nodes at 0.5x to 2.5x.
  A new game starts at Normal, Small land and 1.0x.
- **Lairs:** the guards' budget times (index + 2) / 4, the hoard times 4 / (index + 2). The first kind takes at most
  the budget over Random(6) and six creatures, the second what is left over Random(9 - number of the first). What a creature
  costs is its `lair_cost`. The kind with the dearer creature is named first, and is the one a scout sees.
- **Hoards:** a tower's spell gets less rare until the hoard can pay it. A further spell in a hoard makes the first one rarer:
  its price is given back, and the rarest that can be paid is taken. A book or retort takes the whole hoard and is two
  picks if that was worth 2,000 or more; with the 1.51 rules two picks cost 1,600.
- **Neutral cities:** 1 + Random(4) citizens at Easy; from Normal on 2 + Random(4), or for one in five
  1 + Random(10). Buildings and garrison are the original's.
- **Raiders and monsters:** a raid is (index + 1) / 6 of the troops, two thirds of that on the land of a computer wizard's fortress; monsters roam from turn 50.

The generator reads per-plane numbers from `WORLDGEN.SET`. The patch does not ship that file, so the mod follows the
defaults in the program. Other values would switch on neutral cities that grow with the level, more ranged units in their
garrisons and another order of buildings.

## Options

"Patch features" of the program, chosen for a new game on the Custom screen; off by default there and here:

- "Revolting Raiders" (`revolting_raiders`): two more in a party, but until turn 80 only its part of 80 turns; no smaller parties on
  Myrror before turn 200; after a raid the clock starts at 12. Without it raiders are those of 1.31.
- "Monsters Gone Wild" (`monsters_gone_wild`): monsters from turn 40, and their clock keeps its count until then; two and a half times
  the budget (doubled, and the turn over 4 and not 5), all of it on a computer wizard's land too; they are bought down to
  a rest of 20. Without it monsters are those of 1.31.
- "v1.51 Treasure" (`stronger_lairs` and `treasure_patch_150`).

The numbers are in `threat` of the base's `rules.ron`.

Neutral cities also stop growing by level in the program; ours do not, because a neutral race plays to win.
