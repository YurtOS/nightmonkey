// |night-test| setpref=experimental.inline_simple_field_initializers=true
// The gate fixture of Verification 7 (default pref): classes whose facts are
// expected to change with private rows, beside classes whose facts must not.
function f() { return 7; }
function helper() { this.z = 1; }
class Base1 { #p = 1; a = 2; b = 3; get p() { return this.#p; } }
class Der1 extends Base1 { #q = 4; c = 5; get q() { return this.#q; } }
class NonInl { #r = f(); d = f(); e = 1; get r() { return this.#r; } }
class P2 { #x = 0; #y = 1; get s() { return this.#x + this.#y; } }
class P5 { #x = 0; #y = 1; constructor() { this.init(); } init() { this.c = 3; }
           get s() { return this.#x + this.#y + this.c; } }
class F2 { #f = 1; constructor() { this.a = 0; helper.call(this); } get f() { return this.#f; } }
class M3 { static #s = 1; a = 2; #x = 3; #m() { return this.#x; } get #g() { return this.a; }
           sum() { return this.#m() + this.#g + M3.#s; } }
var s = 0;
for (var i = 0; i < 300; i++) {
  var x = new Base1(), y = new Der1(), z = new NonInl(), p2 = new P2(), p5 = new P5(), f2 = new F2(), m3 = new M3();
  s += x.a + x.b + x.p + y.a + y.c + y.q + z.d + z.e + z.r + p2.s + p5.s + f2.a + f2.f + f2.z + m3.sum();
}
assertEq(s, 300 * (6 + 11 + 15 + 1 + 4 + 2 + 6));
// A two-phase class with a public field, then a private, in its prefix row
// [x, #y] and the extension [x, #y, c]: the full row is the private-bearing
// one (the third constructor-row call site of collect_rows).
class L2 { x = 1; #y = 2; constructor() { this.init(); } init() { this.c = 3; }
           get y() { return this.#y; } }
var t = 0;
for (var i = 0; i < 300; i++) { var l2 = new L2(); t += l2.x + l2.y + l2.c; }
assertEq(t, 300 * 6);
