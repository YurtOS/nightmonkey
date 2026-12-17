// |night-test| census=--site js.rt.initelem:hidden=23:1..4
//
// A minor collection and a private-define row (spec 8.2, "A minor
// collection"): the same sequence as private-define-gc-major.js with
// minorgc() in place of gc(). A minor collection empties every transition
// row when a named add site cached a nursery-born prototype, which depends
// on unrelated code and on the tier, so the row may or may not be emptied.
//
// Sequence at the one site: W = 20 constructions, then K = 3 times
// minorgc() and one construction.
//
// Bound: W + K = 23 executions, between 1 and 1 + K = 4 slow calls.
//
// A behaviour test: no mutant is claimed.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20, K = 3;
class B { constructor(o) { return o; } }
class F extends B { #p = 5; static get(o) { return o.#p; } }
var sum = 0;
for (var i = 0; i < W + K; i++) {
  if (i >= W) minorgc();
  var o = {};
  o.a = i;
  new F(o);
  sum += F.get(o) + o.a;
}
assertEq(sum, 5 * (W + K) + 190 + 20 + 21 + 22);
