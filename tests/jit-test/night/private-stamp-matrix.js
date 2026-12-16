// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1 --site js.rt.initelem:hidden=302:1..1
// |night-test| census=--allow-exit 98:23 --allow-exit 89:46 --allow-exit 95:46 --allow-exit 128:0 --allow-exit 128:3 --allow-exit 130:0 --allow-exit 132:0
//
// D9 (runtime/NightLayoutTable.h NightRowStampAllowed): the stamp helpers
// publish a row with an opaque entry only on a word that is constructing
// with that row's own early key. Routes b, d (positive) and e, f (negative)
// of the six; a and c, whose keyless receiver exists only in some tiers,
// are in private-stamp-keyless.js. Each route asserts the receiver's word
// before the hook call on its own, so a failed precondition is never read
// as a refused stamp. Named targets on sibling objects are the controls.
//
// The census directives: the define sites of T (300) and C (302) each made
// one slow call, the cold one, so `c`, `t` and the two C receivers of
// routes b and d were built by the inline arm up to the probe.
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV = 0x40000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const PD = v => ({ value: v, writable: true, enumerable: true, configurable: true });
const aot = nightTestLane() === "aot";

// Rows: C [P, a]; A [a] and its two-phase extension [a, c, d]; T [a, P, b].
var probe = null;
class C { #p = 0; constructor(i) { if (probe) probe(this, "C"); this.a = i; } get p() { return this.#p; } }
class A { constructor(f) { if (probe) probe(this, "A0"); this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }
class T { a = 0; #t = 1; b = 2; constructor(i) {} }
var c, a, acd, t;
for (var i = 0; i < 300; i++) { c = new C(i); a = new A(false); acd = new A(true); t = new T(); }

if (aot) {
  // A sample's row: its stamped id, or its early key while a row with an
  // opaque entry is not yet stamped by the helpers (red under baseline).
  const rowOf = o => { const w = nightClassWord(o); return (constructing(w) ? key(w) : id(w)) - 1; };
  const rowC = rowOf(c), rowA = rowOf(a), rowACD = rowOf(acd), rowT = rowOf(t);
  assertEq(new Set([rowC, rowA, rowACD, rowT]).size === 4 && Math.min(rowC, rowA, rowACD, rowT) >= 0, true, "four rows");

  // b, d: the word constructing with C's own key, both fields in place (the
  // probe adds `a` itself, before the constructor's own write).
  for (const restamp of [false, true]) {
    const tag = restamp ? "d (restamp)" : "b (stamp)";
    let before = 0, after = 0;
    probe = (o, who) => {
      if (who !== "C") return;
      Object.defineProperty(o, "a", PD(1));
      before = nightClassWord(o);
      if (restamp) nightTestStamp(o, rowC, 2, SLOTS, 0, 0, 0, 0);
      else nightTestStamp(o, rowC, 2, SLOTS);
      after = nightClassWord(o);
    };
    const o = new C(1);
    probe = null;
    assertEq(constructing(before) && key(before) === rowC + 1, true, tag + " precondition, C's key: " + before.toString(16));
    assertEq((before & SLOTS) !== 0 && id(before) === 0b11, true, tag + " precondition, SLOTS and set 0b11: " + before.toString(16));
    assertEq(Object.getOwnPropertyNames(o).join(), "a", tag + " slots");
    assertEq(after >>> 0, ((rowC + 1) | SLOTS) >>> 0, tag + ": stamped [P, a] with SLOTS");
    assertEq(o.a + o.p, 1);
  }

  // e: constructing with the key of [a], three slots covered (a, c, d), a
  // restamp through the prefix [a] to [a, P, b]: refused. The same to the
  // named [a, c, d] stamps.
  for (const [target, n, tag] of [[rowT, 3, "e [a, P, b]"], [rowACD, 3, "e' [a, c, d] (named control)"]]) {
    let before = 0, after = 0;
    probe = (o, who) => {
      if (who !== "A0") return;
      Object.defineProperty(o, "a", PD(0));
      Object.defineProperty(o, "c", PD(1));
      Object.defineProperty(o, "d", PD(2));
      before = nightClassWord(o);
      nightTestStamp(o, target, n, SLOTS, rowA + 1, 0, 0, 0);
      after = nightClassWord(o);
    };
    const o = new A(false);
    probe = null;
    assertEq(constructing(before) && key(before) === rowA + 1 && (before & SLOTS) !== 0, true, tag + " precondition: " + before.toString(16));
    assertEq(Object.getOwnPropertyNames(o).join(), "a,c,d", tag + " slots");
    if (target === rowT) assertEq(after, before, tag + ": refused");
    else assertEq(after >>> 0, ((rowACD + 1) | SLOTS) >>> 0, tag + ": stamped");
  }

  // f: stamped [a], advance-eligible, three slots covered: refused to
  // [a, P, b] (no constructing word at all), stamped to [a, c, d].
  for (const [target, tag] of [[rowT, "f [a, P, b]"], [rowACD, "f' [a, c, d] (named control)"]]) {
    const o = new A(false);
    Object.defineProperty(o, "c", PD(1));
    Object.defineProperty(o, "d", PD(2));
    const before = nightClassWord(o);
    assertEq(!constructing(before) && id(before) === rowA + 1 && (before & SLOTS) !== 0 && (before & ADV) === 0, true, tag + " precondition: " + before.toString(16));
    assertEq(Object.getOwnPropertyNames(o).join(), "a,c,d", tag + " slots");
    // The hook accepts [a] as a proper prefix of the target: no throw.
    nightTestStamp(o, target, 3, SLOTS, rowA + 1, 0, 0, 0);
    if (target === rowT) assertEq(nightClassWord(o), before, tag + ": refused");
    else assertEq(nightClassWord(o) >>> 0, ((rowACD + 1) | SLOTS) >>> 0, tag + ": stamped");
  }
}
