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
trap 'rm -f "$tests" "$skips"' EXIT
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
fail=0
pass=0
skipped=0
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
  args=()
  lacks=()
  has=()
  while IFS= read -r line; do
    line=${line%$'\r'}
    case $line in
      "// |night-test| mir-has="*) has+=("${line#*mir-has=}") ;;
      "// |night-test| setpref="*) args+=("--setpref=${line#*setpref=}") ;;
      "// |night-test| mir-lacks="*) lacks+=("${line#*mir-lacks=}") ;;
      "// |night-test|"*) echo "unknown night-test directive in ${t#$here/}: $line" >&2; exit 2 ;;
      *) break ;;
    esac
  done < "$t"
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
  else
    ok=0
    echo "FAIL ${t#$here/}"
    printf '%s\n' "$out"
  fi
  if [ "$ok" = 1 ]; then pass=$((pass + 1)); else fail=$((fail + 1)); fi
done < "$tests"
if [ "$skipped" -gt 0 ]; then
  echo "night tests: $pass passed, $fail failed, $skipped skipped for engine $version"
else
  echo "night tests: $pass passed, $fail failed"
fi
[ "$fail" -eq 0 ]
