#!/usr/bin/env bash
# usage: timeS.sh LOG PASSES VARIANTS PROG...
#   LOG:      the log to write; must not exist.
#   VARIANTS: comma list of NAME=DIR. DIR holds inproc-shell.sh, js-inproc and wasm-jit-runner
#             (a build's bin directory, or a copy of one), with no .. component.
#   PROG:     a program of tools/timing/progs by name (Priv is progs/Priv.js).
# Each pass runs every program once per variant in a fresh process; program order rotates and
# variant order rotates per pass. The log starts and ends with the identities of the binaries.
# S2_CPU=N pins every run to that CPU. NIGHT_CACHE_DIR defaults to LOG.cache. Read the log
# with analyzeS.py. Exit 0: the matrix ran to its end (a failed run is a cell with rc != 0,
# which analyzeS.py rejects). Exit 2: usage.
set -u
unset CDPATH  # cd would print a directory it finds through CDPATH, here and in the runs
[ $# -ge 4 ] || { echo "usage: timeS.sh LOG PASSES VARIANTS PROG..." >&2; exit 2; }
[[ $3 != *$'\n'* ]] || { echo "timeS: VARIANTS contains a newline" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
log=$1 passes=$2 vlist=$3; IFS=, read -ra specs <<< "$vlist"; shift 3; progs=("$@")
case $log in /*) ;; *) log=$PWD/$log ;; esac
[ -e "$log" ] && { echo "timeS: $log exists" >&2; exit 2; }
[[ $passes =~ ^[1-9][0-9]*$ ]] || { echo "timeS: PASSES is a positive integer" >&2; exit 2; }
[ -n "$vlist" ] || { echo "timeS: VARIANTS is empty" >&2; exit 2; }
[[ ,$vlist, != *,,* ]] || { echo "timeS: VARIANTS has an empty entry" >&2; exit 2; }
[[ ${S2_CPU:-0} =~ ^[0-9]+$ ]] || { echo "timeS: S2_CPU is a CPU number" >&2; exit 2; }
pin=(); [ -z "${S2_CPU:-}" ] || pin=(taskset -c "$S2_CPU")
vars=(); dirs=()
for s in "${specs[@]}"; do
  v=${s%%=*} d=${s#*=}
  [ "$v" != "$s" ] && [ -n "$v" ] || { echo "timeS: variant '$s' is not NAME=DIR" >&2; exit 2; }
  [[ /$d/ != */../* ]] || { echo "timeS: variant $v DIR $d contains a .. component (cd and the kernel resolve it differently)" >&2; exit 2; }
  [[ $v =~ ^[A-Za-z0-9._-]+$ ]] || { echo "timeS: variant name '$v' has a character outside [A-Za-z0-9._-]" >&2; exit 2; }
  [[ " ${vars[*]} " != *" $v "* ]] || { echo "timeS: variant name '$v' given twice" >&2; exit 2; }
  for f in inproc-shell.sh js-inproc wasm-jit-runner; do
    [ -x "$d/$f" ] || { echo "timeS: $d/$f is missing" >&2; exit 2; }
  done
  vars+=("$v"); dirs+=("$(cd "$d" && pwd)")
done
for p in "${progs[@]}"; do [ -f "$here/progs/$p.js" ] || { echo "timeS: no program $p in $here/progs" >&2; exit 2; }; done
ident() { for i in "${!vars[@]}"; do echo "$1 ${vars[$i]} shell $(sha256sum "${dirs[$i]}/js-inproc" | cut -c1-16) runner $(sha256sum "${dirs[$i]}/wasm-jit-runner" | cut -c1-16)"; done; }
unset NIGHT_OPTIONS NIGHT_INPROCESS_OFF NIGHT_WARMUP NIGHT_WASM_SHELL NIGHT_RUNNER
export NIGHT_CACHE_DIR=${NIGHT_CACHE_DIR:-$log.cache}
{ echo "cpu ${S2_CPU:-unpinned}"; ident build; for p in "${progs[@]}"; do echo "prog $p $(sha256sum "$here/progs/$p.js" | cut -c1-16)"; done
  echo "MATRIX passes $passes vars ${vars[*]} progs ${progs[*]}"; } >> "$log"
n=${#progs[@]} m=${#vars[@]}
for ((pass = 1; pass <= passes; pass++)); do
  for ((j = 0; j < n; j++)); do
    p=${progs[$(( (j + pass - 1) % n ))]}
    for ((i = 0; i < m; i++)); do
      k=$(( (i + pass - 1) % m ))
      line=$(${pin[@]+"${pin[@]}"} "${dirs[$k]}/inproc-shell.sh" "$here/progs/$p.js" 2>&1); rc=$?
      echo "pass $pass build ${vars[$k]} prog $p rc $rc load $(cut -d' ' -f1 /proc/loadavg) :: $line" >> "$log"
    done
  done
done
{ ident end; echo "DONE passes $passes vars ${vars[*]} progs ${progs[*]}"; } >> "$log"
