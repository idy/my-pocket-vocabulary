#!/bin/sh
# tools/screenshots.sh: captures the Store screenshots from a desktop build,
# with the built-in unit and the Chinese UI, into store/screenshots. Each
# shot replays button presses; WORDBOOK_RIGHT=1 answers every question right.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo build --locked
out=store/screenshots
mkdir -p "$out"
shot() {
    GIZLET_SAVE_DIR="$1" GIZLET_LANG=zh-CN WORDBOOK_SEED=7 WORDBOOK_RIGHT=1 \
        WORDBOOK_SCRIPT="$3" WORDBOOK_CAPTURE="$out/$2.png" ./target/debug/wordbook
}
# A opens the lesson, five more turn the cards, then A to the ready page and A to the test.
learn="Down A A A A A A A A"
# Then each question: A answers, A goes on.
answers="A A A A A A A A A A A A"
shot "$(mktemp -d)" learn "Down A A"
shot "$(mktemp -d)" quiz "$learn wait:0.3"
shot "$(mktemp -d)" result "$learn $answers wait:1.5"
played=$(mktemp -d)
shot "$played" badge "$learn $answers wait:1 A wait:1.2"
shot "$played" home "wait:0.5"
shot "$played" studying "Right wait:0.6"
shot "$played" achievements "Left wait:0.6"
echo "$out"
