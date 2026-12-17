// |night-test| census=--site js.rt.checkprivatefield:throwhas=4:3..3 --allow-exit 46:19 --allow-exit 42:50
//
// The inline arm of a private field's presence check (`ThrowHas`, before the
// define) compares the key with its row's (spec 8.3, "Key compare, with the
// other key present"): one lowered check, two keys. Both classes come from
// one class expression, so their checks are one site, paired with one
// define; each evaluation makes a private name of its own.
//
// Sequence at the one check:
// 1. `new A(o1)`: the row is empty, the helper answers; the define's helper
//    fills the row with (the empty shape, A's key).
// 2. `new A(o2)`: a hit on that row.
// 3. `new B2(o1)`: `o1` has the shape that holds A's key: a miss. The define
//    then fills the row with (the shape that holds A's key, B2's key).
// 4. `new A(o2)`: `o2` has the row's shape, and the key is A's, not the
//    row's: a miss, and the helper throws the TypeError.
//
// Bound: 4 executions, 3 slow calls, on one executing site. Step 4's throw
// leaves compiled code twice, and both exits are allowed: at the check, in
// the field's initializer function, and in the constructor that called it.
//
// Mutant this file exists to kill: the key compare dropped. Step 4 then
// hits the row of step 3, answers "absent", and the define sets A's field
// again with no error.
//
// Everything runs in the top-level script and `make` takes the base class
// as its argument: a function that reads a global lexical binding (a class)
// takes an exit, which a census check refuses.
class Base { constructor(o) { return o; } }
function make(base) {
  return class extends base {
    #x = 0;
    static has(o) { return #x in o; }
    static set(o, v) { o.#x = v; }
    static get(o) { return o.#x; }
  };
}
const A = make(Base), B2 = make(Base);
var o1 = {}, o2 = {};
new A(o1);
new A(o2);
A.set(o2, 7);
new B2(o1);
assertEq(A.has(o1) && B2.has(o1), true);
var error = null;
try {
  new A(o2);
} catch (e) {
  error = e;
}
assertEq(error instanceof TypeError, true);
assertEq(A.get(o2), 7);
assertEq(B2.has(o2), false);
