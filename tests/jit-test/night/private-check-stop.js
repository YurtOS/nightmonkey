// |night-test| census=--site js.rt.checkprivatefield:throwhas=22:2..2 --allow-exit 48:28 --allow-exit 42:51
//
// Execution stops at a failed presence check (spec 8.3). `T` is in the
// initializer-function form, where a field's initializer expression runs
// before its check: on a second construction over the same object `f` has
// run, the TypeError is thrown at the check of `#x`, and `g`, the next
// field's initializer, has not run. The same in the interpreter lane.
//
// Sequence at the one check: W = 20 constructions over fresh `{}` (the
// first calls the helper; the rest are hits, so the check that fails below
// is a paired check on a warm row), one over `o` (a hit), then a second
// over `o`: a miss, and the helper throws.
//
// Bound: W + 2 = 22 executions, 2 slow calls. The throw leaves compiled
// code twice, and both exits are allowed: at the check, in the field's
// initializer function, and in the constructor that called it. Without the
// warm group the two slow calls would be there with no row hit at all.
//
// The loop runs in the top-level script, and `make` takes the base class
// and the two initializers as arguments, each a closure over the log: a
// function that reads a global binding takes an exit, which a census check
// refuses (and the code after the exit, the check included, would then not
// run as compiled MIR).
const W = 20;
var log = [];
function logger(log, name, v) { return function () { log.push(name); return v; }; }
class B { constructor(o) { return o; } }
function make(base, f, g) {
  return class extends base { #x = f(); y = g(); static get(o) { return o.#x; } };
}
const T = make(B, logger(log, "f", 1), logger(log, "g", 2));
for (var i = 0; i < W; i++) {
  var fresh = {};
  new T(fresh);
  assertEq(T.get(fresh), 1);
  assertEq(fresh.y, 2);
}
assertEq(log.length, 2 * W);
var o = {};
new T(o);
log.length = 0;
o.y = 9;
var error = null;
try {
  new T(o);
} catch (e) {
  error = e;
}
assertEq(error instanceof TypeError, true);
assertEq(log.join(), "f");
assertEq(o.y, 9);
