# My Pocket Vocabulary · 我的口袋单词本

My Pocket Vocabulary is a Gizlet app for children learning the words of their textbook, one unit at a time. They pick the language they are learning, then the series, textbook, book and unit, and learn its words three ways: listening on repeat, cards, and spelling on a small keyboard. Textbooks come from an online catalogue at [pocketlibrary.cc](https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json), made from [idy/lingo](https://github.com/idy/lingo); a book or a single unit downloads to the handheld and is used offline from then on.

<p align="center">
  <img src="store/screenshots/start.png" width="48%" alt="The start page: continue the unit being learned, or pick a language">&nbsp;
  <img src="store/screenshots/carousel.png" width="48%" alt="Textbooks as a row of covers that turns in 3D">
  <br>
  <img src="store/screenshots/unit.png" width="48%" alt="A unit and its three modes">&nbsp;
  <img src="store/screenshots/practice.png" width="48%" alt="Spelling a word on the small keyboard">
</p>

## Features

- **Browse like the textbook.** The start page offers Continue and the languages; below them come series, textbooks, books and units, as the catalogue lays them out. A level with a single choice is skipped. Series and textbooks are covers in a row that turns in 3D; books and units are lists beside the cover.
- **Download a book or a unit.** A book downloads as one pack, a unit on its own. Every file is checked against the catalogue before it is used, an interrupted download fetches only the units still missing, and a new edition of a book downloads only that book.
- **Listen** reads the word once and its example once per round. After 3 rounds it moves to the next word, looping through the unit. Press X to choose 1, 2, 3 or 5 rounds, turn examples off or set a sleep timer. Words without a recorded example play on their own. After 8 seconds without a press the screen turns off and the sound goes on. Hold A to unlock.
- **Learn** shows a card per word, with its picture, meaning, example and translation, and reads the word.
- **Practise** reads a word and shows its picture and meaning; it is spelt on a 10-key keyboard holding its letters and look-alike decoys (12 keys for words with more than 8 different letters). Chinese is practised character by character. A word spelt right the first time is learned; slips and hints bring a word back a few words later.

## Controls

| Handheld | Keyboard | Does |
| --- | --- | --- |
| D-pad / Left stick | Arrows, W A S D | Move; left and right choose cards, modes and keys |
| A | Space, Enter, K | Open, download, start, press a key; pause in Listen; hold to unlock |
| B | Backspace, J | Back; quits from the start page |
| X | I | Textbooks at this unit; Listen settings; a hint when spelling; read the example in Learn |
| Y | U | Hear the word again |
| L / R | Q / E | Previous and next unit; page through lists |
| Volume | `-` / `=` | Volume |

Controls are read through [gizlet-device-input](https://github.com/gizlet/device-input): `GIZLET_INPUT_CONFIG` sets a custom mapping (Escape, Tab, F1–F12 and modifiers are reserved for the system), and when no mapping file is set `GIZLET_SWAP_AB=1` swaps controller A and B, as the Launcher does.

## Build and run

Needs Rust 1.88 or newer. Recordings play through GStreamer when it is installed; without it the app runs silently. Text is drawn with [rayui](https://github.com/gizlet/rayui)'s fonts: Gizlet Sans from `GIZLET_FONT_DIR` on Gizlet OS, else the faces rayui embeds.

| Command | Does |
| --- | --- |
| `./scripts/dev.sh run` | Opens the desktop window |
| `./scripts/dev.sh test` | Runs the unit tests without raylib, then builds the UI |
| `./scripts/dev.sh package` | Writes the `.gzl` package to `dist/`; needs zig and `GIZLET_RAYLIB_LIB` (see `scripts/package.sh`) |
| `tools/screenshots.sh` | Recaptures `store/screenshots` from the online catalogue |

The Store package targets Gizlet OS ARM64 (lite) and uses its GStreamer runtime for textbook audio. Every push to `main` publishes `<version>-dev.<run number>` to the dev channel. Tag a commit on `main` with `v<version>` to publish a stable release.

| Variable | Sets |
| --- | --- |
| `GIZLET_SAVE_DIR` | The save folder (default `./save`): settings, `history.jsonl`, `seen.jsonl`, and `library/` when there is no TF2 card |
| `GIZLET_LANG` | The interface language |
| `WORDBOOK_CATALOG` | Another catalogue than `https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json`; `file://` works |
| `WORDBOOK_TF2` | The TF2 card's folder, instead of looking for it |
| `WORDBOOK_SCRIPT`, `WORDBOOK_CAPTURE` | Button presses to replay, and where to save the screen when they end. A scripted run opens without focus and ignores the real keys |
| `WORDBOOK_SEED` | Fixes the shuffles |
| `WORDBOOK_WINDOW` | The desktop window size, such as `1280x960`. On Gizlet OS the app takes the panel's size |

## Key files

| Path | Holds |
| --- | --- |
| `src/catalog.rs` | Syncing the catalogue and downloading books and units, adapted from My Pocket Library's `online.rs` |
| `src/tree.rs` | The downloaded folders as language, series, textbook, book and unit |
| `src/lesson.rs` | Reading a unit's `lesson.json`; the format is in [docs/lesson-format.md](docs/lesson-format.md) |
| `src/practice.rs`, `src/progress.rs` | The spelling keyboard and rounds; what is learned and seen, appended to `history.jsonl` and `seen.jsonl` |
| `src/art.rs` | Smooth shapes, shadows and covers drawn in memory |
| `src/ui/` | The screens: `start.rs`, `browse.rs` (carousel and lists), `unit.rs`, `listen.rs` and `lock.rs`, `learn.rs`, `practice.rs`; `text.rs` draws with rayui's fonts |
| `gizlet.toml`, `store/` | The Store listing |
