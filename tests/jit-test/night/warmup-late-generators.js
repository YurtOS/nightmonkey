// A batch built in the middle of the run (--night-warmup N > 0) must leave
// what the interpreter already started to the interpreter: a generator and
// an async function suspended before the build resume where they stopped,
// and a generator first called after the build runs compiled.
function* counter(start) {
  var a = start, b = [start];
  // Operands live across the yields: the saved frame is the suspender's.
  var got = a + 10 * (yield start) + b.length;
  var later = function () { return a + got; };
  got = yield [a, b[0], got + 1, later()].join(',');
  return got * 2 + later();
}
async function doubleLater(p) {
  var v = await p;
  return v * 2;
}
function* fresh(n) {
  for (var i = 0; i < n; i++) yield i;
}
function hot(x) { return x + 1; }

var it = counter(1);
assertEq(it.next().value, 1);
var release;
var pending = doubleLater(new Promise(function (r) { release = r; }));
var asyncResult = 0;
pending.then(function (v) { asyncResult = v; });

// Warm the tree up: the build happens inside one of these calls.
var s = 0;
for (var i = 0; i < 100000; i++) s = hot(s);
assertEq(s, 100000);

assertEq(it.next(4).value, '1,1,43,43');
var done = it.next(10);
assertEq(done.done, true);
assertEq(done.value, 31);

release(21);
drainJobQueue();
assertEq(asyncResult, 42);

var total = 0;
for (var v of fresh(1000)) total += v;
assertEq(total, 499500);

// Recursion: calls far down the stack count, but the build only starts
// near the stack depth it was prepared at.
function deep(n) { return n === 0 ? 0 : 1 + deep(n - 1); }
assertEq(deep(5000), 5000);
print('tier ' + nightTierEnabled());
