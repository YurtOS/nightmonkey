#!/usr/bin/env bash
# usage: EXPECT_SHIFT=N scripts/nochange-gate.sh OLD_BUILD NEW_BUILD OUT_DIR MODE MANIFEST [NOMIR [TABLES]]
# OLD_BUILD, NEW_BUILD and OUT_DIR may not have a .. component.
# The no-change gate: every program of MANIFEST runs on two builds, and its facts dump,
# its output and its --dump-mir text must be equal. Run from the repository root.
# Exit 0: every program equal and every required table covered. 1: a difference. 2: usage.
# EXPECT_SHIFT: the method cell of `method.load` is a run-time address behind the
#     host-constant block. N is the number of bytes the change under test is designed to
#     move that region: 0 unless its spec says otherwise (#108 moved it by 8). A uniform
#     displacement the design did not predict is a finding to explain in the PR, not a
#     new N. Per program, BEFORE the address is masked: the
#     address token of every `method.load` line is extracted from the old and the new MIR
#     text in line order with one anchored pattern; both sides must have the same number of
#     tokens; paired by position, every pair must satisfy new - old == EXPECT_SHIFT. A pair
#     that differs fails the program with
#     "method.load cell <old> -> <new>, moved by <d>, expected <EXPECT_SHIFT>". The pairs
#     are kept in <program>.cells and their total is printed. Only then are both sides
#     masked to CELL and the text compared, so a method.load line that differs in anything
#     but its address still fails as "MIR differs". With EXPECT_SHIFT unset the script
#     refuses to run.
# Facts are compared whole, per program, with
# `python3 tools/diff-facts.py --fail-on-diff OLD.facts NEW.facts`, which does not compare
# `meta` rows: those are compared here, as text.
# Program output (stdout) is compared verbatim.
#   MANIFEST: the night tests of the old build's commit, one path per line
#             (git ls-tree -r --name-only <the old build's commit> -- tests/jit-test | grep '\.js$' | LC_ALL=C sort).
#             Only these are compared: tests added by the PR never run on the old build here.
#   MODE=off: a test that sets no inline_simple_field_initializers pref runs with it forced
#             off. MODE=default: prefs as the test sets them.
# Everything else (facts, meta lines, output, --dump-mir text) must be byte-equal, per
# program; a program that compiled functions on the old build must compile the same number.
#   NOMIR:    programs (as printed, e.g. night/foo) that compile no MIR function, one per
#             line. A program with none that is not listed fails; a listed one that has
#             some fails too. Omitted or /dev/null: none may lack MIR.
#   TABLES:   facts tables that must have a row in at least one old dump of the manifest
#             (the spec's table-union coverage); the contributor of each is printed.
#   NOCHANGE_DOCTOR="PROGRAM|facts or out|SED": for showing the gate red only. The sed
#             script is applied to the new build's facts dump, or to its output and MIR
#             text, of that one program before the pair check, the mask and the compare;
#             the run prints DOCTORED.
#             "PROGRAM|nomir|" empties the MIR text of BOTH sides of that program instead
#             (the control for "a program with no MIR that is not listed fails").
set -u
unset CDPATH  # cd would print a directory it finds through CDPATH, here and in inproc-shell.sh
[ $# -ge 5 ] && [ $# -le 7 ] || { echo "usage: EXPECT_SHIFT=N nochange-gate.sh OLD_BUILD NEW_BUILD OUT_DIR MODE MANIFEST [NOMIR [TABLES]]" >&2; exit 2; }
old=$1 new=$2 out=$3 mode=$4 manifest=$5 nomir=${6:-/dev/null} tables=${7:-/dev/null}
doctor=${NOCHANGE_DOCTOR:-}
shift_want=${EXPECT_SHIFT:-}
[[ $shift_want =~ ^(0|-?[1-9][0-9]*)$ ]] || { echo "nochange: EXPECT_SHIFT is not set to an integer; refusing to run" >&2; exit 2; }
case $mode in off|default) ;; *) echo "nochange: MODE is off or default" >&2; exit 2 ;; esac
# A .. component is resolved logically by cd and physically by the kernel: refused.
for a in "OLD_BUILD $old" "NEW_BUILD $new" "OUT_DIR $out"; do [[ /${a#* }/ != */../* ]] || { echo "nochange: $a contains a .. component" >&2; exit 2; }; done
[ -e "$out" ] && { echo "nochange: $out exists; give a fresh directory" >&2; exit 2; }
[ -n "$out" ] || { echo "nochange: OUT_DIR is empty" >&2; exit 2; }
[[ $out != -* ]] || { echo "nochange: OUT_DIR starts with - (cd and mkdir would take it for an option)" >&2; exit 2; }
# The runner writes no facts dump to a relative --dump-facts path: make OUT_DIR absolute.
case $out in /*) ;; *) out=$PWD/$out ;; esac
[ -s "$manifest" ] || { echo "nochange: MANIFEST missing" >&2; exit 2; }
# Fail closed: an input that was named and is not a readable regular file (a pipe would be
# drained by the check below), or whose last line has no newline (`read` and `wc -l`
# would drop it), is an error before any program runs.
for f in "$manifest" "$nomir" "$tables"; do
  { [ -f "$f" ] || [ "$f" = /dev/null ]; } && [ -r "$f" ] || { echo "nochange: cannot read $f (a regular file, or /dev/null)" >&2; exit 2; }
  [ ! -s "$f" ] || [ "$(tail -c1 "$f" | od -An -tx1 | tr -d ' \n')" = 0a ] || { echo "nochange: $f does not end in a newline" >&2; exit 2; }
done
# OUT_DIR and the program's path go into NIGHT_OPTIONS, which the compiler splits on
# (Unicode) whitespace: each must be printable ASCII without a space.
[ "$(printf %s "$out" | LC_ALL=C tr -d '[:graph:]' | wc -c)" = 0 ] || { echo "nochange: OUT_DIR has a space or a byte outside printable ASCII (it goes into NIGHT_OPTIONS)" >&2; exit 2; }
! LC_ALL=C grep -aq '[^[:graph:]]' "$manifest" || { echo "nochange: a MANIFEST line has a space or a byte outside printable ASCII (it goes into NIGHT_OPTIONS)" >&2; exit 2; }
mkdir -p "$out" || exit 2
export NIGHT_TEST_LANE=aot NIGHT_INPROCESS_OFF=0 NIGHT_WARMUP=0
unset NIGHT_WASM_SHELL NIGHT_RUNNER  # inproc-shell.sh would run these over each build's own
pref=experimental.inline_simple_field_initializers
n=0 bad=0 cells=0 funcs=0 nofunc=0 forced=0 owntrue=0 ownfalse=0 pairs=0
while IFS= read -r t; do
  n=$((n + 1)); b=${t#tests/jit-test/}; b=${b%.js}; why=""
  [ -f "$t" ] || { bad=$((bad + 1)); echo "FAIL $b: not in the working tree"; continue; }
  mkdir -p "$out/$(dirname "$b")" || exit 2
  args=(); own=""
  if ! directives=$(bash scripts/night-test-directives.sh "$t"); then why=" cannot read its directives;"; fi
  while IFS= read -r line; do
    case $line in
      "// |night-test| setpref=$pref="*) own=${line#*setpref=$pref=}; args+=("--setpref=${line#*setpref=}") ;;
      "// |night-test| setpref="*) args+=("--setpref=${line#*setpref=}") ;;
    esac
  done <<< "${directives:-}"
  case $own in true) owntrue=$((owntrue + 1)) ;; false) ownfalse=$((ownfalse + 1)) ;; esac
  if [ "$mode" = off ] && [ -z "$own" ]; then args+=("--setpref=$pref=false"); forced=$((forced + 1)); fi
  for side in old new; do
    if [ "$side" = old ]; then build=$old; else build=$new; fi
    NIGHT_OPTIONS="--dump-facts $out/$b.$side.facts --dump-mir" \
      "$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$PWD/$t" > "$out/$b.$side.stdout" 2> "$out/$b.$side.log"
    st=$?
    [ "$st" = 0 ] || why="$why the $side run exited $st;"
    [ -s "$out/$b.$side.facts" ] || why="$why the $side run left no facts dump;"
  done
  if [ -z "$why" ]; then
    if [ -n "$doctor" ] && [ "${doctor%%|*}" = "$b" ]; then
      rest=${doctor#*|}; what=${rest%%|*}; script=${rest#*|}
      case $what in facts) f="$out/$b.new.facts" ;; out) f="$out/$b.new.log" ;; nomir) f="" ;; *) echo "nochange: bad NOCHANGE_DOCTOR" >&2; exit 2 ;; esac
      if [ -z "$f" ]; then
        grep -q 'func @' "$out/$b.old.log" && grep -q 'func @' "$out/$b.new.log" ||
          { echo "nochange: $b had no MIR to remove" >&2; exit 2; }
        : > "$out/$b.old.log"; : > "$out/$b.new.log"; echo "DOCTORED $b (nomir): MIR text of both sides emptied"
      else
        sed "$script" "$f" > "$f.doctored" || exit 2
        cmp -s "$f" "$f.doctored" && { echo "nochange: the doctor script changed nothing in $f" >&2; exit 2; }
        mv "$f.doctored" "$f"; echo "DOCTORED $b ($what): $script"
      fi
    fi
    # The method cell of `method.load` (compiler/src/mir/ops.rs MethodLoad) is a run-time
    # address. First the pair check, on the unmasked text: the same anchored pattern on
    # both sides (indent, an optional result, the mnemonic, the operand, the decimal
    # token), in line order.
    cell_re='^ +(v[0-9]+ = )?method\.load v[0-9]+ ([0-9]+),.*$'
    for side in old new; do
      grep -v '^likelier: facts dump written to ' "$out/$b.$side.log" > "$out/$b.$side.out"
      grep -E "$cell_re" "$out/$b.$side.out" | sed -E "s/$cell_re/\\2/" > "$out/$b.$side.cells"
    done
    co=$(wc -l < "$out/$b.old.cells"); cn=$(wc -l < "$out/$b.new.cells")
    if [ "$co" != "$cn" ]; then
      why="$why method.load lines $co -> $cn;"
    else
      paste "$out/$b.old.cells" "$out/$b.new.cells" > "$out/$b.cells" || why="$why pairing the method.load cells failed (paste status $?);"
      while IFS=$'\t' read -r ao an; do
        [ -n "$ao" ] || continue
        pairs=$((pairs + 1))
        d=$((an - ao))
        [ "$d" = "$shift_want" ] || why="$why method.load cell $ao -> $an, moved by $d, expected $shift_want;"
      done < "$out/$b.cells"
    fi
    # Only then the mask, on both sides, and only on a line that is that instruction.
    for side in old new; do
      sed -E 's/^( +(v[0-9]+ = )?method\.load v[0-9]+) [0-9]+,/\1 CELL,/' "$out/$b.$side.out" > "$out/$b.$side.out.masked" &&
        mv "$out/$b.$side.out.masked" "$out/$b.$side.out"
      [ "$side" = new ] && cells=$((cells + $(grep -cE '^ +(v[0-9]+ = )?method\.load v[0-9]+ CELL,' "$out/$b.$side.out")))
    done
    facts=$(python3 tools/diff-facts.py --fail-on-diff "$out/$b.old.facts" "$out/$b.new.facts" 2>&1); fst=$?
    { [ "$fst" = 0 ] && grep -q '^diff-facts: ok: ' <<< "$facts"; } ||
      why="$why facts differ (diff-facts status $fst): $(grep -m1 '^diff-facts: FAIL' <<< "$facts");"
    cmp -s <(grep '^meta ' "$out/$b.old.facts") <(grep '^meta ' "$out/$b.new.facts") || why="$why facts meta differs;"
    cmp -s "$out/$b.old.stdout" "$out/$b.new.stdout" ||
      why="$why program output differs: $(cmp "$out/$b.old.stdout" "$out/$b.new.stdout" 2>&1);"
    cmp -s "$out/$b.old.out" "$out/$b.new.out" ||
      why="$why MIR differs: $(cmp "$out/$b.old.out" "$out/$b.new.out" 2>&1);"
    fo=$(grep -c 'func @' "$out/$b.old.out"); fn=$(grep -c 'func @' "$out/$b.new.out")
    [ "$fo" = "$fn" ] || why="$why MIR function count $fo -> $fn;"
    listed=0; grep -Fxq -- "$b" "$nomir" && listed=1
    if [ "$fn" -gt 0 ] && [ "$fo" -gt 0 ]; then
      [ "$listed" = 0 ] || why="$why listed in NOMIR but compiles $fo/$fn MIR functions;"
    else
      nofunc=$((nofunc + 1))
      [ "$listed" = 1 ] || why="$why no MIR function ($fo old, $fn new) and not listed in NOMIR;"
    fi
    funcs=$((funcs + fn))
  fi
  if [ -n "$why" ]; then bad=$((bad + 1)); echo "FAIL $b:$why"; fi
done < "$manifest"
want=$(wc -l < "$manifest")
uncovered=0
while IFS= read -r tb; do
  [ -n "$tb" ] || continue
  who=$(cd -P -- "$out" && find . -type f -name '*.old.facts' -print0 | LC_ALL=C sort -z | T=$tb xargs -0 awk '!/^#/ && $1 != "meta" && $1 == ENVIRON["T"] { print FILENAME; exit }' | head -1)
  if [ -n "$who" ]; then who=${who#./}; echo "table $tb: ${who%.old.facts}"; else uncovered=$((uncovered + 1)); echo "FAIL table $tb: no row in any old dump of the manifest"; fi
done < "$tables"
echo "no-change gate ($mode): $n of $want manifest programs, $((n - bad)) equal, $bad failed; pref cohorts: forced off $forced, own true $owntrue, own false $ownfalse; $funcs MIR functions compared; $pairs method.load cell pairs checked, each moved by $shift_want ($cells addresses masked on the new side); $nofunc programs with none (each must be listed in NOMIR); $uncovered required tables uncovered"
[ "$bad" = 0 ] && [ "$n" = "$want" ] && [ "$funcs" -gt 0 ] && [ "$uncovered" = 0 ] && [ "$pairs" = "$cells" ]
