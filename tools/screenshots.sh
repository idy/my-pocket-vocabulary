#!/bin/sh
# tools/screenshots.sh: captures the Store screenshots from a desktop build,
# in the Chinese UI, into store/screenshots. It starts from an empty save
# folder, downloads Super Minds Level 1 from the online catalogue (set
# WORDBOOK_CATALOG to use another), chooses Unit 1, then replays button
# presses for each shot. Set GIZLET_FONT_DIR to a Runtime's share/fonts for
# Gizlet Sans, as on the handheld; without it rayui's bundled faces are used.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo build --locked
out=$root/store/screenshots
save=$(mktemp -d)
trap 'rm -rf "$save"' EXIT
mkdir -p "$out" "$save/card"
run() {
    GIZLET_SAVE_DIR="$save" WORDBOOK_TF2="$save/card" GIZLET_LANG=zh-CN WORDBOOK_SEED=7 \
        WORDBOOK_SCRIPT="$2" WORDBOOK_CAPTURE="$1" ./target/debug/wordbook
}
shot() {
    run "$out/$1.png" "$2"
}
# Fetch the catalogue first, so the presses below find the screens they expect.
run "$save/sync.png" "wait:15"
[ -d "$save/card/lingo/en/cambridge/super-minds/1" ] || { echo "the catalogue did not arrive" >&2; exit 1; }
# From the start page: English, Cambridge English, Super Minds, Level 1.
to_level="A wait:1 Right wait:0.8 A wait:1 A wait:1 Down A wait:1.2"
# Download the whole book from its first row.
shot units "wait:2 $to_level A wait:30"
# Unit 1 becomes the unit to continue.
shot unit "wait:2 $to_level Down A wait:1.5"
shot start "wait:1.5"
shot carousel "wait:1 Right wait:0.6 A wait:1 Right wait:0.6 A wait:1.5"
shot listen "wait:1 A wait:1 A wait:2.5"
shot learn "wait:1 A wait:1 Right A wait:1.5"
# Two letters typed with hints.
shot practice "wait:1 A wait:1 Right Right A wait:1.2 X A wait:0.5 X A wait:1"
echo "$out"
