# Hotkeys

The client follows the original's keys; **extra** marks our additions. Letter keys ignore case.

## Main screen

| Key | Action |
|---|---|
| F1 to F9 | Surveyor, Cartographer, Apprentice, History, Diplomat (in place of the Astrologer; also R), Chancellor, Tax Collector, Grand Vizier, Mirror |
| F10, Ctrl-L | quick-save, quick-load (**extra**) |
| N or Enter | next turn |
| G or Esc | game menu |
| S, A, M, I | spells, army list, magic, advisor menu |
| P, Tab | show the other plane |
| D, W, B, C, Q/U | clear orders, next idle stack, build outpost or road (also meld), centre, unselect |
| arrows, numpad | move the stack (or scroll with none selected, or with Shift) |
| F / Shift+F, V / Shift+V | step through stacks and cities (**extra**) |
| K, L then 1 to 8 | save and recall a map place (**extra**) |
| Ctrl+Q | quit without saving (**extra**) |
| Ctrl-Z, T, Page Down, `+`/`-`, backquote | undo, balance farmers, next units of a big stack, zoom, console (**extra**) |

## Other screens

| Screen | Keys |
|---|---|
| City | B buy, C change production, O or Esc close; production: C, O, Esc |
| Lists (city, army) | U, D, Esc |
| Unit view | O, D dismiss, arrows, Esc |
| Magic, spell book | A alchemy; F, B pages; Esc |
| Advisors, information screens | N next, C close, Esc |
| Chancellor's scroll | Esc, Enter or click closes; arrows, U, D, wheel scroll |
| Settings | click to flip; O, Enter or Esc save and leave |
| Custom settings, score options | arrows change the tab; the wheel, Page Up and Page Down scroll a long list; Enter takes, Esc goes back |
| Hire, after a city, lair, main menu | H or A; R raze, N keep; Y, N; C, L, N, H, Q |
| Battle | S spell, W wait, D or Space done, U info, A auto, F flee, Esc cancel; Tab next unit, E or Enter end turn (**extra**) |

## Changing the map's keys

`crates/f4x-client/content/hotkeys.ron` lists the keys of each action (`end_turn`, `move_left`, `quick_save`,
...): `"Key"`, `"Ctrl+Key"`, `"Shift+Key"`, `"Alt+Key"` (Ctrl is Cmd on a Mac and must match exactly).

- Copy an action's line into `settings/hotkeys.ron` to change it; an empty list disables it. Unknown names are
  reported and the shipped keys used. A mod's file goes between the two.
- Two actions may share a key; where a plain key and its Shift form differ, the code checks Shift first.
- Keys inside dialogs and battles are not in the file (`game_menu`, `quick_save`, `quick_load` also work in
  battle).
- Help topic 900 writes `{key:action}` and shows the keys in force.
