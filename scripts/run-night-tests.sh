#!/usr/bin/env bash
# Run NightMonkey's own regression tests (tests/jit-test/**/*.js, plain
# scripts in the jit-test style) through the shell, in the AOT lane and,
# with NIGHT_INPROCESS_OFF=1, the interpreter lane. A test passes when the shell
# exits 0. For a build configured for engine <version> (NIGHT_ENGINE_VERSION in
# its CMakeCache.txt), tests/night-tests-excludes-<version>.txt, where present,
# lists the tests (paths relative to tests/jit-test, # comments) that engine
# cannot pass, e.g. one that needs a hook only another engine has.
#
#   scripts/run-night-tests.sh [build-dir]
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
build=${1:-$here/build}
if [ ! -x "$build/bin/inproc-shell.sh" ]; then
  echo "missing executable shell wrapper: $build/bin/inproc-shell.sh" >&2
  exit 2
fi
if [ ! -d "$here/tests/jit-test" ]; then
  echo "missing regression test directory: $here/tests/jit-test" >&2
  exit 2
fi
tests=$(mktemp)
skips=$(mktemp)
census_out=$(mktemp)
trap 'rm -f "$tests" "$skips" "$census_out"' EXIT
version=
if [ -f "$build/CMakeCache.txt" ]; then
  version=$(sed -n 's/^NIGHT_ENGINE_VERSION:[A-Z]*=//p' "$build/CMakeCache.txt")
fi
if [ -n "$version" ] && [ -f "$here/tests/night-tests-excludes-$version.txt" ]; then
  tr -d '\r' < "$here/tests/night-tests-excludes-$version.txt" | sed 's/[[:space:]]*$//' | grep -v '^[[:space:]]*\(#\|$\)' > "$skips" || true
fi
find "$here/tests/jit-test" -name '*.js' -type f -print0 > "$tests"
if [ ! -s "$tests" ]; then
  echo "no regression tests found in $here/tests/jit-test" >&2
  exit 2
fi
# The lane, for nightTestLane() in the tests (shell/nightshell.cpp): set here,
# on every shell run below, and checked there against what the shell did.
if [ "${NIGHT_INPROCESS_OFF:-0}" = 1 ]; then
  export NIGHT_TEST_LANE=interpreter
else
  export NIGHT_TEST_LANE=aot
fi
# The tests use the shell's test-only globals; ask the shell once. Only a
# run that succeeds and prints exactly the line is a yes.
hooks='print(["nightClassWord", "nightTestStamp", "nightTestLane", "nightTestPrivateHook"].every(n => typeof this[n] === "function") ? "night-test-hooks: present" : "night-test-hooks: absent")'
if ! answer=$(NIGHT_INPROCESS_OFF=1 "$build/bin/inproc-shell.sh" -e "$hooks" 2>&1) ||
    [ "$answer" != "night-test-hooks: present" ]; then
  echo "the shell of $build has no test hooks: configure it with -DNIGHT_TEST_HOOKS=ON" >&2
  exit 2
fi
# A census run (the census= directive) is made where the lane lowers through
# MIR and a count can hold: not in the interpreter lane, under --pipeline
# baseline, or under an active --mir-stress (0 is off; the compiler reads a
# u32, so +0 is 0). The compiler takes the last value of an option given
# twice and splits the words on any whitespace; the words are not globbed.
# The scan takes every --pipeline or --mir-stress word for the flag: a lane
# that passes one of those words as another option's value (--trace-cell
# --mir-stress) can skip the census run. That errs toward skipping, and the
# census-checked line shows it.
census_lane=1
pipeline=
stress=0
previous=
options=${NIGHT_OPTIONS:-}
other_space=$'\r\v\f' # whitespace that read does not split on
read -r -d '' -a words <<< "${options//[$other_space]/ }" || true
for word in ${words[@]+"${words[@]}"}; do
  case $previous in
    --pipeline) pipeline=$word ;;
    --mir-stress) stress=$word ;;
  esac
  previous=$word
done
if [ "${NIGHT_INPROCESS_OFF:-0}" = 1 ] || [ "$pipeline" = baseline ] || ! [[ $stress =~ ^\+?0+$ ]]; then
  census_lane=0
fi
fail=0
pass=0
skipped=0
census_files=0
census_passed=0
while IFS= read -r -d '' t; do
  if grep -Fxq -- "${t#"$here"/tests/jit-test/}" "$skips"; then
    skipped=$((skipped + 1))
    continue
  fi
  # Directives on leading `// |night-test| key=value` lines: setpref=NAME=VALUE
  # is passed to the shell as --setpref; mir-has=TEXT and mir-lacks=TEXT fail
  # the file when the AOT lane's --dump-mir output (the default pipeline, not
  # the lane's NIGHT_OPTIONS) lacks or contains TEXT. A dump with no function
  # in it fails too, so an empty dump cannot satisfy mir-lacks.
  # lane-marker=required declares that the test calls nightTestLane(), which
  # needs this runner (scripts/run-aot-differential.sh leaves such a test
  # out); a file that names nightTestLane without it fails.
  # census=ARGUMENTS: the file is run once more under the lane's own
  # NIGHT_OPTIONS with --mir-exit-census --block-census appended, and
  # tools/census-check.py, which owns the rules, gets ARGUMENTS (split on
  # spaces and tabs; those of several census= lines together) and that
  # run's output; either one failing fails the file. A record with a space
  # in it (`getprop.data NAME`) can therefore not be named here. The check
  # passes only when the checker exits 0 and prints its `census: ok:`
  # verdict: arguments that ask for help (-h, in any spelling argparse
  # takes) exit 0 too and check nothing. Not every lane makes the run
  # (census_lane above): the census-checked line says how many files did.
  marker=0
  args=()
  lacks=()
  has=()
  census=()
  # A reader that fails is not a test without directives.
  if ! directives=$(bash "$here/scripts/night-test-directives.sh" "$t"); then
    echo "run-night-tests: cannot read the directives of ${t#$here/}" >&2
    exit 2
  fi
  while IFS= read -r line; do
    case $line in
      "") ;; # no directive at all: the here-string's one empty line
      "// |night-test| mir-has="*) has+=("${line#*mir-has=}") ;;
      "// |night-test| setpref="*) args+=("--setpref=${line#*setpref=}") ;;
      "// |night-test| mir-lacks="*) lacks+=("${line#*mir-lacks=}") ;;
      "// |night-test| lane-marker=required") marker=1 ;;
      "// |night-test| census="*) census+=("${line#*census=}") ;;
      *) echo "unknown night-test directive in ${t#$here/}: $line" >&2; exit 2 ;;
    esac
  done <<< "$directives"
  if [ "$marker" = 0 ] && grep -q 'nightTestLane' "$t"; then
    echo "FAIL ${t#$here/}: it names nightTestLane without the directive lane-marker=required"
    fail=$((fail + 1))
    continue
  fi
  if out=$("$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$t" 2>&1); then
    ok=1
    if [ "$((${#lacks[@]} + ${#has[@]}))" -gt 0 ] && [ "${NIGHT_INPROCESS_OFF:-0}" != 1 ]; then
      if ! mir=$(NIGHT_OPTIONS="--dump-mir" "$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$t" 2>&1); then
        echo "FAIL ${t#$here/}: the --dump-mir run failed"
        printf '%s\n' "$mir"
        ok=0
      fi
      if ! grep -Fq -- "func @" <<< "$mir"; then
        echo "FAIL ${t#$here/}: --dump-mir printed no function"
        ok=0
      fi
      # A body the compiler rejects is printed under this line and then runs
      # in baseline; it is no evidence of what MIR compiled.
      if grep -Fq -- "night: invalid MIR" <<< "$mir"; then
        echo "FAIL ${t#$here/}: the compiler rejected a body as invalid MIR"
        ok=0
      fi
      for text in ${has[@]+"${has[@]}"}; do
        if ! grep -Fq -- "$text" <<< "$mir"; then
          echo "FAIL ${t#$here/}: the compiled module lacks $text"
          ok=0
        fi
      done
      for text in ${lacks[@]+"${lacks[@]}"}; do
        if grep -Fq -- "$text" <<< "$mir"; then
          echo "FAIL ${t#$here/}: the compiled module still contains $text"
          ok=0
        fi
      done
    fi
    if [ "${#census[@]}" -gt 0 ] && [ "$census_lane" = 1 ]; then
      census_files=$((census_files + 1))
      census_ok=1
      # The checker gets the directives' arguments split into words, not globbed.
      read -r -d '' -a cwords <<< "${census[*]}" || true
      if ! NIGHT_OPTIONS="${NIGHT_OPTIONS:+$NIGHT_OPTIONS }--mir-exit-census --block-census" \
          "$build/bin/inproc-shell.sh" ${args[@]+"${args[@]}"} "$t" > "$census_out" 2>&1; then
        echo "FAIL ${t#$here/}: the census run failed"
        cat "$census_out"
        census_ok=0
      elif ! checked=$(python3 "$here/tools/census-check.py" ${cwords[@]+"${cwords[@]}"} "$census_out" 2>&1); then
        echo "FAIL ${t#$here/}: the census check failed"
        printf '%s\n' "$checked"
        census_ok=0
      elif ! grep -q '^census: ok: ' <<< "$checked"; then
        # Status 0 without the verdict: the checker printed its help.
        echo "FAIL ${t#$here/}: the census directive asks for help, not a check"
        census_ok=0
      fi
      if [ "$census_ok" = 1 ]; then census_passed=$((census_passed + 1)); else ok=0; fi
    fi
  else
    ok=0
    echo "FAIL ${t#$here/}"
    printf '%s\n' "$out"
  fi
  if [ "$ok" = 1 ]; then pass=$((pass + 1)); else fail=$((fail + 1)); fi
done < "$tests"
echo "night tests: census-checked $census_files files, $census_passed passed"
if [ "$skipped" -gt 0 ]; then
  echo "night tests: $pass passed, $fail failed, $skipped skipped for engine $version"
else
  echo "night tests: $pass passed, $fail failed"
fi
[ "$fail" -eq 0 ]
