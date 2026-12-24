# Content policy: what is a setting, what happens when it is wrong

The game ships a complete rule set in data files; a user mods it by layering files; every problem with a
setting is reported to the player and has exactly one outcome.

## R1. Where values live
Every game value (number, list, name, switch) is in a data file; Rust holds no tuning number. Layers: mods
over the shipped folder, and what a mod omits comes from below, never from Rust. A field has no
`#[serde(default)]` unless declared optional.

## R2. What may be optional
Only where absence has a meaning that is not a tunable number: an empty list, map or name; `None`; a flag off;
an added amount of 0; effect-rule parts (passive, always, on this); no extra `DamageTraits` or bonuses; a
setting an old save lacks (from the player's default, else the content's level). Everything else is required.
`c5_coupling.rs` keeps the code free of other defaults.

## R3. When content is checked
At start (parse, ranges, references, uniqueness, couplings with code) and at game load (settings in range,
content fingerprint).

## R4. Issues
A load returns content and a list of `ContentIssue { file, at, kind, detail, outcome }`, all collected.
Kinds: missing, unreadable, corrupt, wrong type, out of range, dangling, duplicate, unknown key, conflict.
`f4x-def` returns data, never sentences; the text is a client text key.

## R5. Outcomes
**Refuse** (the default): no content; the client lists the issues with a Quit button, a save load returns to
the menu. **Degrade**: the game plays without the element and says so.

## R6. Degradable elements
One row at a time: ready-made wizards (`wizards.ron`), help topics and pictures, premade items. A row something
else refers to is Refuse. A drop never renumbers. A corrupt whole file is Refuse. The save records what was
played without.

## R7. Mods
The client loads the mod layers and reports issues with the layer the file came from (`modding.md`).

## R8. Fail loud
No load goes through `unwrap_or_default`, `.ok()` or a quiet fallback. `Default` on a content type is the empty
value for a game with no content yet (tests only).
