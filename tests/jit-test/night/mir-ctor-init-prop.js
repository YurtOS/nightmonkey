// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-lacks=js.rt.initprop
//
// With the engine's inline_simple_field_initializers on, a base class whose
// instance fields are all simple (number literals, plain names) has its
// constructor define them itself with InitProp, then the constructor's own
// stores follow. The constructor-layout path (ctor_set) must take those
// defines as field adds, so the object stays under construction and is
// published at its last store; a define left to the generic runtime op exits
// every construction to baseline (nightmonkey#53). The second header line
// has the runner fail this file if the compiled module still holds that op.
// A define ignores a setter on the prototype chain, which a store would call.

class P {
  x = 0;
  y = -1;
  constructor(a) { this.z = a; }
  sum() { return this.x + this.y + this.z; }
}
function runP(n) { var t = 0; for (var i = 0; i < n; i++) t += new P(i).sum(); return t; }
for (var k = 0; k < 6; k++) assertEq(runP(500), 124750 - 500);

// A define does not call an inherited setter; a store would.
var calls = 0;
class Q {
  x = 5;
  constructor(a) { this.w = a; }
  sum() { return this.x + this.w; }
}
Object.defineProperty(Q.prototype, "x", { set(v) { calls++; }, configurable: true });
function runQ(n) { var t = 0; for (var i = 0; i < n; i++) t += new Q(i).sum(); return t; }
for (var k = 0; k < 6; k++) assertEq(runQ(500), 124750 + 2500);
assertEq(calls, 0);

// Fields only, no constructor store: published at the last define.
class F { a = 1; b = 2; get() { return this.a + this.b; } }
function runF(n) { var t = 0; for (var i = 0; i < n; i++) t += new F().get(); return t; }
for (var k = 0; k < 6; k++) assertEq(runF(500), 1500);
