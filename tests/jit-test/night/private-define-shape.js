// |night-test| census=--site js.rt.initelem:hidden=41:3..3
//
// The inline arm of a hidden define compares the receiver's shape with its
// row's (spec 8.2, "Shape compare"): one site, one key, two receiver shapes.
// `S` has a base class, so its field is in the initializer-function form:
// one lowered define, with the first case of the class-word rule only.
//
// Sequence at the one site: W = 20 returned `{}` receivers (the first
// calls the helper, which fills the row; the rest are hits), W returned
// receivers with one property `a` (the first misses on the shape and refills
// the row), then one `{}` (the row holds the other shape: a miss). The
// property is added by assignment: an object literal with properties is a
// stamped object with SLOTS in compiled code, which the arm sends to the
// helper whatever its shape; these receivers have word 0.
//
// Bound: 2W + 1 = 41 executions, 3 slow calls, one per change of shape.
//
// Mutant this file exists to kill: the shape compare dropped. The first
// `{a: 1}` receiver then gets the shape `{}` gets with the field, and
// loses `a`.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
class S extends B { #s = 0; static get(o) { return o.#s; } static has(o) { return #s in o; } }
for (var i = 0; i < 2 * W + 1; i++) {
  var o = {};
  var second = i >= W && i < 2 * W;
  if (second) o.a = 1;
  new S(o);
  assertEq(S.has(o), true);
  assertEq(S.get(o), 0);
  assertEq(Object.keys(o).join(), second ? "a" : "");
  assertEq(o.a, second ? 1 : undefined);
}
