# Changing the map's keys

The original's keys and the client's defaults are compared in `hotkeys.md`.

The keys of the overland map are not in the code: `crates/f4x-client/content/hotkeys.ron` lists, for each action
(`end_turn`, `move_left`, `quick_save`, ...), the keys that do it. `crates/f4x-client/src/hotkeys.rs`
reads it.

- **Format:** a map from the action's name to a list of keys, each `"Key"`, `"Ctrl+Key"`,
  `"Shift+Key"` or `"Alt+Key"`. Ctrl is Control, or Cmd on a Mac, and must be held exactly when the
  key names it (so `M` and `Ctrl+M` are different keys). The file's header lists the key names.
- **Changing a key:** copy the action's line into `settings/hotkeys.ron` (the player's own). The base
  is the shipped file; the player's file replaces the keys of the actions it names. An empty list
  turns an action's key off.
  An unknown action or key name is reported on start-up and the shipped keys are used.
- **Shared keys:** the arrows are in `move_*` and `scroll_*`: with a stack selected they move it, with
  nothing selected (or Shift held) they scroll the map. Two other actions on one key both fire. A key and the same key with Shift (`F` and `Shift+F`) are two keys, but a plain chord also matches while Shift is held, so the code that handles a pair checks the Shift one first (`find_previous_army` before `find_next_army`).
- **What is not in the file:** the keys of a screen's own boxes (Enter and Escape in a question, the
  arrows in a list, the letters of a screen's buttons) and the battle's keys stay where they are.
- **In a battle:** `game_menu`, `quick_save` and `quick_load` work on the battle screen too (task 867); the
  battle's own keys (`S`, `W`, `A`, `R`, `U`, `F`, `D`, `E`, Tab, Enter, Space) do not use the file, so a
  key moved there may also do a battle's thing.
- **Help:** the Keys topic (`crates/f4x-lang/content/text/en/help/help.ron`, topic 900, shown with the Game button's help) writes
  `{key:action}` where a key goes, and the pop-up fills in the keys in force, so it follows a change.
  Other help topics can do the same.
- F1 is the Surveyor like F2 to F9 are the other advisors; there is no key list on the map any more.
- The development keys for a new map and the next race are gone; the console's `new` does both
  (`new <seed> race=<id>`).
