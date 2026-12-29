# Player-facing text

`crates/f4x-lang` holds the loader (`Texts`, `Names`) and the files in `content/text/<lang>/`. Every message the
player reads comes from them by key; code holds no sentence. This is what makes another language possible.

## Files and keys

- A key is `area.name` and lives in `area.ron`, unique over all files; about 100 entries per file.
- `client_settings.ron` names the language; `en` is the fallback. The start menu's **Language** lists the
  folders of `text/` by their `language.name`; the choice is kept in `settings/language.txt`.

## Entries

```ron
{
    "spell.dispelled": "{spell} has been dispelled.",
    "city.units": (count: "n", zero: "no units", one: "{n} unit", other: "{n} units"),
    "create.gender_hint": (gender: "wizard", masculine: "Tab: he", feminine: "Tab: she", neuter: "Tab: they"),
}
```

- `{name}` a value; `{{` `}}` braces; `{@gold}` a symbol (`fonts.md`); `{#mana}` a resource's abbreviation.
- `count` picks by the language's plural rule (`other` required); `gender` by the named argument's gender;
  `pick` chooses one of `lines`. Forms nest.
- Lists (`Args::list`) join by `list.ron`.
- Names of rules things are **terms** (text, gender, plural, cases, `short`). Code passes
  `Args::term("unit", names.unit_term(num))`, never a finished string. `{unit:dat_pl}` picks a form (missing
  forms print the text), `{unit:short}` the short name, `{x:a}` / `{x:A}` the article, `{x:Def}` capitalised.
  `plural: true` lets a `number` choice word a plural noun. A unit's name is always the whole name, race
  included.

## In code

`App::text(key)`, `App::text_with(key, &Args::new().text(..).count(..))`, or `Content::texts.get`. An unwritten
key prints as itself. Write a key as one string literal. `f4x-client/tests/it/text.rs` checks that keys exist
and are used, areas match files, no sentence is in client code, and names are passed as terms. Console and test
output are not player-facing.

## Outside the message files

- `name/word.ron`: words sentences put in (city size, month, ore), asked with `Names::word`.
- `name/`: one file per table (`unit`, `spell`, `building`, `race`, `realm`, `resource`, `ability`, `item`,
  `item_power`, `terrain`, `feature`, `wizard`, `level_path`, `hero`, `rival`, `city`), keyed by number (realm
  and resource by enum). A missing entry is English; a missing English one or an unknown number is an error.
- `hero`, `rival` and `city` lists go into `new_game` as a `NameBundle`; the game stores plain strings, and a
  typed name is kept as typed.
- `message/event_texts.ron`: random event sentences, by event and voice.
- Data-built text (item names, event filler words) is kept as parts and keys.

## Help topics

`help/help.ron`, one topic per index. A screen area names its topic in `help_screens.ron`; a rules row names
its own with `help: Some(index)`. A test keeps every link pointing at a topic with text. Units have none.
Folder by folder from the game up to the last mod, the English topics are read and then the language's: a topic the
language lacks shows in English, and a mod's English topic stands over the game's German one.

## German

Whole for the game and every mod (`crates/f4x-lang/content/text/de/README.md`, `mods/<name>/text/de`). A new English
message, name or topic needs its German in the same change: `f4x-lang/tests/it/german.rs` fails without it, and when
the marks or numbers of a topic differ.

**Buildings**: the topic holds the flavor (one short sentence, no numbers) and, after a `\n`, only what no number of
the rules says. What the building gives (`effect.ron`) and requires (`production.ron`) is written from the rules in play
by `f4x-client/src/building_help.rs`, so a mod that changes a building needs no new text. The other topics name their
numbers in the text; `help_with_numbers_behind_it_names_them` compares them with the rules of the game and of every mod.
