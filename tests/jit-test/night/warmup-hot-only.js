// A deferred build (--night-warmup N > 0) compiles the self-hosted builtins
// the warm-up called and leaves the others interpreted: a builtin nothing
// called before the build has not paid for its compile. The tree's own
// scripts all compile, those not called yet included (a generator started
// before the build is the exception, warmup-late-generators.js): the batch is the only
// one, so code that gets hot after it is compiled now or never.
// scripts/test-inproc-warmup.py checks which scripts compiled; every lane
// runs the same assertions.
function hot(x) { return x + 1; }
function sq(x) { return x * x; }
function later(xs) { return xs.map(sq).filter(function (v) { return v & 1; }); }

// Called during the warm-up: Array.prototype.map.
var warm = [1, 2, 3].map(hot);
assertEq(warm.join(), "2,3,4");

// The build happens inside one of these calls.
var s = 0;
for (var i = 0; i < 100000; i++) s = hot(s);
assertEq(s, 100000);

// After the build: `later` (never called before it) runs compiled; it calls
// Array.prototype.filter, which the warm-up never called, interpreted.
assertEq(later([1, 2, 3, 4]).join(), "1,9");
var t = 0;
for (var i = 0; i < 1000; i++) t += later([i, i + 1]).length;
assertEq(t, 1000);
// Never called before the build either.
assertEq("abcdef".substr(1, 2), "bc");
