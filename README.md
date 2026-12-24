# rust_fantasy_4X

**Version: 0.2.0**

This game is a reimplementation of the 1993 Microprose game Master of Magic in Rust.
It's a 4X strategy game where the player takes the role of a wizard who controls cities 
and armies and casts powerful, world-breaking spells, with the goal of defeating their
enemies through either conquest or casting the Spell of Mastery.

The game follows the original game rules and imports its graphics and sound assets.
It does not use any of the original code (which was in Borland C++).

There are a number of changes and improvements:

- Fully moddable
- Fully open source
- Fully localizable (replacing hardcoded text with fonts)
- Choose between the original game's last release version (1.3), the community patch, the popular Caster of Magic and Warlord mods, or your own mods.
- The AI plays by the same rules as the human: AI players take their own turns, they use the full diplomacy rules among each other, they don't ignore fog of war.
- The game rules never prescribe AI player action.
- Independent cities play by the full player rules and you can ally them or declare war.
- Removed restrictions: you can hire more than six heroes, put more than four items into the armory, produce more than 255 gold in one city ... You can even allow more than nine units per square in the settings.
- Roland MT-32 synthesizer sound (better than Soundblaster)

References:
- Design: [`docs/design.md`](docs/design.md), rules layer: [`docs/ecs-structure.md`](docs/ecs-structure.md) section 4, map: [`docs/game-flow.md`](docs/game-flow.md) section 10, game flow: [`docs/game-flow.md`](docs/game-flow.md), state storage and ECS: [`docs/ecs-structure.md`](docs/ecs-structure.md), all screens of the original and their status: [`docs/screen_list.md`](docs/screen_list.md), the original's hotkeys: [`docs/hotkeys.md`](docs/hotkeys.md)
- Modding: a mod is a folder of `.ron` files and assets, no code: [`docs/modding.md`](docs/modding.md), the list of what a mod may use [`docs/modding-reference.md`](docs/modding-reference.md), working examples in `mods/`; `f4x-tools mod new <id>` starts one.
- Local-only original assets and data: [`docs/local-assets.md`](docs/local-assets.md), art extraction, palettes and fonts: [`docs/extract-art.md`](docs/extract-art.md), sound and music catalogue: [`docs/sound.md`](docs/sound.md)

