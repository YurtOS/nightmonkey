// |night-test| census=--site js.rt.checkprivatefield:throwhas=40:1..1 --site js.rt.checkprivatefield:throwhas=40:1..1
//
// A presence check is paired with its define where the two are in the
// constructor itself (the inlined field form, spec 6.1 "Pairing"). `T` has
// no base class and a public field first, so the constructor's object is
// typed when it reaches `#x`: the check and the define then each get their
// own boxed copy of the receiver, two values for one object. The pairing
// follows the copies to the value they are made of.
//
// Two check sites, N = 40 constructions each; at each the first calls the
// helper (the row is empty) and the rest answer from the row: 1 slow call
// per site. A pairing that compares the two copies as they are leaves the
// first site without an arm: 40 slow calls there, and the bound fails.
//
// `run` takes the class as an argument: a function that reads a global
// binding leaves compiled code at `check.binding`.
class T {
  z = 0;
  #x = 4;
  #y = -1;
  static sum(o) { return o.z + o.#x + o.#y; }
  static has(o) { return #x in o && #y in o; }
}

function run(C, n) {
  var o;
  for (var i = 0; i < n; i++) o = new C();
  return o;
}

var last = run(T, 40);
assertEq(T.sum(last), 3);
assertEq(T.has(last), true);
assertEq(T.has({}), false);
