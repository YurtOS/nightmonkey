// |night-test| census=--site js.rt.initelem:hidden=23:4..4
//
// A major collection empties a private-define row (spec 8.2, "A major
// collection empties the row"): a retained class and an unchanged receiver
// shape. `F` has a base class: the initializer-function form, one lowered
// define.
//
// Sequence at the one site: W = 20 constructions (the first calls the
// helper, which fills the row; the rest are hits), then K = 3 times gc() and
// one construction, which must miss and refill. No minorgc() in this file.
//
// Bound: W + K = 23 executions, exactly 1 + K = 4 slow calls.
//
// Mutants this file exists to kill: the row is not emptied by a major
// collection (1 slow call); the row is never filled (23).
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20, K = 3;
class B { constructor(o) { return o; } }
class F extends B { #p = 5; static get(o) { return o.#p; } }
var sum = 0;
for (var i = 0; i < W + K; i++) {
  if (i >= W) gc();
  var o = {};
  o.a = i;
  new F(o);
  sum += F.get(o) + o.a;
}
assertEq(sum, 5 * (W + K) + 190 + 20 + 21 + 22);
