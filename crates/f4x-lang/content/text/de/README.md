# Deutsch (Entwurf)

**Not reviewed** by a native speaker yet; that is needed before it counts as finished.

- Whole: every message, name, event sentence and help topic of the game and of its mods has its German
  (`crates/f4x-lang/tests/it/german.rs` checks it, and that marks and numbers are those of the English). A new
  English text needs its German in the same change.
- Every noun carries its gender (`Masculine`, `Feminine`, `Neuter`) or `plural: true`, and the article and case forms
  (`def`, `def_acc`, `def_dat`, `def_gen`, `a`, ...) the sentences ask for.
- The proper names (wizards, rivals, heroes, cities) have no German file: they are the same in every language.
- A base name that a version mod changes stands in the mod's own `text/de/name/`, as in English.
- Style: the player is "du". Bereich = realm, Kraft = power, Feld = square, Runde = turn, Fabelwesen = fantastic
  creature, Trupp = stack, Wahlpunkte = picks, Talent = retort, Hort = lair, Volk = race. Decimals have a comma.
