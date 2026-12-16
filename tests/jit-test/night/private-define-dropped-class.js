// A class and its private name are dropped and collected, and the define
// site is used again by a new evaluation of the class expression (spec 8.2,
// "A dropped class"). A control: results only. It has no census directive
// and claims no mutant: it could show a stale key in a row only if an
// address were reused.
//
// Sequence, R = 4 times: evaluate the class expression, W = 20
// constructions over fresh `{}`, check the field through that class and
// that no earlier receiver has it, drop the class, gc().
const W = 20, R = 4;
class Base { constructor(o) { return o; } }
function make(base, v) { return class extends base { #x = v; static has(o) { return #x in o; } static get(o) { return o.#x; } }; }
var old = {};
(function () { const K0 = make(Base, -1); new K0(old); assertEq(K0.get(old), -1); })();
gc();
var sum = 0;
for (var r = 0; r < R; r++) {
  var K = make(Base, r);
  assertEq(K.has(old), false);
  for (var i = 0; i < W; i++) {
    var o = {};
    new K(o);
    assertEq(K.has(o), true);
    sum += K.get(o);
  }
  new K(old);
  assertEq(K.get(old), r);
  K = null;
  gc();
}
assertEq(sum, W * (0 + 1 + 2 + 3));
