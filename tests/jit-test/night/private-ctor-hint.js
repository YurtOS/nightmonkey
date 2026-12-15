// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=L0, 2 types
// |night-test| mir-has=publish_layout
// One class, one constructor: the only guard.ctor lines of the dump are its
// own. After the generic define of #t (row [a, #t, b]) the constructor's
// predicted state has two fields, so the guard before `b` reads "L0, 2".
class T { a = 0; #t = 1; b = 2; get t() { return this.#t; } }
var s = 0;
for (var i = 0; i < 300; i++) { var o = new T(); s += o.a + o.b + o.t; }
assertEq(s, 900);
