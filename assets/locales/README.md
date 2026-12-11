# Translations

FluffyFrame's interface text lives in this folder, one JSON file per language. The language is picked in **Settings › Appearance › Language** and applies immediately.

| File | Language |
|---|---|
| `uk.json` | Українська |
| `de.json` | Deutsch |
| `es.json` | Español |
| `fr.json` | Français |
| `it.json` | Italiano |
| `pl.json` | Polski |
| `pt.json` | Português (Brasil) |
| `ru.json` | Русский |
| `tr.json` | Türkçe |
| `ja.json` | 日本語 |
| `ko.json` | 한국어 |
| `zh-Hans.json` | 简体中文 |
| `zh-Hant.json` | 繁體中文 |

These are the game's languages, except Thai. Game terms in each file follow the game's own wording (its `dict.<code>.json`, see below).

English is the source language and has no file: the English text in the code is the key for every entry.

## File format

A locale file is a JSON object of **sections**, each mapping English text to its translation:

```json
{
  "Mastery": {
    "Mastered": "Освоєно",
    "Level {}/{}": "Рівень {}/{}"
  },
  "Game: planets and regions": {
    "Mars": "Марс"
  }
}
```

Sections only make entries easier to find. They are grouped by where the text shows (`Inventory`, `Settings`, `World: Bounties`…). **Common** holds text used in several places. The **Game:** sections hold names from the game data. The app ignores sections when it loads the file.

### Placeholders

`{}` marks a value the app fills in, in order. When your language needs them in another order, number them from 0:

```json
"Baro is at {} and leaves in {}.": "Через {1} Баро покине {0}."
```

Keep every placeholder, and keep leading and trailing spaces: some buttons are padded with them.

### Plurals

Text with a count is either a single string or a list of plural forms. The number and order of forms depend on the language's plural rule, which is set in `src/i18n.rs`:

| Rule | Languages | Forms |
|---|---|---|
| one / other | English, German, Spanish, Italian | `["1 item", "{} items"]` |
| one (0, 1) / other | French, Brazilian Portuguese | `["{} objet", "{} objets"]` |
| one / few / many | Ukrainian, Russian | `["{} предмет", "{} предмети", "{} предметів"]` |
| one / few / many (1 only) | Polish | `["{} przedmiot", "{} przedmioty", "{} przedmiotów"]` |
| none | Turkish, Japanese, Korean, Chinese | a single string: `"{} 個のアイテム"` |

```json
"{} offers": ["{} пропозиція", "{} пропозиції", "{} пропозицій"]
```

### Missing entries

Anything a locale doesn't have shows in English, so a partial translation still works.

## Adding a language

1. Copy `uk.json` to `<code>.json` (e.g. `nl.json`). It already lists every string, grouped by section.
2. Translate the values. Keep the keys (the English text) as they are.
3. Add your language to `LOCALES` in `src/i18n.rs`: its code, its name in that language, the file, and a plural rule (add one if none fits).
4. Run `cargo test`. It fails if your file is missing a string from the app, has one the app no longer uses, or lists a string in two sections.

## Adding text to the app

Wrap display text in the code with:

- `tr("Text")` for plain text;
- `trf("Text with {}", &[&value])` for text with values;
- `trn("{} item", "{} items", n, &[&n])` for counted text (the entry is keyed by the plural form);
- `tkey("Text")` for text that is also data, translated where it's shown with `tr(value)`.

Then add the new strings to every locale file, in the section of the view that shows them, and run `cargo test`.

## Fonts

Each script has a bundled fallback font, set up in `src/theme.rs`: Latin Extended (`barlow-latin-ext-*`, `rajdhani-latin-ext-*`), Cyrillic (`golos-*`, `exo2-*`) and Noto Sans for Japanese, Korean and both Chinese scripts (`noto-sans-*-400.ttf`, one weight).

The CJK fonts hold only the characters their locale files use. **After changing `ja.json`, `ko.json`, `zh-Hans.json` or `zh-Hant.json`, rerun `assets/fonts/subset_fonts.py`** (it says how to get the upstream fonts). `cargo test` fails if a translation uses a character no bundled font has.

## Item names from DE's export

DE publishes its public export in each game language (`index_<code>.txt.lzma`; `zh` is Simplified Chinese, `tc` Traditional). At start and on a language change the app reads the item manifests of the interface language's export, cached under `cache/export/` like the English ones, and shows item, mod, arcane, relic and resource names and Warframe abilities in that language in every view and overlay. Searches find items by either their English or their translated name. The export names no blueprints or sets, so those are "{} Blueprint" and "{} Set" from the locale file around the translated name. The table is built by `ItemDb::translated_names` and wins over WFCD's text below.

## Game text from WFCD

World state text is not in these files. At start and on a language change the app reads WFCD's API (`https://api.warframestat.us/<endpoint>/?language=<code>`, which serves [warframe-worldstate-data](https://github.com/WFCD/warframe-worldstate-data)) for the interface language and keeps the responses in its cache folder (`cache/wfcd-api/`) for a week, using an older copy when the API can't be reached and shows it in place of the English: node and relay names, mission types, factions, syndicates, fissure tiers, sortie bosses and modifiers, Archimedea deviations and risks, Nightwave acts, archon shard colours and stats, and the item names WFCD lists (Baro's stock, invasion and alert rewards, the Circuit, Steel Path offers). It wins over a locale file's own game terms; those remain for what WFCD lacks, offline, and for languages it doesn't have: Japanese and Traditional Chinese (WFCD's `zh` is mostly Simplified, so it serves `zh-Hans`). Text the bundled fonts can't draw stays in English. The table is built in `crates/fluffyframe-core/src/services/wfcd_text.rs`.

WFCD's translations are community-kept: some are missing (left in English), abbreviated or out of date. Fix them upstream rather than here.

## What is not translated yet

Other game data from DE's English export stays in English:

- **Item text**: descriptions and mod stats in the item window, modular items (kitguns, zaws, amps) named after their parts, and the Helminth's own abilities.
- **Riven stats**: stat names on rivens, in the Riven Finder and in the Calculator (Critical Chance, Multishot…).

The community export the app already reads (warframe-public-export-plus) ships DE's own translations as `dict.<code>.json`, so these could follow the game's official wording later.

Game terms are a choice for each language. The files other than Ukrainian take them from those dictionaries. The Ukrainian file keeps trading terms (WTS, WTB) and some proper names in English, and uses the game's official names where they exist.
