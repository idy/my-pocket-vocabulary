# My Pocket Vocabulary · 我的口袋单词本

My Pocket Vocabulary is a Gizlet app for children learning the words of their textbook, one unit at a time. They pick the language they are learning, then the series, textbook, book and unit, and build mastery across four modes — listening on repeat, natural phonics cards, spelling on a small keyboard, and 5-box spaced memory review — plus a dedicated Mistakes Book and printable portrait A4 picture worksheets. Textbooks come from an online catalogue at [pocketlibrary.cc](https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json), made from [idy/lingo](https://github.com/idy/lingo); a book or a single unit downloads to the handheld and is used offline from then on.

<p align="center">
  <img src="store/screenshots/start.png" width="48%" alt="The start page: continue the unit being learned, or pick a language">&nbsp;
  <img src="store/screenshots/carousel.png" width="48%" alt="Textbooks as a row of covers that turns in 3D">
  <br>
  <img src="store/screenshots/unit.png" width="48%" alt="A unit and its four modes">&nbsp;
  <img src="store/screenshots/learn.png" width="48%" alt="Learning a word with natural phonics">
  <br>
  <img src="store/screenshots/mistakes.png" width="48%" alt="The Mistakes Book with phonics preview">&nbsp;
  <img src="store/screenshots/print.png" width="48%" alt="Portrait A4 picture worksheet print dialog">
</p>

## Features

- **Browse like the textbook.** The start page offers Continue, optional Review today and Mistakes Book tiles (whenever due or missed words exist), and the languages; below them come series, textbooks, books and units, as the catalogue lays them out. A level with a single choice is skipped.
- **Download a book or a unit.** A book downloads as one pack, a unit on its own. Every file is checked against the catalogue before it is used, an interrupted download fetches only the units still missing, and a new edition of a book downloads only that book.
- **Listen** reads the word once and its example once per round. After 3 rounds it moves to the next word, looping through the unit. Press X to choose 1, 2, 3 or 5 rounds, turn examples off or set a sleep timer. After 8 seconds without a press the screen turns off and the sound goes on. Hold A to unlock.
- **Learn with Phonics** shows a card per word with its picture, meaning, example and translation, and reads the word. English cards display automatic natural phonics (compound-root splitting, syllable dots, color-coded vowel teams, digraphs, curved magic-e arcs, and rule chips), with A toggling between phonics and whole-word views (Chinese cards keep A for next card).
- **Practise** reads a word and shows its picture and meaning; it is spelt on a 10-key keyboard holding its letters and look-alike decoys (12 keys for words with more than 8 different letters). Chinese is practised character by character.
- **Memory Review & Mistakes Book.** Spelling records in `history.jsonl` drive a 5-box Leitner spaced-repetition schedule (`1 / 2 / 4 / 7 / 15` days) and a dedicated Mistakes Book (`lapses > 0 && box < 2`, cleared after spelling cleanly across two separate days). Review and Mistakes strictly isolate languages via `L/R` scopes so English and Chinese keyboards never mix.
- **Print Portrait A4 Worksheets.** Press Y on any downloaded unit or in the Mistakes Book to preview and print a portrait A4 (`210 × 297 mm`, 2 columns × 5 rows) worksheet through Gizlet OS `gizlet print` (or save PDF into `worksheets/` offline). English sheets stay strictly picture-only with 4-line staves and no Chinese; Chinese sheets print pinyin (or a blanked meaning fallback) above teal tianzige grids.

## Controls

| Handheld | Keyboard | Does |
| --- | --- | --- |
| D-pad / Left stick | Arrows, W A S D | Move; left and right choose cards, modes and keys |
| A | Space, Enter, K | Open, download, start, press key, toggle phonics (English Learn); pause in Listen; hold to unlock |
| B | Backspace, J | Back; quits from the start page |
| X | I | Textbooks at this unit; Listen settings; hint when spelling; read example in Learn; phonics cards in Mistakes; cancel print |
| Y | U | Hear the word again; print worksheet on Unit or Mistakes screen |
| L / R | Q / E | Previous and next unit; switch language/book scope in Review and Mistakes; page through lists |
| Volume | `-` / `=` | Volume |

Controls are read through [gizlet-device-input](https://github.com/gizlet/device-input): `GIZLET_INPUT_CONFIG` sets a custom mapping (Escape, Tab, F1–F12 and modifiers are reserved for the system), and when no mapping file is set `GIZLET_SWAP_AB=1` swaps controller A and B, as the Launcher does.

## Build and run

Needs Rust 1.88 or newer. Recordings play through GStreamer when it is installed; without it the app runs silently. Text is drawn with [rayui](https://github.com/gizlet/rayui)'s fonts: Gizlet Sans from `GIZLET_FONT_DIR` on Gizlet OS, else the faces rayui embeds.

| Command | Does |
| --- | --- |
| `./scripts/dev.sh run` | Opens the desktop window |
| `./scripts/dev.sh test` | Runs the unit tests without raylib, then builds the UI |
| `./scripts/dev.sh package` | Writes the `.gzl` package to `dist/`; needs zig and `GIZLET_RAYLIB_LIB` (see `scripts/package.sh`) |
| `tools/screenshots.sh` | Recaptures `store/screenshots` from the online catalogue and exports sample portrait A4 PDFs into `samples/` |

The Store package targets Gizlet OS ARM64 (lite) and uses its GStreamer runtime for textbook audio. Every push to `main` publishes `<version>-dev.<run number>` to the dev channel. Tag a commit on `main` with `v<version>` to publish a stable release.

| Variable | Sets |
| --- | --- |
| `GIZLET_SAVE_DIR` | The save folder (default `./save`): settings, `history.jsonl`, `seen.jsonl`, `worksheets/`, and `library/` when there is no TF2 card |
| `GIZLET_LANG` | The interface language |
| `GIZLET_CLI` | Path to the `gizlet` CLI binary for wireless printing (defaults to `gizlet` on `PATH`) |
| `WORDBOOK_PRINT_OUT` | Export generated worksheet PDFs directly to this path on desktop without submitting to a printer |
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
| `src/lesson.rs` | Reading a unit's `lesson.json` (including optional `phonics`, `pinyin`, `dictation`); format in [docs/lesson-format.md](docs/lesson-format.md) |
| `src/phonics.rs` | Deterministic English phonics splitter (compound roots, syllables, vowel teams, digraphs, magic e, rule chips) |
| `src/memory.rs` | 5-box Leitner spaced repetition, Mistakes Book rules, and cached downloaded sense-ID index |
| `src/practice.rs`, `src/progress.rs` | The spelling keyboard and rounds; append-only `history.jsonl` (`practice`/`review`/`mistakes`) and `seen.jsonl` |
| `src/worksheet.rs`, `src/print.rs` | Portrait A4 PDF worksheet generator (`ab_glyph` multi-tier font fallback) and async `gizlet print` client |
| `src/art.rs` | Smooth shapes, shadows and covers drawn in memory |
| `src/ui/` | The screens: `start.rs`, `browse.rs`, `unit.rs`, `listen.rs` and `lock.rs`, `learn.rs`, `practice.rs`, `review.rs`, `mistakes.rs`, `print.rs`; `text.rs` draws with rayui's fonts |
| `gizlet.toml`, `store/` | The Store listing |
