#!/usr/bin/env bash
# The AOT differential lane: every selected test runs in the interpreter and
# AOT-compiled, and the two must agree bit for bit (scripts/aot-differential.py).
#
#   scripts/run-aot-differential.sh smoke [build-dir]
#   scripts/run-aot-differential.sh jstests <firefox-checkout> [build-dir] [-- jstests.py args...]
#
# smoke: the seed corpus (tests/differential/corpus) and NightMonkey's own
# regression tests (tests/jit-test, less the engine's
# tests/night-tests-excludes-<version>.txt). jstests: the seed corpus, then
# the jstests through scripts/run-jstests.sh with NIGHT_DIFFERENTIAL=1 (the
# AOT lane's exclude lists and verdicts; pass a path filter or a chunk to
# narrow them). Then every difference that tests/aot-differential-allow.txt
# does not allow fails the run, as do failing jstests. NIGHT_DIFF_OUT keeps
# the records (default: a temporary directory).
set -euo pipefail

usage() {
  echo "usage: $0 smoke [build-dir]" >&2
  echo "       $0 jstests <firefox-checkout> [build-dir] [-- jstests.py args...]" >&2
  exit 2
}
[ $# -ge 1 ] || usage
mode=$1
shift
firefox=
case $mode in
  smoke) ;;
  jstests) [ $# -ge 1 ] || usage; firefox=$1; shift ;;
  *) usage ;;
esac
here=$(cd "$(dirname "$0")/.." && pwd)
build=$here/build
if [ $# -ge 1 ] && [ "$1" != "--" ]; then
  build=$(cd "$1" && pwd)
  shift
fi
if [ $# -ge 1 ] && [ "$1" = "--" ]; then
  shift
fi
[ "$mode" = jstests ] || [ $# -eq 0 ] || usage
if [ ! -x "$build/bin/inproc-shell.sh" ]; then
  echo "missing executable shell wrapper: $build/bin/inproc-shell.sh" >&2
  exit 2
fi
if [ -z "${NIGHT_DIFF_OUT:-}" ]; then
  NIGHT_DIFF_OUT=$(mktemp -d)
  trap 'rm -rf "$NIGHT_DIFF_OUT"' EXIT
fi
mkdir -p "$NIGHT_DIFF_OUT"
if [ -e "$NIGHT_DIFF_OUT/results.tsv" ]; then
  echo "run-aot-differential: $NIGHT_DIFF_OUT already holds results" >&2
  exit 2
fi
export NIGHT_DIFF_OUT NIGHT_DIFF_BUILD=$build NIGHT_INPROC_STRICT=1
unset NIGHT_INPROCESS_OFF

corpus=("$here/tests/differential/corpus")
if [ "$mode" = smoke ]; then
  version=
  if [ -f "$build/CMakeCache.txt" ]; then
    version=$(sed -n 's/^NIGHT_ENGINE_VERSION:[A-Z]*=//p' "$build/CMakeCache.txt")
  fi
  skips=()
  if [ -n "$version" ] && [ -f "$here/tests/night-tests-excludes-$version.txt" ]; then
    while IFS= read -r t; do
      skips+=("$t")
    done < <(tr -d '\r' < "$here/tests/night-tests-excludes-$version.txt" | sed 's/[[:space:]]*$//' |
             grep -v '^[[:space:]]*\(#\|$\)' || true)
  fi
  while IFS= read -r -d '' t; do
    rel=${t#"$here"/tests/jit-test/}
    skip=0
    for s in ${skips[@]+"${skips[@]}"}; do
      if [ "$s" = "$rel" ]; then skip=1; fi
    done
    # A test that declares it needs the night-test runner's lane marker
    # (the directive `// |night-test| lane-marker=required`, read as the
    # runner reads it; nightTestLane() in shell/nightshell.cpp) has no lane
    # here: it would throw the same error
    # in both runs and compare equal. Left out, and said so;
    # scripts/run-night-tests.sh runs it in each lane and fails a test that
    # names nightTestLane without the directive.
    # A reader that fails is not a test without the directive.
    if ! directives=$(bash "$here/scripts/night-test-directives.sh" "$t"); then
      echo "run-aot-differential: cannot read the directives of $rel" >&2
      exit 2
    fi
    case $'\n'"$directives"$'\n' in
      *$'\n// |night-test| lane-marker=required\n'*)
        if [ "$skip" = 0 ]; then
          echo "run-aot-differential: not compared, it needs the night-test lane marker: $rel"
          skip=1
        fi ;;
    esac
    [ "$skip" = 1 ] || corpus+=("$t")
  done < <(find "$here/tests/jit-test" -name '*.js' -type f -print0 | sort -z)
fi

status=0
start=$SECONDS
python3 "$here/scripts/aot-differential.py" files "$NIGHT_DIFF_OUT" "${corpus[@]}" || status=1
if [ "$mode" = jstests ]; then
  NIGHT_DIFFERENTIAL=1 "$here/scripts/run-jstests.sh" "$firefox" "$build" -- "$@" || status=1
fi
require=()
if [ "$mode" = jstests ]; then require=(--require-jstests); fi
python3 "$here/scripts/aot-differential.py" report "$NIGHT_DIFF_OUT" \
  --allow "$here/tests/aot-differential-allow.txt" ${require[@]+"${require[@]}"} || status=1
echo "aot differential ($mode): $((SECONDS - start)) s"
exit "$status"
