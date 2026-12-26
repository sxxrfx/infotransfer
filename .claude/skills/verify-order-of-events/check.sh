#!/bin/sh
# Checks the promise in SKILL.md: sh .claude/skills/verify-order-of-events/check.sh [MaxActs]
# Both models have to hold, each has to fail without any one of its guards, and
# the tests of the real code have to pass.
here=$(cd "$(dirname "$0")" && pwd)
jar=${TLA_JAR:-$HOME/.cache/tla/tla2tools-1.7.4.jar}
[ -f "$jar" ] || { echo "TLC is missing. SKILL.md says where to get it."; exit 2; }
cd "$here" || exit 2
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
bad=0

since=$(sed -n 's/^Sync commit: `\(.*\)`.*/\1/p' SKILL.md)
files=$(sed -n 's/^| `\([a-z/._]*\)` |.*/\1/p' SKILL.md)
changed=$(cd "$here/../../.." && git diff --stat "$since" -- $files)
[ -z "$changed" ] || printf 'The code changed after the sync commit %s. Read "After a change" in SKILL.md.\n%s\n\n' "$since" "$changed"

model() {
    java -XX:+UseParallelGC -Xmx1g -cp "$jar" tlc2.TLC -workers 2 -metadir "$out/$1.states" -config "$out/$1.cfg" "$2" > "$out/$1.txt" 2>&1
}
sed "s/MaxActs = .*/MaxActs = ${1:-4}/" Reading.cfg > "$out/Reading.cfg"
cp Copies.cfg "$out/Copies.cfg"
model Reading Reading &
reading=$!
model Copies Copies &
copies=$!

# Three things done by the user are enough to break a promise without a guard. Four at a time, to leave the Mac some room.
guards="$(sed -n 's/^  \([A-Z][A-Za-z]*\) = TRUE$/\1/p' Reading.cfg Copies.cfg)"
turn_off() {
    for guard in "$@"; do
        spec=$(grep -l "$guard = TRUE" Reading.cfg Copies.cfg)
        sed "s/$guard = TRUE/$guard = FALSE/;s/MaxActs = .*/MaxActs = 3/" "$spec" > "$out/$guard.cfg"
        model "$guard" "${spec%.cfg}"
    done
}
others=""
for lane in 0 1 2; do
    turn_off $(echo "$guards" | awk "NR % 3 == $lane") &
    others="$others $!"
done
wait $reading $copies
for name in Reading Copies; do
    if grep -q "No error has been found" "$out/$name.txt"; then
        echo "holds   $name, $(sed -n 's/.*generated, \(.*\) distinct states found, 0.*/\1/p' "$out/$name.txt" | tail -1) states"
    else
        bad=1
        cp "$out/$name.txt" "${TMPDIR:-/tmp}/$name.txt"
        echo "BROKEN  $name: $(grep -m1 "^Error" "$out/$name.txt") All of it is in ${TMPDIR:-/tmp}/$name.txt"
    fi
done
wait $others
for guard in $guards; do
    found=$(grep -m1 -E "Invariant .* is violated|Temporal properties were violated" "$out/$guard.txt")
    if [ -n "$found" ]; then
        echo "fails   without $guard, as it should. $found"
    else
        bad=1
        cp "$out/$guard.txt" "${TMPDIR:-/tmp}/$guard.txt"
        if grep -q "No error has been found" "$out/$guard.txt"; then
            echo "WRONG   nothing fails without $guard, so the model no longer checks it"
        else
            echo "UNKNOWN TLC did not finish without $guard. All it said is in ${TMPDIR:-/tmp}/$guard.txt"
        fi
    fi
done

cd "$here/../../.." || exit 2
for test in the_rules_hold_for_anyone a_tap_is_ready_before a_tap_that_pauses_before stop_is_silent_at_once an_output_that_never_starts it_never_says_reading a_stop_beats of_copies_that; do
    cargo test --quiet --lib "$test" > "$out/test.txt" 2>&1
    if grep -q " 1 passed" "$out/test.txt"; then
        echo "passes  $test"
    else
        bad=1
        echo "BROKEN  $test"
        grep -E "^error|panicked|seed|never" -A1 "$out/test.txt" | head -8
    fi
done
exit $bad
