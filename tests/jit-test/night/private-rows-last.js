// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=ctor.publish
// |night-test| mir-lacks=ctor.stamp
// Private last and no delegate: the row [x, #last] is stamped at the return
// through the exact arm only (no publish_this or delegate restamp here).
class CL { x = 1; #last = 2; get last() { return this.#last; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new CL(); s += o.x + o.last; }
assertEq(s, 900);
