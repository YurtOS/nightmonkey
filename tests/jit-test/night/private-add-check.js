// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=2:2..2 --site js.rt.initelem:hidden=601:1..1 --site js.rt.initelem:hidden=301:1..1 --site js.rt.initelem:hidden=603:1..1 --site js.rt.initelem:hidden=307:8..8
// |night-test| census=--allow-exit 141:5 --allow-exit 145:5 --allow-exit 143:5 --allow-exit 176:50 --allow-exit 180:19 --allow-exit 184:12 --allow-exit 186:0 --allow-exit 186:3 --allow-exit 189:0 --allow-exit 193:0
//
// The add check for a private name (D6, runtime/NightRuntime.cpp
// NightAddPropCheck): a private define at an opaque slot of the receiver's
// own row keeps SLOTS and, while constructing, sets that field's bit; any
// other private add is handled as before private rows existed. This file
// asserts SLOTS, the field set, the key and advance eligibility only; TYPES
// is masked out everywhere (private-vouch.js owns it).
//
// The census directives: every hidden define site with its executions and
// slow calls. The sites of T (601), C3 (301) and C (603) made one slow call
// each, the cold one: every later define was the inline arm's, so wC, wT
// and the words of the finished C and C3 objects are asserted on arm-built
// objects. G's site (2, both slow: no row, so no hint, and the word has
// SLOTS) and S's (307: the cold one and the seven receivers below, whose
// words have SLOTS or which are not plain objects) reach the helper by
// design. The exits allowed are the file's own: the two expected throws,
// and guards in the helpers above.
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV = 0x40000, CLOSED = 0x80000, TYPES = 0x10000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff, set = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => (nightClassWord(o) & ~TYPES) >>> 0;
const aot = nightTestLane() === "aot";

var probe = null;
class B { constructor(o) { return o; } }
class S extends B { #s = 0; static has(o) { return #s in o; } }
// Rows: A [a] (and its extension [a, c, d]), A2 [a, b], C [#p, a], C3 [#p, a]
// (and its extension [#p, a, b]), T [a, #t, b].
class A { constructor(f) { this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }
class A2 { constructor(i) { if (probe) probe(this); this.a = i; this.b = i; } }
class C { #p = 0; constructor(i) { if (probe) probe(this); this.a = i; } get p() { return this.#p; } }
class C3 { #p = 0; constructor(i) { this.a = i; this.init(); } init() { this.b = 1; } }
class T { a = 0; #t = 1; b = 2; get t() { return this.#t; } }
// Run under another class's key through a mispredicted `new` site.
class G { #q = 0; constructor(i) { if (probe) probe(this); } }
var K = C, KT = T;
function mk(i) { return new K(i); }
function mkT(i) { return new KT(i); }
for (var i = 0; i < 300; i++) { new A(false); new A(true); new A2(i); new C(i); new C3(i); new T(); mk(i); mkT(i); new S({}); }

// Own row, first: right after the inlined define of #p, C's word is
// constructing with C's key, SLOTS kept and field 0 set.
var wC = 0;
probe = o => { wC = word(o); };
new C(1);
const keyC = key(wC);
if (aot) {
  assertEq(constructing(wC), true, "own row: constructing");
  assertEq(keyC !== 0, true, "own row: C's key");
  assertEq(wC & SLOTS, SLOTS, "own row: SLOTS kept");
  assertEq(set(wC), 0b1, "own row: field 0 set");
}

// A foreign private while constructing, before the first public write: on
// a public row ([a, b]: slot 0 is a's), and after C's own private (slot 1 is
// a's). Both land on a named entry: SLOTS cleared, the field set unchanged.
var before = 0, after = 0;
probe = o => { before = word(o); new S(o); after = word(o); };
var x = new A2(5);
assertEq(S.has(x), true); assertEq(x.a + x.b, 10);
if (aot) {
  assertEq(constructing(before) && (before & SLOTS) !== 0 && set(before) === 0, true, "A2 before: " + before.toString(16));
  assertEq(after, (before & ~SLOTS) >>> 0, "A2 after the foreign private: SLOTS cleared, nothing else");
}
var y = new C(6);
assertEq(S.has(y), true); assertEq(y.a + y.p, 6);
if (aot) {
  assertEq(constructing(after) && key(after) === keyC, true, "C after: " + after.toString(16));
  assertEq(after & SLOTS, 0, "C after the foreign private: SLOTS cleared");
  assertEq(set(after), 0b1, "C after the foreign private: field 0 still set");
}

// Occupancy, not identity: G runs under C's key (the site predicted C) and
// its own #q lands at C's opaque slot 0, so SLOTS is kept and field 0 set.
// Documented behaviour, not a guarantee to build on: a reader of an opaque
// slot must not take the row as proof of which private it holds.
var wG = 0;
probe = o => { wG = word(o); };
var hide = [G];
globalThis["K"] = hide[0];
mk(1);
if (aot) {
  assertEq(constructing(wG) && key(wG) === keyC, true, "G under C's key: " + wG.toString(16));
  assertEq(wG & SLOTS, SLOTS, "G under C's key: SLOTS kept");
  assertEq(set(wG), 0b1, "G under C's key: field 0 set");
}
// The foreign private first (spec 6.4): G under T's key ([a, #t, b]) puts
// its private at slot 0, a named entry: SLOTS cleared.
globalThis["KT"] = hide[0];
mkT(1);
if (aot) {
  assertEq(constructing(wG) && key(wG) !== 0 && key(wG) !== keyC, true, "G under T's key: " + wG.toString(16));
  assertEq(wG & SLOTS, 0, "G under T's key: SLOTS cleared");
}
probe = null;

// A private past the own row of a stamped word: o is stamped [a]; T's row
// [a, #t, b] is installed, but no extension predicts a private name, so the
// add keeps SLOTS and marks the word advance-ineligible.
var o = new A(false);
var w0 = word(o);
new S(o);
assertEq(S.has(o), true);
if (aot) {
  assertEq(!constructing(w0) && id(w0) !== 0 && (w0 & SLOTS) !== 0 && (w0 & ADV) === 0, true, "[a] before: " + w0.toString(16));
  assertEq(word(o), (w0 | ADV) >>> 0, "[a] after the private: SLOTS kept, advance-ineligible");
}

// Stamped receivers of a row with an opaque entry. Under --pipeline
// baseline their first stamp is the runtime helper's, so these rows need D9.
// Own row, middle: the finished T is stamped with SLOTS.
var wT = word(new T());
if (aot) assertEq(!constructing(wT) && id(wT) !== 0 && (wT & SLOTS) !== 0, true, "T finished: " + wT.toString(16));
// A foreign private on a stamped [#p, a]: slot 2 is at the row's bound, the
// fast path returns. SLOTS kept, still eligible, CLOSED cleared (by every
// add). The same with the extension [#p, a, b] installed and b added first.
for (const [o2, tag] of [[new C(1), "[#p, a]"], [new C3(1), "[#p, a, b]"]]) {
  const w1 = word(o2);
  new S(o2);
  assertEq(S.has(o2), true);
  if (aot) {
    assertEq(!constructing(w1) && id(w1) !== 0 && (w1 & SLOTS) !== 0 && (w1 & ADV) === 0, true, tag + " before: " + w1.toString(16));
    assertEq(word(o2), (w1 & ~CLOSED) >>> 0, tag + " after the foreign private: SLOTS kept, eligible, CLOSED cleared");
  }
  // A second define of the same private throws before any add.
  const w2 = word(o2);
  var threw = false;
  try { new S(o2); } catch (e) { threw = e instanceof TypeError; }
  assertEq(threw, true, tag + ": second define throws TypeError");
  assertEq(word(o2), w2, tag + ": the word as after the first define");
}

// Arrays and functions: no class word to claim, the field is readable.
var arr = [1, 2], fn = function () {};
new S(arr); new S(fn);
assertEq(S.has(arr) && S.has(fn), true);
if (aot) { assertEq(nightClassWord(arr), 0); assertEq(nightClassWord(fn), 0); }
