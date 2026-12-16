// |night-test| census=--site js.rt.initelem:hidden=20:1..1
//
// The populate of a private-define row caches a fixed slot (spec 8.2, "Fixed-slot
// only", file 1 of 2): fresh same-shape receivers with a free fixed slot.
// `F` has a base class: the initializer-function form, one lowered define.
//
// Sequence at the one site: W = 20 receivers, each a `{}` with one property
// added by assignment (an object literal with properties is a stamped object
// with SLOTS in a compiled function, which the arm sends to the helper; an
// empty literal has word 0, and its fixed slots are the engine's default).
// The first calls the helper, which fills the row; the rest are hits.
//
// Bound: W = 20 executions, 1 slow call.
//
// This file is the hit side of private-define-fixed-full.js, whose mutant
// ("the populate admits a dynamic slot") it does not kill by itself.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
class F extends B { #p = 0; static get(o) { return o.#p; } static set(o, v) { o.#p = v; } }
var sum = 0;
for (var i = 0; i < W; i++) {
  var o = {};
  o.a = i;
  new F(o);
  F.set(o, F.get(o) + i);
  sum += F.get(o) + o.a;
  assertEq(Object.keys(o).join(), "a");
}
assertEq(sum, 2 * 190);
