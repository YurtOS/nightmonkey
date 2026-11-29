#!/usr/bin/env bash
# CI lane policy: run every requested lane, retaining each lane's status/log.
#   scripts/ci-suite.sh <local|jit|jstests> <aot|interpreter|both|differential> [-- harness args...]
# Arguments after -- go to jit_test.py/jstests.py in every lane: a path subset
# (`warp/ baseline/`) or a shard (`--total-chunks=4 --this-chunk=2`). The
# local suite takes none.
# The differential lane (local and jstests only) runs each test in both
# lanes and fails on any difference (scripts/run-aot-differential.sh: smoke
# for local, jstests for jstests, whose verdicts are the AOT lane's); its
# records go to the logs directory.
# NIGHT_FIREFOX_TESTS names the jit/jstests source tree (default: <repo>/firefox).
# Requires GNU timeout (provided by Ubuntu coreutils).
set -euo pipefail

usage() {
  echo "usage: $0 <local|jit|jstests> <aot|interpreter|both|differential> [-- harness args...]" >&2
  exit 2
}
if [ "$#" -lt 2 ] || { [ "$#" -gt 2 ] && [ "$3" != -- ]; }; then usage; fi
suite=$1
lane_arg=$2
shift 2
extra=()
if [ "$#" -gt 0 ]; then
  shift
  [ "$suite" != local ] || usage
  extra=(-- "$@")
fi
here=$(cd "$(dirname "$0")/.." && pwd)
# The tree holding js/src/jit-test and js/src/tests: a Firefox checkout or an
# extracted test-source bundle.
tests=${NIGHT_FIREFOX_TESTS:-$here/firefox}
case "$suite" in
  local) seconds=1800; harness=("$here/scripts/run-night-tests.sh" "$here/build") ;;
  jit) seconds=3600; harness=("$here/scripts/run-jit-tests.sh" "$tests" "$here/build") ;;
  jstests) seconds=5400; harness=("$here/scripts/run-jstests.sh" "$tests" "$here/build") ;;
  *) echo "unknown suite: $suite" >&2; exit 2 ;;
esac
case "$lane_arg" in
  aot|interpreter) lanes=("$lane_arg") ;;
  both) lanes=(aot interpreter) ;;
  differential)
    lanes=(differential)
    case "$suite" in
      local) harness=("$here/scripts/run-aot-differential.sh" smoke "$here/build") ;;
      jstests) harness=("$here/scripts/run-aot-differential.sh" jstests "$tests" "$here/build") ;;
      *) echo "the differential lane runs local or jstests, not $suite" >&2; exit 2 ;;
    esac ;;
  *) echo "unknown lane: $lane_arg" >&2; exit 2 ;;
esac

logs=${RUNNER_TEMP:?RUNNER_TEMP must name the CI temporary directory}/nightmonkey-logs
mkdir -p "$logs"
failed=0
for lane in "${lanes[@]}"; do
  off=0
  strict=0
  opts=
  if [ "$lane" = interpreter ]; then off=1; else strict=1; fi
  # The compiled local and jit lanes also fail a script left interpreted for a
  # reason that is not a designed-out op, or a tier that hit a compiler bug
  # (`BUG:`): a MIR bug falls back to baseline, which passes any test that
  # checks results only. Verified on the full jit-test suite; the jstests lane
  # has not been run this way, so it does not get it.
  if [ "$strict" = 1 ] && [ "$suite" != jstests ]; then opts=--strict-coverage; fi
  # A compiled lane runs strict: a failed batch must fail the run, not leave
  # the scripts interpreted and every test green.
  diff_out=
  if [ "$lane" = differential ]; then diff_out=$logs/$suite-differential; fi
  if timeout --kill-after=30s "${seconds}s" \
      env NIGHT_INPROCESS_OFF="$off" NIGHT_INPROC_STRICT="$strict" NIGHT_OPTIONS="$opts" \
      NIGHT_DIFF_OUT="$diff_out" \
      "${harness[@]}" ${extra[@]+"${extra[@]}"} 2>&1 | tee "$logs/$suite-$lane.log"; then
    echo "$suite ($lane): passed"
  else
    status=$?
    echo "$suite ($lane): failed with status $status" >&2
    failed=1
  fi
done
exit "$failed"
