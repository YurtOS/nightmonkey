// |night-test| census=--site js.rt.initelem:hidden=26:5..5
//
// The helper fills no private-define row while a collection is in progress
// (spec 8.2, "No fill while a collection is in progress"). `F` has a base
// class: the initializer-function form, one lowered define.
//
// Sequence at the one site: a retained heap, so that startgc(1) leaves the
// collection unfinished; W = 20 constructions (the first calls the helper,
// which fills the row; the rest are hits); startgc(1), which empties the
// row, with gcstate() asserted "Mark"; N = 3 constructions, each a miss that
// must not fill, with gcstate() asserted still "Mark"; finishgc(); M = 3
// constructions (the first misses and fills, the rest are hits).
//
// Bound: W + N + M = 26 executions, 1 + N + 1 = 5 slow calls.
//
// Mutant this file exists to kill: both in-progress tests of the fill rule
// dropped (the slow calls drop to 3: cold, after startgc, after finishgc).
// Either test dropped alone survives here; the predicate's unit test kills
// those.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20, N = 3, M = 3;
var keep = [];
for (var i = 0; i < 20000; i++) keep.push({a: i, b: [i]});
class B { constructor(o) { return o; } }
class F extends B { #p = 5; static get(o) { return o.#p; } }
var sum = 0;
for (var i = 0; i < W + N + M; i++) {
  if (i === W) {
    startgc(1);
    assertEq(gcstate(), "Mark");
  }
  if (i === W + N) {
    assertEq(gcstate(), "Mark");
    finishgc();
    assertEq(gcstate(), "NotActive");
  }
  var o = {};
  o.a = i;
  new F(o);
  sum += F.get(o) + o.a;
}
assertEq(sum, 5 * (W + N + M) + 25 * 13);
assertEq(keep.length, 20000);
