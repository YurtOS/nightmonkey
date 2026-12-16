// |night-test| census=--site js.rt.initelem:hidden=20:20..20
//
// The helper fills a private-define row only for a vouched define (spec
// 8.2, "Vouched only"). A private field can be added to a non-extensible
// object, and the helper does not vouch for that define.
//
// Sequence at the one site: W = 20 fresh `Object.preventExtensions({a: i})`
// receivers of one shape, each with a free fixed slot. `F` has a base
// class: the initializer-function form, one lowered define.
//
// Bound: W = 20 executions, every one a slow call.
//
// Mutant this file exists to kill: the populate without the vouch test (the
// slow calls drop to 1).
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
class F extends B { #p = 7; static get(o) { return o.#p; } }
var sum = 0;
for (var i = 0; i < W; i++) {
  var o = Object.preventExtensions({a: i});
  new F(o);
  assertEq(Object.isExtensible(o), false);
  assertEq(Object.keys(o).join(), "a");
  sum += F.get(o) + o.a;
}
assertEq(sum, 7 * W + 190);
