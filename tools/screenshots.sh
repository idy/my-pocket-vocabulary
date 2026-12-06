#!/bin/sh
# tools/screenshots.sh: captures the Store screenshots from a desktop build,
# in the Chinese UI, into store/screenshots, and exports sample portrait A4
# worksheets into samples/. It starts from an empty save folder, downloads
# Super Minds Level 1 from the online catalogue (set WORDBOOK_CATALOG to use
# another), chooses Unit 1, then replays button presses for each shot. A
# separate simulated history folder captures review.png, mistakes.png,
# print.png and the mistakes A4 PDF without changing the zero-history shots.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo build --locked
out=$root/store/screenshots
samples=$root/samples
save=$(mktemp -d)
trap 'rm -rf "$save"' EXIT
stage="$save/out"
mkdir -p "$out" "$samples" "$stage" "$save/card" "$save/hist"

# Mock gizlet print CLI so print.png displays a ready printer status without needing hardware.
mock_cli="$save/mock-gizlet"
cat >"$mock_cli" <<'EOF'
#!/bin/sh
case "$1 $2" in
  "print printers")
    printf '%s' '[{"name":"Canon TS3480","uri":"ipp://canon.local/ipp/print","default":true,"status":"ready","message":""}]'
    ;;
  *)
    exit 1
    ;;
esac
EOF
chmod +x "$mock_cli"

run() {
    GIZLET_SAVE_DIR="$1" WORDBOOK_TF2="$save/card" GIZLET_LANG=zh-CN WORDBOOK_SEED=7 \
        GIZLET_CLI="$mock_cli" WORDBOOK_PRINT_OUT="${4:-}" \
        WORDBOOK_SCRIPT="$3" WORDBOOK_CAPTURE="$2" ./target/debug/wordbook
}
shot() {
    run "$save" "$stage/$1.png" "$2" ""
}

# Fetch the catalogue first, so the presses below find the screens they expect.
run "$save" "$save/sync.png" "wait:25"
if [ ! -d "$save/card/lingo/en/cambridge/super-minds/1" ]; then
    run "$save" "$save/sync.png" "wait:40"
fi
[ -d "$save/card/lingo/en/cambridge/super-minds/1" ] || { echo "the catalogue did not arrive" >&2; exit 1; }
# From the start page: English, Cambridge English, Super Minds, Level 1.
to_level="A wait:1 Right wait:0.8 A wait:1 A wait:1 Down A wait:1.2"
# Download the whole book from its first row; resume once if the network is slow.
shot units "wait:2 $to_level A wait:45"
if [ ! -f "$save/card/lingo/en/cambridge/super-minds/1/u09/.pocket-installed" ]; then
    shot units "wait:2 $to_level A wait:60"
fi
[ -f "$save/card/lingo/en/cambridge/super-minds/1/u01/.pocket-installed" ] || { echo "Super Minds 1 Unit 1 did not finish downloading" >&2; exit 1; }
[ -f "$save/card/lingo/en/cambridge/super-minds/1/u09/.pocket-installed" ] || { echo "Super Minds 1 book did not finish downloading" >&2; exit 1; }
# Unit 1 becomes the unit to continue (4 mode cards, zero history).
shot unit "wait:2 $to_level Down A wait:1.5"
[ -f "$save/settings.ini" ] || { echo "settings.ini was not written by Unit 1 selection" >&2; exit 1; }
shot start "wait:1.5"
shot carousel "wait:1 Right wait:0.6 A wait:1 Right wait:0.6 A wait:1.5"
shot listen "wait:1 A wait:1 A wait:2.5"
# Learn card with natural phonics (`notebook`: compound split + magic-e arc + oo vowel team).
shot learn "wait:1 A wait:1 Right A wait:0.6 Right Right Right Right Right Right Right wait:1.2"
# Two letters typed with hints.
shot practice "wait:1 A wait:1 Right Right A wait:1.2 X A wait:0.5 X A wait:1"

# Export normal Unit 1 portrait A4 picture worksheet PDF via WORDBOOK_PRINT_OUT.
run "$save" "$save/print-unit-done.png" "wait:1 A wait:1 Y wait:1 A wait:1.5" "$save/unit-worksheet.pdf"
[ -s "$save/unit-worksheet.pdf" ] || { echo "unit worksheet PDF was not exported" >&2; exit 1; }

# Build a separate simulated multi-day history save folder so zero-history shots above stay untouched.
cp "$save/settings.ini" "$save/hist/settings.ini"
python3 - "$save/card/lingo/en/cambridge/super-minds/1/u01/lesson.json" "$save/hist/history.jsonl" <<'PY'
import json, sys, time
lesson = json.load(open(sys.argv[1], encoding="utf-8"))
entries = lesson["entries"]
lid = lesson["id"]
now = int(time.time())
utc_off = -time.altzone if (time.localtime().tm_isdst and time.daylight) else -time.timezone
today = (now + utc_off) // 86400
rows = []
def add(day_off, idx, g, m="practice"):
    w = entries[idx % len(entries)]
    d = today + day_off
    rows.append({"t": now + day_off * 86400, "d": d, "id": w["id"], "l": lid, "s": "spell", "g": g, "m": m})
# Multi-day lapses (notebook x3, pencil x2, rubber x2, pencil case x1 box 1, ruler x1) + un-downloaded record.
if len(entries) >= 8:
    add(-4, 7, "again")
    add(-3, 7, "again")
    add(-1, 7, "again")
    add(-3, 5, "again")
    add(-1, 5, "again")
    add(-3, 3, "again")
    add(-2, 3, "again")
    add(-2, 4, "again")
    add(-2, 4, "good", "mistakes")
    add(-2, 0, "again")
    add(-3, 2, "good")
    add(-3, 8, "good")
rows.append({"t": now - 86400, "d": today - 1, "id": "en.ghost.undownloaded", "l": "missing/u99", "s": "spell", "g": "again", "m": "practice"})
with open(sys.argv[2], "w", encoding="utf-8") as f:
    for r in rows:
        f.write(json.dumps(r, ensure_ascii=False) + "\n")
PY

# From simulated history Start page: Continue(0), Review today(1), Mistakes(2).
run "$save/hist" "$stage/review.png" "wait:1 Right wait:0.5 A wait:1.5" ""
run "$save/hist" "$stage/mistakes.png" "wait:1 Right Right wait:0.5 A wait:1.5" ""
run "$save/hist" "$stage/print.png" "wait:1 A wait:1 Y wait:1.5" ""

# Export Mistakes Book portrait A4 worksheet PDF via WORDBOOK_PRINT_OUT.
run "$save/hist" "$save/print-mistakes-done.png" "wait:1 Right Right wait:0.5 A wait:1 Y wait:1 A wait:1.5" "$save/mistakes-worksheet.pdf"
[ -s "$save/mistakes-worksheet.pdf" ] || { echo "mistakes worksheet PDF was not exported" >&2; exit 1; }

cp "$stage"/*.png "$out/"
cp "$save/unit-worksheet.pdf" "$save/mistakes-worksheet.pdf" "$samples/"
echo "$out"
echo "$samples"
