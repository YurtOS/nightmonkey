// |night-test| setpref=experimental.inline_simple_field_initializers=true
// Spec section 8, the language-level cases for private fields on the
// constructor-layout path. Every assertion holds in the interpreter and in
// every compiled tier: the test is that they agree.
function throwsTypeError(f) { try { f(); } catch (e) { return e instanceof TypeError; } return false; }

// Field orders. Derived over base, both declaration orders.
class OnlyP { #p = 1; #q = 2; sum() { return this.#p + this.#q; } }
class PThenA { #p = 1; a = 2; b = 3; sum() { return this.#p + this.a + this.b; } }
class AThenP { a = 1; #p = 2; b = 3; sum() { return this.a + this.#p + this.b; } }
class PLast { a = 1; b = 2; #p = 3; sum() { return this.a + this.b + this.#p; } }
class Bench { #x = 0; #y = 1; constructor(a, b) { this.a = a; this.b = b; }
              sum() { return this.#x + this.#y + this.a + this.b; } }
class BaseP { #bp = 1; ba = 2; base() { return this.#bp + this.ba; } }
class DerPFirst extends BaseP { #dp = 3; da = 4; der() { return this.#dp + this.da + this.base(); } }
class DerPLast extends BaseP { da = 4; #dp = 3; der() { return this.#dp + this.da + this.base(); } }
class BaseA { ba = 2; #bp = 1; base() { return this.#bp + this.ba; } }
class DerOverA extends BaseA { #dp = 3; da = 4; der() { return this.#dp + this.da + this.base(); } }
var s = 0;
for (var i = 0; i < 300; i++) {
  s += new OnlyP().sum() + new PThenA().sum() + new AThenP().sum() + new PLast().sum() +
       new Bench(i, 1).sum() + new DerPFirst().der() + new DerPLast().der() + new DerOverA().der();
}
assertEq(s, 300 * (3 + 6 + 6 + 6 + 2 + 10 + 10 + 10) + 299 * 300 / 2);

// Invisibility, and the public order.
var o = new AThenP();
assertEq(Object.keys(o).join(), "a,b");
assertEq(JSON.stringify(o), '{"a":1,"b":3}');
assertEq(Object.getOwnPropertySymbols(o).length, 0);
assertEq(Reflect.ownKeys(o).join(), "a,b");
var seen = []; for (var k in o) seen.push(k);
assertEq(seen.join(), "a,b");
assertEq(Object.getOwnPropertyNames(new OnlyP()).length, 0);

// A public "#x" beside the private #x: independent properties.
class Both { #x = 1; constructor() { this["#x"] = 2; } priv() { return this.#x; } }
for (var i = 0; i < 300; i++) { var b = new Both(); assertEq(b.priv(), 1); assertEq(b["#x"], 2); }
assertEq(Object.keys(new Both()).join(), "#x");

// One class body evaluated twice: two classes, two private names, one row.
function make() { return class K { #x = 7; a = 1; static has(o) { return #x in o; } get x() { return this.#x; } }; }
var K1 = make(), K2 = make();
var k1, k2;
for (var i = 0; i < 300; i++) { k1 = new K1(); k2 = new K2(); }
assertEq(K1.has(k1), true); assertEq(K2.has(k2), true);
assertEq(K1.has(k2), false); assertEq(K2.has(k1), false);
assertEq(k1.x, 7);
var getX1 = Object.getOwnPropertyDescriptor(K1.prototype, "x").get;
assertEq(throwsTypeError(() => getX1.call(k2)), true);
assertEq(getX1.call(k1), 7);

// Reflect.construct of two classes with the same new.target, on one warmed site.
class A1 { #x = 1; a = 0; static has(o) { return #x in o; } static x(o) { return o.#x; } }
class A2 { #x = 2; a = 0; static has(o) { return #x in o; } static x(o) { return o.#x; } }
function N() {}
function rc(C) { return Reflect.construct(C, [], N); }
var r1, r2;
for (var i = 0; i < 300; i++) { r1 = rc(A1); r2 = rc(A2); }
assertEq(A1.has(r1), true); assertEq(A2.has(r1), false); assertEq(A1.x(r1), 1);
assertEq(A2.has(r2), true); assertEq(A1.has(r2), false); assertEq(A2.x(r2), 2);
assertEq(Object.getPrototypeOf(r1), N.prototype);

// Double initialization, plain and with a side effect that must not run.
class RB { constructor(o) { return o; } }
class D extends RB { #x = 1; static has(o) { return #x in o; } }
var t = {};
new D(t);
// A warm group over fresh objects first: the check that must fail is then
// one whose site has answered inline (the presence check's arm).
for (var i = 0; i < 20; i++) {
  var fresh = {};
  new D(fresh);
  assertEq(D.has(fresh), true);
}
assertEq(throwsTypeError(() => new D(t)), true);
assertEq(D.has(t), true);
var count = 0;
class D2 extends RB { #x = 1; y = count++; }
// The same warm group; the count starts again after it.
for (var i = 0; i < 20; i++) new D2({});
assertEq(count, 20);
count = 0;
var t2 = {};
new D2(t2);
assertEq(count, 1);
assertEq(throwsTypeError(() => new D2(t2)), true);
assertEq(count, 1);

// A base that initializes its own private and returns another object.
var discarded = [];
class RBase { #b = 1; constructor(other) { discarded.push(this); return other; } static has(o) { return #b in o; } }
class RDer extends RBase { #d = 2; static has(o) { return #d in o; } }
for (var i = 0; i < 300; i++) {
  var other = {}; var got = new RDer(other); var thrown = discarded.pop();
  assertEq(got, other);
  assertEq(RBase.has(thrown), true); assertEq(RDer.has(thrown), false);
  assertEq(RBase.has(other), false); assertEq(RDer.has(other), true);
}

// Finding 6: a foreign private lands on `this` before its first typed public
// store; the typed reads of the public fields stay correct, hot.
class St extends RB { #s = 0; }
class Typed { constructor(i) { new St(this); this.a = i; this.b = i + 0.5; } }
var ta = 0, tb = 0;
for (var i = 0; i < 2000; i++) { var ty = new Typed(i); ta += ty.a; tb += ty.b; }
assertEq(ta, 1999 * 2000 / 2); assertEq(tb, 1999 * 2000 / 2 + 1000);

// Caps: 17 fields, the 17th private; and a private among the first 16 with a
// public 17th.
class C17a { f0 = 0; f1 = 1; f2 = 2; f3 = 3; f4 = 4; f5 = 5; f6 = 6; f7 = 7; f8 = 8; f9 = 9;
             f10 = 10; f11 = 11; f12 = 12; f13 = 13; f14 = 14; f15 = 15; #p = 16;
             sum() { var s = this.#p; for (var k in this) s += this[k]; return s; } }
class C17b { f0 = 0; f1 = 1; f2 = 2; #p = 3; f4 = 4; f5 = 5; f6 = 6; f7 = 7; f8 = 8; f9 = 9;
             f10 = 10; f11 = 11; f12 = 12; f13 = 13; f14 = 14; f15 = 15; f16 = 16;
             sum() { var s = this.#p; for (var k in this) s += this[k]; return s; } }
for (var i = 0; i < 300; i++) { assertEq(new C17a().sum(), 136); assertEq(new C17b().sum(), 136); }

// Frozen and non-extensible receivers, and a Proxy-returning base.
class F extends RB { #f = 1; static has(o) { return #f in o; } }
var fr = Object.freeze({ a: 1 }); new F(fr); assertEq(F.has(fr), true);
var ne = Object.preventExtensions({ a: 1 }); new F(ne); assertEq(F.has(ne), true);
assertEq(throwsTypeError(() => new F(fr)), true);
var traps = 0;
var px = new Proxy({}, { defineProperty() { traps++; return true; }, has() { traps++; return false; },
                         get() { traps++; }, set() { traps++; return true; },
                         getOwnPropertyDescriptor() { traps++; } });
new F(px); assertEq(F.has(px), true); assertEq(traps, 0);

// A private later written with another type, then typed public reads.
class Ch { #v = 1; a = 2; b = 3.5; set(v) { this.#v = v; } get() { return this.#v; } }
var sa = 0, sb = 0, ch;
for (var i = 0; i < 2000; i++) {
  ch = new Ch(); if (i % 2) ch.set("s" + i); else ch.set({ i });
  sa += ch.a; sb += ch.b;
}
assertEq(sa, 4000); assertEq(sb, 7000); assertEq(typeof ch.get(), "string");
