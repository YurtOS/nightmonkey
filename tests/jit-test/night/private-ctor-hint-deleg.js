// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=L0, 0 types
// |night-test| mir-lacks=L0, 1 types
// |night-test| mir-has=ctor.stamp
// The negative case: F2 has a `.call(this)` delegate, so its row is the
// public one and #f is in no row. A private define whose id is not the
// row's next entry must not advance the predicted state.
function helper() { this.z = 1; }
class F2 { #f = 1; constructor() { this.a = 0; helper.call(this); }
           get f() { return this.#f; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new F2(); s += o.a + o.f + o.z; }
assertEq(s, 600);
