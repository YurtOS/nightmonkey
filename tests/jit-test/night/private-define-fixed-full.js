// |night-test| census=--site js.rt.initelem:hidden=20:20..20
//
// The populate of a private-define row caches a fixed slot only (spec 8.2,
// "Fixed-slot only", file 2 of 2): fresh same-shape receivers whose fixed
// slots are all in use, so the private field lands in a dynamic slot and no
// row is filled. `F` has a base class: the initializer-function form, one
// lowered define.
//
// Sequence at the one site: W = 20 receivers, each a `{}` with four
// properties added by assignment: word 0 (a literal with properties would be
// a stamped object with SLOTS, which misses for another reason), and as many
// properties as an empty literal has fixed slots. The count is 4 for a `{}`
// made in the top-level script (plan step 0.6, run with the populate: the same
// file with three properties has 1 slow call in 20, with four or five 20).
//
// Bound: W = 20 executions, every one a slow call.
//
// Mutant this file exists to kill: the populate admits a dynamic slot (the
// slow calls drop to 1).
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
class F extends B { #p = 0; static get(o) { return o.#p; } static set(o, v) { o.#p = v; } }
var sum = 0;
for (var i = 0; i < W; i++) {
  var o = {};
  o.a = i; o.b = 0; o.c = 0; o.d = 0;
  new F(o);
  F.set(o, F.get(o) + i);
  sum += F.get(o) + o.a;
  assertEq(Object.keys(o).join(), "a,b,c,d");
}
assertEq(sum, 2 * 190);
