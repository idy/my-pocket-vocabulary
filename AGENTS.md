# My Pocket Vocabulary

A Gizlet app for children to learn their textbook's words, unit by unit: textbooks from an online catalogue at pocketlibrary.cc, made by idy/lingo, three modes per unit (Listen, Learn with English phonics, Practise), Review today on the start page for what is due each day, a Mistakes Book, and portrait A4 printable worksheets via `gizlet print`. Setup, controls and key files are in [README.md](README.md).

## Commands

Run from the repository root. `./scripts/dev.sh test` must pass before each commit. Also run `./scripts/dev.sh package` after changing the build, packaging, assets or `gizlet.toml`, and `tools/screenshots.sh` after changing what a screenshot shows.

## Gizlet rules

- `gizlet.toml` follows the [format specification](https://github.com/gizlet/gizlet/blob/main/docs/gizlet-toml.md). Keep `id`, the package target and the save layout compatible with released versions. The Store checks its limits only at release: a control's `action` is at most 60 characters, the description at most 500.
- Every push to `main` publishes `<version>-dev.<run number>` to the Store’s dev channel. To publish a stable release, tag a commit on `main` with `v<version>`, then open a pull request to raise `version`. Keep `version` in `gizlet.toml` plain, without a `-` or `+` suffix.
- Design for Gizlet handhelds and desktop Launchers: read the viewport every frame via `Canvas::now()` (640×480 on R36S, 1024×768 on R36MAX2, resizable HiDPI windows on macOS and Windows), expand full-bleed backgrounds, headers, lists, carousels and hint bars across wide windows without pillarboxes, and check 640×480, 1024×768 and a wide desktop window before releasing. Every screen must be usable with D-pad, A and B, with keyboard equivalents through `gizlet-device-input` (`GIZLET_INPUT_CONFIG` and `GIZLET_SWAP_AB`).
- Keep `history.jsonl`, `seen.jsonl`, `settings.ini` and `worksheets/` under `GIZLET_SAVE_DIR`. Resolve `Library::open` once at startup. Use its `base` for `cache/fonts/` and its `root` for `library/lingo/`, including `.book-covers/`. Only the official URL can use `GIZLET_SHARED_DIR`. Custom catalogues and launchers without a shared directory use the save folder. Choose text from `GIZLET_LANG` through `src/i18n.rs`, in both languages.
- Ship only what may be redistributed, recorded in `ASSETS.md`.

## Project rules

- The app ships no word lists. Textbook content comes from idy/lingo through `https://pocketlibrary.cc/my-pocket-vocabulary/pocket-dir.json`; fix content there, not here.
- Downloading and catalogue syncing are shared with My Pocket Library through `idy/my-pocket-core` (`my_pocket_core::catalog`). Bind `Downloads::start_for_root` to the selected textbook root and rebuild the tree and sense index at startup and on `settled` and `finished` changes. Use a unit only after every file matches the catalogue's SHA-256 and its `.pocket-installed` stamp is written. Syncing never deletes what is downloaded.
- The levels come from the catalogue: never hard-code series, textbooks or how many levels there are. A level with one choice is skipped.
- Only Practice and Review today ask for spelling. Listen, Learn and the Mistakes Book never write to the history; spelling rounds append one record per word's first try (`m: "practice" | "review"`; 0.3's `"mistakes"` records still replay).
- `history.jsonl` and `seen.jsonl` are append-only and never drop a record. Sense IDs from `lesson.json` key the progress; `src/memory.rs` replays `spell` records into 5 Leitner boxes and each word's one level (new, learning, mistake, mastered). Every progress number on screen counts these levels or due dates; a miss on the day a word is first spelled is not a lapse.
- Scripted runs (`WORDBOOK_SCRIPT`) open a hidden window that never takes focus; keep it that way so screenshots and checks do not interrupt the person at the computer.
- The look follows the approved web prototype: a white page, shaded colour blocks with a darker edge, a white gap and a colour ring round the chosen tile, and the 3D carousel of My Pocket Library. Colours and the batched procedural `ShapeAtlas` (`RL_QUADS`, staying well under Mali-G31's 3,500-vertex 60 FPS redline) live in `src/ui/canvas.rs`; cover artwork is composed through `src/art.rs`.
- Audio playback uses GStreamer first on Gizlet OS (`feature = "gizlet-os"`) and raylib's built-in `raudio` background thread (`src/ui/audio.rs`) first on desktop builds (macOS / Windows / Linux), with automatic 8-second idle device close and complete silence during `WORDBOOK_SCRIPT` / `WORDBOOK_MUTE=1` runs.
- Text is drawn with rayui's fonts through `src/ui/text.rs` (Gizlet Sans on Gizlet OS); sizes are em sizes, as in the prototype's CSS. Printable PDFs in `src/worksheet.rs` use `ab_glyph` with `$GIZLET_FONT_DIR` → macOS/Windows/Linux system fonts → Helvetica fallback. Do not bundle fonts.
- All `gizlet print` CLI calls (`printers`, `submit`, `status`, `cancel`) must run asynchronously on background threads (`src/print.rs`) and handle both string and `{"stopped": "..."}` object statuses.
- Keep `docs/lesson-format.md` in step with `src/lesson.rs`, `src/tree.rs` and `src/catalog.rs`.
- Last synced with `gizlet/skill` (`gizlet-dev`) commit `cc8d1f6`.
