// |night-test| lane-marker=required
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=entry L
// |night-test| census=--site js.rt.initelem:hidden=41:2..2
//
// The helper and the inline arm of a hidden define leave the same class
// word (spec 8.2, first row): the RANGES bit. Layout [#p, a] with a range
// claim on `a` (it is stored as `i & 7`), the private first, the field in
// the inlined form (a number literal, no base class). The word such an
// object is allocated with has RANGES; the vouched define on the helper
// path clears it, and so must the arm. That the allocation word has the bit
// is not visible here (the define runs before any statement of the body):
// it was read once on a build whose vouch clears nothing (0xc02f0001 at
// this probe), and a Rust test of the allocation word shows it.
//
// Sequence, at one `new` site: W = 20 constructions (the first define of a
// site calls the helper, which fills the site's row; the last ones are built
// by the arm), gc() (it empties the row), one construction (the helper
// again), W more (the arm again). The constructor's first statement probes
// the word: after the fields, before the public store that completes the
// row. The three probed words (arm, helper, arm) are equal, and each has
// the sentinel, the row's early key, SLOTS, the bit of every field added so
// far (0x1) and TYPES, and none has RANGES.
//
// Bound, per define: 2W + 1 = 41 executions, 2 slow calls (the cold one and
// the one after gc()).
//
// Mutants this file exists to kill: the vouch's mask keeps RANGES (the
// helper-built word has it); the arm keeps RANGES (the arm-built words have
// it).
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const SENTINEL = 0x80000000, SLOTS = 0x20000, TYPES = 0x10000, RANGES = 0x40000000;
const aot = nightTestLane() === "aot";
const W = 20;

var seen = 0;
class C { #p = 0; constructor(i) { seen = nightClassWord(this) >>> 0; this.a = i & 7; } static sum(o) { return o.#p + o.a; } }

var sum = 0, probed = [];
for (var i = 0; i < 2 * W + 1; i++) {
  if (i === W) { probed.push(seen); gc(); }
  if (i === W + 1) probed.push(seen);
  sum += C.sum(new C(i));
}
probed.push(seen);
assertEq(sum, 5 * 28);
if (aot) {
  const arm1 = probed[0], helper = probed[1], arm2 = probed[2];
  assertEq((arm1 & SENTINEL) !== 0 && ((arm1 >>> 18) & 0xfff) !== 0, true, "under construction, with its row's key: " + arm1.toString(16));
  assertEq(arm1 & SLOTS, SLOTS, "SLOTS: " + arm1.toString(16));
  assertEq(arm1 & 0xffff, 0x1, "the set of the fields added: " + arm1.toString(16));
  assertEq(arm1 & TYPES, TYPES, "TYPES: " + arm1.toString(16));
  assertEq(arm1 & RANGES, 0, "arm-built: RANGES cleared: " + arm1.toString(16));
  assertEq(helper & RANGES, 0, "helper-built: RANGES cleared: " + helper.toString(16));
  assertEq(arm2 & RANGES, 0, "arm-built again: RANGES cleared: " + arm2.toString(16));
  assertEq(helper, arm1, "the helper-built word is the arm-built one: " + helper.toString(16) + " " + arm1.toString(16));
  assertEq(arm2, arm1, "arm-built again: " + arm2.toString(16) + " " + arm1.toString(16));
}
