#!/usr/bin/env bash
# The jstests.py "shell" of the AOT differential lane: runs each test in the
# interpreter and AOT lanes and compares them (scripts/aot-differential.py
# shell; NIGHT_DIFF_OUT names the output directory).
exec python3 "$(dirname "$0")/aot-differential.py" shell "$@"
