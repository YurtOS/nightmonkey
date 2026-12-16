// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1
// |night-test| census=--allow-exit 63:209 --allow-exit 63:163 --allow-exit 74:23 --allow-exit 83:11 --allow-exit 95:0 --allow-exit 95:3 --allow-exit 99:0 --allow-exit 104:13
//
// D9, routes a and c (private-stamp-matrix.js has b, d, e, f): a keyless
// constructing word may not take a row with an opaque entry, through the
// stamp or the restamp helper; it may take a named row (the control).
//
// The receiver is a function constructor reached through a polymorphic
// `new` site: constructing with key 0 in the AOT tier and under
// --mir-stress (there on every other call), word 0 under --pipeline
// baseline (measured). Each row takes the first of a few receivers whose
// word is not 0 and runs when that word is constructing and keyless; it is
// skipped when every receiver's word is exactly 0, and any third state
// fails. A regression that made the word 0
// in the AOT tier too would skip them silently: mutants D4a and D4b are
// required kills in the strict AOT tier for that reason.
//
// The census directives: C's define site ran 300 times with one slow call,
// the cold one, so `c`, whose row is read below, was built by the inline
// arm. (The census run is made in the AOT tiers without --mir-stress only,
// where the rows below run.)
const SENTINEL = 0x80000000, SLOTS = 0x20000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const aot = nightTestLane() === "aot";

// Rows: C [P, a]; N [c2, a2], a named two-field row.
var probe = null;
class C { #p = 0; constructor(i) { this.a = i; } }
class N { constructor(i) { this.c2 = i; this.a2 = i; } }
function K2(i) { this.u = i; this.v = i; if (probe) probe(this); }
class Ka { constructor(i) { this.m = 1; } }
function mk(K, i) { return new K(i); }
var c, n;
for (var i = 0; i < 300; i++) { c = new C(i); n = new N(i); new K2(i); mk(i % 3 ? Ka : K2, i); }

if (aot) {
  // A sample's row: its stamped id, or its early key while a row with an
  // opaque entry is not yet stamped by the helpers (red under baseline).
  const rowOf = o => { const w = nightClassWord(o); return (constructing(w) ? key(w) : id(w)) - 1; };
  const rowC = rowOf(c), rowN = rowOf(n);
  assertEq(rowC >= 0 && rowN >= 0 && rowC !== rowN, true, "two rows: " + nightClassWord(c).toString(16) + " " + nightClassWord(n).toString(16));
  let ran = 0, skipped = 0;
  for (const [target, restamp, tag, stamps] of [
    [rowC, false, "a  stamp [P, a]", false],
    [rowN, false, "a' stamp [c2, a2] (named control)", true],
    [rowC, true, "c  restamp [P, a]", false],
    [rowN, true, "c' restamp [c2, a2] (named control)", true],
  ]) {
    let before = 0, after = 0, o = null;
    probe = r => {
      if (before !== 0 || nightClassWord(r) === 0) return;
      o = r;
      before = nightClassWord(r);
      if (restamp) nightTestStamp(r, target, 2, SLOTS, 0, 0, 0, 0);
      else nightTestStamp(r, target, 2, SLOTS);
      after = nightClassWord(r);
    };
    for (let j = 0; j < 4 && before === 0; j++) mk(K2, j);
    probe = null;
    if (before === 0) {
      skipped++;
      continue;
    }
    assertEq(Object.getOwnPropertyNames(o).join(), "u,v", tag + " slots");
    assertEq(constructing(before) && key(before) === 0, true, tag + ": neither keyless nor 0: " + before.toString(16));
    ran++;
    // A keyless word has no SLOTS to keep: the stamp is the id alone.
    if (stamps) assertEq(after, target + 1, tag + ": stamped");
    else assertEq(after, before, tag + ": refused");
  }
  assertEq(ran === 4 || skipped === 4, true, "all rows run, or none: ran " + ran);
}
