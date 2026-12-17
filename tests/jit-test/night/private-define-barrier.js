// |night-test| census=--site js.rt.initelem:hidden=20:1..3
//
// The inline arm of a hidden define runs the post-write barrier (spec 8.2,
// "Value barrier"): a tenured receiver, a nursery value whose only
// reference is the private slot. `V` has a base class and an object
// initializer: the initializer-function form, one lowered define.
//
// Sequence at the one site: W = 20 receivers `{}` of one shape, made old by
// one minorgc(); W constructions, each storing a fresh `{n: i}` (the first
// calls the helper, which fills the row; the rest are hits); one minorgc();
// then every value is read back through the private.
//
// Bound: W = 20 executions, 1 slow call, and one more allowed for each of
// the two minorgc() calls (a minor collection may empty the row): 1..3.
// Neither call is between two defines, so 1 is expected.
//
// Mutant this file exists to kill: the post barrier dropped. The values of
// the arm's stores are then not kept by the second minorgc().
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
var next = 0;
class V extends B { #v = {n: next++}; static get(o) { return o.#v; } }
var receivers = [];
for (var i = 0; i < W; i++) receivers.push({});
minorgc();
for (var i = 0; i < W; i++) new V(receivers[i]);
minorgc();
// Allocate over the nursery the values were in.
var fill = [];
for (var i = 0; i < 2000; i++) fill.push({n: -1, m: [i]});
var sum = 0;
for (var i = 0; i < W; i++) {
  var v = V.get(receivers[i]);
  assertEq(typeof v, "object");
  assertEq(v.n, i);
  sum += v.n;
}
assertEq(sum, 190);
