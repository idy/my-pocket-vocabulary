# My Pocket Vocabulary

A Gizlet app for children to learn a textbook unit's words: learn on cards, then test, with a memory curve. Setup, controls and key files are in [README.md](README.md).

## Commands

Run from the repository root. `./scripts/dev.sh test` must pass before each commit. Also run `./scripts/dev.sh package` after changing the build, packaging, assets or `gizlet.toml`, and `tools/screenshots.sh` after changing what a screenshot shows.

## Gizlet rules

- `gizlet.toml` follows the [format specification](https://github.com/gizlet/gizlet/blob/main/docs/gizlet-toml.md). Keep `id`, the package target and the save layout compatible with released versions.
- A changed `version` on `main` publishes a Store release through CI. Change it only for an agreed release.
- Design for the R36S: 640×480, every screen usable with the D-pad, A and B, with keyboard equivalents. Confirm and back follow `GIZLET_SWAP_AB`.
- Keep saves under `GIZLET_SAVE_DIR`; choose text from `GIZLET_LANG` through `src/i18n.rs`, in both languages.
- Ship only what may be redistributed, recorded in `ASSETS.md`.

## Project rules

- Learning cards never write to the history; only test answers do.
- `history.jsonl` is append-only and never drops a record. Sense IDs from `lesson.json` key the progress.
- The style is D, bright: white page, flat colour blocks, solid buttons with a darker edge. Colours live in `src/ui/canvas.rs`.
- Keep `docs/lesson-format.md` in step with `src/lesson.rs`.
