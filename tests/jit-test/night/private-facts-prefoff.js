// |night-test| setpref=experimental.inline_simple_field_initializers=false
// |night-test| lane-marker=required
//
// The programs the pref-off rule protects (spec sections 4 and 8): with the
// pref off the fields are defined by an initializer function and no row may
// change. Also the gate fixture of Verification 6: its facts differ from the
// base's by `private_inits` lines only.
const SENTINEL = 0x80000000, SLOTS = 0x20000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const aot = nightTestLane() === "aot";
function f() { return 7; }
// The regression class, and its public twin: same stamp, same flags.
class Reg { a = 0; b = 1; #p = 2; constructor(v) { this.a = v; } get p() { return this.#p; } }
class RegPub { a = 0; b = 1; constructor(v) { this.a = v; } }
// A repeated public name.
class Rep { a = 0; #p = 1; constructor(v) { this.a = v; } get p() { return this.#p; } }
// No constructor body, privates only.
class Only { #x = 0; #y = 1; get s() { return this.#x + this.#y; } }
// Derived over base, both field orders in each.
class Base1 { #p = 1; a = 2; b = 3; get p() { return this.#p; } }
class Der1 extends Base1 { #q = 4; c = 5; get q() { return this.#q; } }
class Base2 { a = 2; b = 3; #p = 1; get p() { return this.#p; } }
class Der2 extends Base2 { c = 5; #q = 4; get q() { return this.#q; } }
// A non-inlinable initializer, and an init method.
class NonInl { #r = f(); d = f(); e = 1; get r() { return this.#r; } }
class Init { #i = 1; constructor() { this.init(); } init() { this.c = 3; } get i() { return this.#i; } }
var s = 0, reg, pub;
for (var i = 0; i < 300; i++) {
  reg = new Reg(i); pub = new RegPub(i);
  var rep = new Rep(i), only = new Only(), x = new Base1(), y = new Der1(), x2 = new Base2(), y2 = new Der2();
  var z = new NonInl(), n = new Init();
  s += reg.a + reg.b + reg.p + rep.a + rep.p + only.s + x.a + x.b + x.p + y.a + y.c + y.q +
       x2.a + x2.b + x2.p + y2.a + y2.c + y2.q + z.d + z.e + z.r + n.c + n.i;
}
assertEq(s, 2 * (299 * 300 / 2) + 300 * (3 + 1 + 1 + 6 + 11 + 6 + 11 + 15 + 4));
assertEq(Object.keys(reg).join(), "a,b");
if (aot) {
  // Still stamped as before private rows existed: the row of its public twin
  // shape, the same validity bits.
  var wr = nightClassWord(reg), wp = nightClassWord(pub);
  assertEq(constructing(wr), false);
  assertEq(id(wr) !== 0, true);
  assertEq(wr & ~0xffff, wp & ~0xffff);
}
