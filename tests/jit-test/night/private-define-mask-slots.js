// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=25:6..6
//
// The first case of the arm's class-word rule sends a word with SLOTS to
// the helper (spec 8.2, "Case 1's mask: SLOTS"). The receivers are stamped
// `[a]` objects of a class whose layout has an extension (`fill`), with
// SLOTS and with neither CLOSED nor RANGES, asserted just before the
// define. Their private lands past their own row and inside the extension
// bound, where the add check keeps SLOTS and marks the word
// advance-ineligible (bit 18): a change the arm does not make.
//
// Sequence at the one site: W = 20 fresh `{}` receivers (word 0: the first
// calls the helper, the rest are hits), then M = 5 stamped receivers of one
// shape. The first of them misses on the shape and refills the row; the
// other four match the row's shape and key and miss on the word.
//
// Bound: W + M = 25 executions, 1 + M = 6 slow calls.
//
// Mutant this file exists to kill: SLOTS dropped from the mask. The last
// four stamped receivers then hit and keep a word without bit 18.
//
// Everything runs in the top-level script: a function that reads a global
// lexical binding (a class) takes an exit, which a census check refuses.
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV_INELIGIBLE = 0x40000, CLOSED = 0x80000, RANGES = 0x40000000;
const aot = nightTestLane() === "aot";
const W = 20, M = 5;
class B { constructor(o) { return o; } }
class S extends B { #s = 0; static has(o) { return #s in o; } }
class A { constructor(f) { this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }
for (var i = 0; i < W + M; i++) {
  new A(true);
  var stamped = i >= W;
  var o = stamped ? new A(false) : {};
  var before = nightClassWord(o) >>> 0;
  new S(o);
  var after = nightClassWord(o) >>> 0;
  assertEq(S.has(o), true);
  assertEq(Object.keys(o).join(), stamped ? "a" : "");
  if (aot && stamped) {
    assertEq((before & (SENTINEL | SLOTS | CLOSED | RANGES)) >>> 0, SLOTS, "stamped, SLOTS, neither CLOSED nor RANGES: " + before.toString(16));
    assertEq(after, (before | ADV_INELIGIBLE) >>> 0, "receiver " + i + ": as the helper leaves it: " + after.toString(16));
  }
  if (aot && !stamped) assertEq(before | after, 0, "an empty literal has word 0");
}
