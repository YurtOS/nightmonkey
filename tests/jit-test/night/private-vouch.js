// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1 --site js.rt.initelem:hidden=302:1..1 --site js.rt.initelem:hidden=305:6..6
// |night-test| census=--allow-exit 129:5 --allow-exit 121:5 --allow-exit 123:5 --allow-exit 172:0 --allow-exit 172:3
//
// The vouched define (runtime/NightRuntime.cpp night_runtime_init_elem): a
// private field's define that adds a new data property to an extensible
// plain object runs no JS, so it keeps TYPES. A public computed field goes
// through the same helper with a string key and is not vouched. This file
// owns the TYPES bits that private-add-check.js masks out.
//
// The census directives: the define sites of T (300) and C (302) each made
// one slow call, the cold one, so wC, beforeC and the finished `c` and `t`
// are asserted on objects the inline arm built. S's site (305) made six:
// the cold one and the five receivers below whose word has SLOTS or which
// are not plain objects; they reach the helper by design.
const SENTINEL = 0x80000000, SLOTS = 0x20000, TYPES = 0x10000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => nightClassWord(o) >>> 0;
const aot = nightTestLane() === "aot";

var probe = null;
class B { constructor(o) { return o; } }
class S extends B { #s = 0; static has(o) { return #s in o; } }
var kname = "c";
class S2 extends B { [kname] = "str"; }
// Rows: A [a]; A2 [a, b]; C [#p, a]; T [a, #t, b]. Every field an int32.
class A { constructor(f) { this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }
class A2 { constructor(i) { if (probe) probe(this); this.a = i; this.b = i; } }
class C { #p = 0; constructor(i) { if (probe) probe(this); this.a = i; } get p() { return this.#p; } }
class T { a = 0; #t = 1; b = 2; constructor(i) {} get t() { return this.#t; } }
// Their public twins: whether a finished object has TYPES depends on the
// tier (under --pipeline baseline and --mir-stress the twins have none).
class CP { p = 0; constructor(i) { this.a = i; } }
class TP { a = 0; t = 1; b = 2; constructor(i) {} }
var c, t, cp, tp;
for (var i = 0; i < 300; i++) { new A(false); new A(true); new A2(i); c = new C(i); t = new T(i); cp = new CP(i); tp = new TP(i); new S({}); new S2({}); }

// The inlined define of #p keeps the constructing word's TYPES.
var wC = 0;
probe = o => { wC = word(o); };
new C(1);
probe = null;
if (aot) {
  assertEq(constructing(wC) && (wC & SLOTS) !== 0, true, "C constructing: " + wC.toString(16));
  assertEq(wC & TYPES, TYPES, "C after the define of #p: TYPES kept");
}
// The finished [#p, a] and [a, #t, b] objects: stamped with SLOTS, and
// TYPES whenever the public twin has TYPES.
for (const [o, twin, tag] of [[c, cp, "[#p, a]"], [t, tp, "[a, #t, b]"]]) {
  const w = word(o), wt = word(twin);
  if (aot) {
    assertEq(!constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0, true, tag + " finished: " + w.toString(16));
    if (wt & TYPES) assertEq(w & TYPES, TYPES, tag + " finished: TYPES as the twin: " + w.toString(16) + " " + wt.toString(16));
  }
}
assertEq(c.a + c.p + t.a + t.t + t.b, 299 + 0 + 0 + 1 + 2);

// A foreign private on a typed constructing receiver, before its first
// public write: SLOTS cleared (the add check), TYPES kept (the vouch).
var before = 0, after = 0;
probe = o => { before = word(o); new S(o); after = word(o); };
var x = new A2(5);
probe = null;
assertEq(S.has(x), true);
if (aot) {
  assertEq(constructing(before) && (before & (SLOTS | TYPES)) === (SLOTS | TYPES), true, "A2 before: " + before.toString(16));
  assertEq(after, (before & ~SLOTS) >>> 0, "A2 after the foreign private: TYPES without SLOTS");
}

// The same on the [#p, a] receiver C, after its own private: its field
// set and TYPES as after the define of #p; the foreign private lands where
// no row entry predicts it, so SLOTS is cleared, the set and TYPES kept.
var beforeC = 0, afterC = 0;
probe = o => { beforeC = word(o); new S(o); afterC = word(o); };
var y = new C(6);
probe = null;
assertEq(S.has(y) && y.p === 0 && y.a === 6, true);
if (aot) {
  assertEq(constructing(beforeC) && (beforeC & (SLOTS | TYPES)) === (SLOTS | TYPES), true, "C before: " + beforeC.toString(16));
  assertEq(beforeC, wC, "C before the foreign private: the set after #p");
  assertEq(afterC, (beforeC & ~SLOTS) >>> 0, "C after the foreign private: set and TYPES without SLOTS");
}

// A private define on a finished typed [a] object keeps TYPES.
var o = new A(false);
var w0 = word(o);
new S(o);
assertEq(S.has(o), true);
if (aot) {
  assertEq(!constructing(w0) && (w0 & (SLOTS | TYPES)) === (SLOTS | TYPES), true, "[a] before: " + w0.toString(16));
  assertEq(word(o) & TYPES, TYPES, "[a] after a private define: TYPES kept");
}

// A public computed define through the same helper is not vouched: TYPES
// cleared. (Without the private-name test the vouch would keep it.)
var o2 = new A(false);
var w2 = word(o2);
new S2(o2);
assertEq(o2.c, "str");
if (aot) {
  assertEq(!constructing(w2) && (w2 & TYPES) !== 0, true, "[a] before the public define: " + w2.toString(16));
  assertEq(word(o2) & TYPES, 0, "[a] after a public computed define: TYPES cleared");
}

// Arrays and functions: not plain objects, no class word, the field readable.
var arr = [1, 2], fn = function () {};
new S(arr); new S(fn);
assertEq(S.has(arr) && S.has(fn), true);
if (aot) { assertEq(nightClassWord(arr), 0); assertEq(nightClassWord(fn), 0); }
