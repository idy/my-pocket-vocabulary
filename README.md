# My Pocket Vocabulary · 我的口袋单词本

My Pocket Vocabulary is a Gizlet app for children learning the words of their textbook, one unit at a time. Each lesson first teaches its new words on cards, then tests every word in a new order. Only test answers reach the memory curve, which brings words back before they are forgotten. Badges, streaks and experience keep it fun. It never goes online.

<p align="center">
  <img src="store/screenshots/home.png" width="48%" alt="Home: today's review and the next lesson">&nbsp;
  <img src="store/screenshots/learn.png" width="48%" alt="A new word's card">
  <br>
  <img src="store/screenshots/quiz.png" width="48%" alt="A test question">&nbsp;
  <img src="store/screenshots/result.png" width="48%" alt="A lesson's result">
</p>

## Features

- **Home in three panels**, slid with left and right: Achievements (the streak as a badge to show off), Learn (today's review and the next lesson) and Studying (the unit, what to practise, the memory curve and new words a day).
- **Learn, then test.** New words are shown one card at a time with their picture, sound, meaning and example. The test that follows asks every word of the lesson, shuffled: picture to word, sound to picture, word to meaning, sentence gap and spelling from letter tiles. A wrong answer shows the right one and the word returns three questions later.
- **Memory curves**: Ebbinghaus, Leitner boxes, SM-2 or Cram, kept per skill (hear, meaning, spell, use). Changing the curve recounts the whole history.
- **12 badges**, shown full screen when earned.
- **Word lists** in the [lesson format](docs/lesson-format.md): the app ships PEP English Grade 3, Unit 4, and reads more units from the TF2 card.

## Controls

| Handheld | Keyboard | Does |
| --- | --- | --- |
| D-pad | Arrows or WASD | Move; left and right slide home and turn cards |
| A | Enter, K or Space | Start, choose, place a letter |
| B | Escape, J or Backspace | Back, delete a letter, leave a lesson; quits from home |
| X | I or Tab | Hint a letter when spelling |
| Y | U | Hear the word again |
| L / R | Q / E | Slide home |
| Volume | `-` / `=` | Volume |

`GIZLET_SWAP_AB=1` swaps A and B, as the Launcher does.

## Build and run

Needs Rust 1.88 or newer. Recordings play through GStreamer when it is installed; without it the app runs silently.

| Command | Does |
| --- | --- |
| `./scripts/dev.sh run` | Opens the desktop window |
| `./scripts/dev.sh test` | Runs the unit tests without raylib, then builds the UI |
| `./scripts/dev.sh package` | Writes the `.gzl` package to `dist/`; needs zig and `GIZLET_RAYLIB_LIB` (see `scripts/package.sh`) |
| `tools/screenshots.sh` | Recaptures `store/screenshots` |

`GIZLET_SAVE_DIR` sets the save folder (default `./save`) and `GIZLET_LANG` the language. For checks without a person, `WORDBOOK_SCRIPT` replays button presses, `WORDBOOK_CAPTURE` saves the screen when they end, `WORDBOOK_RIGHT=1` answers right, `WORDBOOK_SEED` fixes the shuffles and `WORDBOOK_DAY_OFFSET` moves today.

## Key files

| Path | Holds |
| --- | --- |
| `src/curve.rs`, `src/progress.rs` | Memory curves and the append-only answer history, `history.jsonl` |
| `src/game.rs` | Choosing words, asking them and grading answers |
| `src/stats.rs`, `src/badges.rs` | Experience, combos, lessons and badges, `stats.json` |
| `src/lesson.rs` | Reading lessons |
| `src/ui/` | The screens: `home.rs`, `level.rs` (a lesson), `badges.rs`, `sheet.rs` |
| `assets/` | Fonts, badge pictures and the built-in unit |
| `gizlet.toml`, `store/` | The Store listing |
