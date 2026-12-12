# My Pocket Vocabulary · 我的口袋单词本

My Pocket Vocabulary is a Gizlet app for children learning the words of their textbook, one unit at a time. They pick the language they are learning, then the series, textbook, book and unit, and learn its new words three ways — listening on repeat, natural phonics cards and spelling on a small keyboard. A 5-box spaced memory schedules every spelled word, and each day the start page's Review today brings back the words that are due; missed words gather in a Mistakes Book, and units and mistakes print as portrait A4 picture worksheets. Textbooks come from an online catalogue at [pocketlibrary.cc](https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json), made from [idy/lingo](https://github.com/idy/lingo); a book or a single unit downloads to the handheld and is used offline from then on.

<p align="center">
  <img src="store/screenshots/start.png" width="48%" alt="The start page: Review today, Continue, the Mistakes Book and the languages">&nbsp;
  <img src="store/screenshots/unit.png" width="48%" alt="A unit: Listen, Learn and Practice, its pictures ringed by each word's level">
  <br>
  <img src="store/screenshots/learn.png" width="48%" alt="Learning a word with natural phonics">&nbsp;
  <img src="store/screenshots/review.png" width="48%" alt="Review today: spelling the words that are due, mistakes first">
  <br>
  <img src="store/screenshots/mistakes.png" width="48%" alt="The Mistakes Book with phonics preview">&nbsp;
  <img src="store/screenshots/print.png" width="48%" alt="Portrait A4 picture worksheet print dialog">
</p>

## Features

- **Start with today.** The start page's tiles come in a fixed order and stay once shown: Review today (from the first spelled word on), Continue with the unit being learned, the Mistakes Book (from the first mistake on), then the languages. The app opens on Review today when words are due, else on Continue. The top right counts the words mastered.
- **Browse like the textbook.** Below each language come series, textbooks, books and units, as the catalogue lays them out. A level with a single choice is skipped. A unit with spelled words shows a small four-colour bar of its words' levels.
- **Download a book or a unit.** A book downloads as one pack, a unit on its own. Every file is checked against the catalogue before it is used, an interrupted download fetches only the units still missing, and a new edition of a book downloads only that book.
- **Listen** reads the word once and its example once per round. After 3 rounds it moves to the next word, looping through the unit. Press X to choose 1, 2, 3 or 5 rounds, turn examples off or set a sleep timer. After 8 seconds without a press the screen turns off and the sound goes on. Hold A to unlock.
- **Learn with Phonics** shows a card per word with its picture, meaning, example and translation, and reads the word. English cards display automatic natural phonics (compound-root splitting, syllable dots, color-coded vowel teams, digraphs, curved magic-e arcs, and rule chips), with A toggling between phonics and whole-word views (Chinese cards keep A for next card).
- **Practise** reads a word and shows its picture and meaning; it is spelt on a 10-key keyboard holding its letters and look-alike decoys (12 keys for words with more than 8 different letters). Chinese is practised character by character. The result page says how many missed words were added to Review today.
- **One level per word.** Spelling records in `history.jsonl` replay into a 5-box Leitner schedule (`1 / 2 / 4 / 7 / 15` days, at most one box a day), which gives every word one level: new, learning, mistake or mastered (box 4 and up). A unit's page shows its three modes, its pictures ringed in their level's colour and a line counting each level; the unit holds no review of its own.
- **Review today** is the one place old words are spelled again: every downloaded word that is due, in rounds of 12 with the lowest boxes and mistakes first. A word missed today drops to box 0 and returns in the next round. Once nothing is due the tile turns green and shows how many words come tomorrow.
- **Mistakes Book.** A word missed on the day it is first spelled just comes back that day; missed on a later day, it becomes a mistake (`lapses > 0 && box < 2`) until it is spelled right on two separate days in Review today. The book shows the words with their phonics, opens them as cards with A and prints them with Y. Review today and the Mistakes Book strictly isolate languages via `L/R` scopes so English and Chinese keyboards never mix.
- **Print Portrait A4 Worksheets.** Press Y on any downloaded unit or in the Mistakes Book to preview and print a portrait A4 (`210 × 297 mm`, 2 columns × 5 rows) worksheet through Gizlet OS `gizlet print` (or save PDF into `worksheets/` offline). English sheets stay strictly picture-only with 4-line staves and no Chinese; Chinese sheets print pinyin (or a blanked meaning fallback) above teal tianzige grids.

## Downloads and profile data

Profiles on a device share the official textbooks and jackets in `$GIZLET_SHARED_DIR/library/lingo/` and font caches in `$GIZLET_SHARED_DIR/cache/fonts/`. On first use, the app moves existing official textbooks into the shared folder and fills gaps in books already there. If the launcher omits `GIZLET_SHARED_DIR` or `WORDBOOK_CATALOG` selects a custom catalogue, content stays in the profile's save folder. Each profile keeps its own history, settings and worksheets.

On Gizlet OS with the system download service, shared downloads can continue after you leave the app. Reopening the app picks up completed units and ongoing downloads. On other systems downloads run inside the app.

## Controls

| Handheld | Keyboard | Does |
| --- | --- | --- |
| D-pad / Left stick | Arrows, W A S D | Move; left and right choose cards, modes and keys |
| A | Space, Enter, K | Open, download, start, press key, toggle phonics (English Learn), phonics cards in Mistakes; pause in Listen; hold to unlock |
| B | Backspace, J | Back; quits from the start page |
| X | I | Textbooks at this unit; Listen settings; hint when spelling; read example in Learn; cancel print |
| Y | U | Hear the word again; print worksheet on Unit or Mistakes screen |
| L / R | Q / E | Previous and next unit; switch language/book scope in Review today and Mistakes; page through lists |
| Volume | `-` / `=` | Volume |

Controls are read through [gizlet-device-input](https://github.com/gizlet/device-input): `GIZLET_INPUT_CONFIG` sets a custom mapping (Escape, Tab, F1–F12 and modifiers are reserved for the system), and when no mapping file is set `GIZLET_SWAP_AB=1` swaps controller A and B, as the Launcher does.

## Supported platforms

| Platform | Target | Tier | Notes |
| --- | --- | --- | --- |
| Gizlet OS handhelds (R36S, R36MAX2) | `aarch64-unknown-linux-gnu` | `lite` | DRM/KMS via Gizlet runtime 1 (`libraylib.so`, GStreamer audio, Gizlet Sans font, `gizlet print`) |
| macOS (Apple silicon) | `aarch64-apple-darwin` | `full` | Native HiDPI window, built-in raylib (`raudio`) MP3 audio, system CJK fonts for A4 PDF export |
| macOS (Intel) | `x86_64-apple-darwin` | `full` | Cross-compiled on macOS; same desktop feature set |
| Windows x64 | `x86_64-pc-windows-msvc` | `full` | Static MSVC CRT (no redistributable needed), native HiDPI, built-in `raudio` MP3 audio, Windows timezone & fonts |

- **Why there is no web (`wasm32-unknown-emscripten`) package:** My Pocket Vocabulary ships no word lists and downloads textbooks, pictures, and MP3 recordings at run time from `https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json` into a persistent local library folder. The gizlet.io web player runs inside a sandboxed frame with `default-src 'self' data: blob:` CSP, which blocks those external catalogue and textbook downloads.

## Build and run

Needs Rust 1.88 or newer. On desktop builds (macOS, Windows, Linux), MP3/WAV/OGG/QOA word and example recordings play natively through raylib's built-in `raudio` (`miniaudio` + `dr_mp3`) on a dedicated background thread with automatic 8-second idle device close (falling back to GStreamer for any other format). On Gizlet OS, recordings prefer Runtime 1's GStreamer and fall back to `raudio`. Text is drawn with [rayui](https://github.com/gizlet/rayui)'s fonts: Gizlet Sans from `GIZLET_FONT_DIR` on Gizlet OS, else the faces rayui embeds.

| Command | Does |
| --- | --- |
| `./scripts/dev.sh run` | Opens the resizable, HiDPI desktop window |
| `./scripts/dev.sh build` | Builds the local debug executable using `Cargo.lock` |
| `./scripts/dev.sh test` | Runs library tests (`--no-default-features`) and UI unit tests (`--bin wordbook`) |
| `./scripts/dev.sh package [TARGET...]` | Writes `.gzl` packages to `dist/` (defaults to `aarch64-unknown-linux-gnu`, or pass `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`) |
| `tools/screenshots.sh` | Recaptures `1024×768` `store/screenshots` from the online catalogue and exports sample portrait A4 PDFs into `samples/` |

- **Gizlet OS packaging:** needs Python 3.11+ (or `uv`, or `PYTHON`), `zig`, target `aarch64-unknown-linux-gnu`, and `GIZLET_RAYLIB_LIB` pointing at Runtime 1's `libraylib.so` (see `scripts/package.sh`).
- **macOS packaging:** run `./scripts/dev.sh package aarch64-apple-darwin x86_64-apple-darwin` on macOS after `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Windows packaging:** run `./scripts/dev.sh package x86_64-pc-windows-msvc` on Windows with Visual Studio C++ tools, CMake, LLVM (`LIBCLANG_PATH`), and Python 3.11+ (`PYTHON=python`).

Every push to `main` publishes `<version>-dev.<run number>` across all four targets to the Store's dev channel. Tag a commit on `main` with `v<version>` to publish a stable release.

| Variable | Sets |
| --- | --- |
| `GIZLET_SAVE_DIR` | The profile's save folder (default `./save`) for `settings.ini`, `history.jsonl`, `seen.jsonl` and `worksheets/` |
| `GIZLET_SHARED_DIR` | The launcher's device-wide content folder for this app's official catalogue |
| `GIZLET_LANG` | The interface language |
| `GIZLET_CLI` | Path to the `gizlet` CLI binary for wireless printing and system downloads (defaults to `gizlet` on `PATH`) |
| `WORDBOOK_PRINT_OUT` | Export generated worksheet PDFs directly to this path on desktop without submitting to a printer |
| `WORDBOOK_CATALOG` | Override the online HTTP(S) catalogue URL instead of `https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json` |
| `WORDBOOK_SCRIPT`, `WORDBOOK_CAPTURE` | Button presses to replay, and where to save the screen when they end. A scripted run draws in a hidden window that never takes focus, stays silent, and ignores real keys |
| `WORDBOOK_MUTE` | Set to `1` to mute playback without opening an audio device |
| `WORDBOOK_PROFILE` | Label for per-frame draw/vertex/CPU profiling logged on exit |
| `WORDBOOK_SEED` | Fixes the shuffles |
| `WORDBOOK_WINDOW` | The desktop window size, such as `1024x768` or `1280x720` (default `800x600`). On Gizlet OS the app takes the panel's size |

## Key files

| Path | Holds |
| --- | --- |
| `src/catalog.rs` | Syncing the catalogue and downloading books and units, powered by [my-pocket-core](https://github.com/idy/my-pocket-core) |
| `src/tree.rs` | The downloaded folders as language, series, textbook, book and unit |
| `src/lesson.rs` | Reading a unit's `lesson.json` (including optional `phonics`, `pinyin`, `dictation`); format in [docs/lesson-format.md](docs/lesson-format.md) |
| `src/phonics.rs` | Deterministic English phonics splitter (compound roots, syllables, vowel teams, digraphs, magic e, rule chips) |
| `src/memory.rs` | 5-box Leitner spaced repetition, the four word levels and their counts, Mistakes Book rules, and cached downloaded sense-ID index |
| `src/practice.rs`, `src/progress.rs` | The spelling keyboard and rounds; append-only `history.jsonl` (`practice`/`review`; 0.3's `mistakes` records still replay) and `seen.jsonl` |
| `src/worksheet.rs`, `src/print.rs` | Portrait A4 PDF worksheet generator (`ab_glyph` multi-tier font fallback) and async `gizlet print` client |
| `src/art.rs` | Smooth shapes, shadows and covers drawn in memory |
| `src/ui/` | The screens: `start.rs`, `browse.rs`, `unit.rs`, `listen.rs` and `lock.rs`, `learn.rs`, `practice.rs`, `review.rs`, `mistakes.rs`, `print.rs`; `text.rs` draws with rayui's fonts |
| `gizlet.toml`, `store/` | The Store listing |
