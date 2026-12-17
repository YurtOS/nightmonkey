// |night-test| census=--site js.rt.checkprivatefield:throwhas=22:2..2 --allow-exit 36:19 --allow-exit 31:50
//
// The inline arm of a private field's presence check compares the
// receiver's shape with its row's (spec 8.3, "Shape compare, on a paired
// check"). `S` has a base class, so its field is in the initializer-function
// form: one check, paired with one define.
//
// Sequence at the one check: W = 20 constructions over fresh `{}` (the
// first calls the helper, and the define's helper fills the row; the rest
// are hits), one over `o` (a hit), then a second over `o`, which now has the
// shape that holds the field: a miss, and the helper throws the TypeError.
//
// Bound: W + 2 = 22 executions, 2 slow calls (the cold miss and the second
// construction over `o`). That throw leaves compiled code twice, and both
// exits are allowed: at the check, in the field's initializer function, and
// in the constructor that called it.
//
// Mutant this file exists to kill: the shape compare dropped. The second
// construction over `o` then answers "absent" and the define resets the
// field to 0 with no error.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const W = 20;
class B { constructor(o) { return o; } }
class S extends B { #x = 0; static set(o) { o.#x = 5; } static get(o) { return o.#x; } }
for (var i = 0; i < W; i++) {
  var fresh = {};
  new S(fresh);
  assertEq(S.get(fresh), 0);
}
var o = {};
new S(o);
S.set(o);
var error = null;
try {
  new S(o);
} catch (e) {
  error = e;
}
assertEq(error instanceof TypeError, true);
assertEq(S.get(o), 5);
