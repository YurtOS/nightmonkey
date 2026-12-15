// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=ctor.publish
// |night-test| mir-lacks=restamp
// |night-test| mir-lacks=ctor.stamp
// |night-test| mir-lacks=L0, 2
// A two-phase class with its private in the prefix row: the row [x, #last]
// has a private id, so it is stamped on its own key only (ctor.publish, the
// exact arm) and no restamp to it is emitted. Once ctor.publish has stamped
// `this` before the call, no later guard may expect it under construction
// with all its fields ("L0, 2").
class L { x = 1; #last = 2; constructor() { this.init(); } init() { this.c = 3; }
          get last() { return this.#last; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new L(); s += o.x + o.c + o.last; }
assertEq(s, 300 * 6);
