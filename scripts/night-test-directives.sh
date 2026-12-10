#!/usr/bin/env bash
# usage: night-test-directives.sh TEST.js
#
# The directives of a night test: its leading `// |night-test| key=value`
# lines, up to the first other line, with a CR line end removed. The one
# reading of them, for scripts/run-night-tests.sh (which owns what each
# directive means) and scripts/run-aot-differential.sh.
awk '{ sub(/\r$/, "") } !/^\/\/ \|night-test\|/ { exit } { print }' "$1"
