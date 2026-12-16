// |night-test| census=--site js.rt.initelem:hidden=21:2..2
//
// The inline arm of a hidden define compares the key with its row's (spec
// 8.2, "Key compare"): one lowered site, two keys, one receiver shape. Both
// classes come from one class expression, so their defines are one site;
// each evaluation makes a private name of its own.
//
// Sequence at the one site: W = 20 `new A(o)` over fresh `{}` (the first
// calls the helper, which fills the row with A's key; the rest are hits),
// then one `new B2(o2)` over a fresh `{}` of the same shape (a miss on the
// key).
//
// Bound: W + 1 = 21 executions, 2 slow calls. One executing site with all
// 21 says that one site saw both keys.
//
// Mutant this file exists to kill: the key compare dropped. `o2` then gets
// the shape that holds A's key: `A.has(o2)` and not `B2.has(o2)`.
//
// The loop runs in the top-level script and `make` takes the base class as
// its argument: a function that reads a global lexical binding (a class)
// takes an exit, which a census check refuses.
const W = 20;
class Base { constructor(o) { return o; } }
function make(base) { return class extends base { #x = 0; static has(o) { return #x in o; } }; }
const A = make(Base), B2 = make(Base);
for (var i = 0; i < W + 1; i++) {
  var o = {};
  if (i < W) {
    new A(o);
    assertEq(A.has(o) && !B2.has(o), true);
  } else {
    new B2(o);
    assertEq(B2.has(o) && !A.has(o), true);
  }
}
