// One slow-call site with a known count, for the live --site and --slow rules
// of tools/census-check.py (scripts/tests/test_census_check.py).
//
// `get` has the program's one by-name read, which lowers to
// `getprop.data censusSlowX` (no other script names that property, so no
// other slow-call line can carry the record). The read's slow call runs when
// the site's ways and the shared probe both miss, and the helper then fills
// the ways. The loop calls `get` E = 400 times on k = 4 receivers of
// different shapes in turn, 0 1 2 3 0 1 2 3 ...: each shape misses once, when
// it is first seen, so the site makes S = k = 4 slow calls in a block that
// runs 400 times, and no exit is taken. The top-level script reads no
// property by name (literals, an indexed read, a call and arithmetic only).
function get(o) { return o.censusSlowX; }
var objs = [{ censusSlowX: 1 }, { a: 0, censusSlowX: 2 }, { a: 0, b: 0, censusSlowX: 3 },
            { a: 0, b: 0, c: 0, censusSlowX: 4 }];
var t = 0;
for (var i = 0; i < 400; i++) t += get(objs[i & 3]);
assertEq(t, 1000);
