// |night-test| lane-marker=required
// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-has=entry L
// |night-test| census=--site js.rt.initelem:hidden=23:4..4 --site js.rt.initelem:hidden=23:4..4 --site js.rt.initelem:hidden=20:1..1 --allow-exit 50:73
//
// The second case of the arm's class-word rule needs the word's key (spec
// 8.2, "Case 2 needs the word's key"): a hinted site reached by a receiver
// that is under construction for another row.
//
// `Q` (row [#q, #r, b], every field an int32, the inlined form) is built at
// two `new` sites of the top-level script. `new Q(i)` is its own: the
// object carries the key of Q's row. `new K(i)` constructs whatever the
// global binding `K` holds; the only assignment the compiler sees gives it
// `P` (row [#p, a]), so its objects carry the key of P's row, and the file
// then stores `Q` in the binding under a computed name. Q's constructor
// probes the word first, after both defines.
//
// On a receiver keyed for P's row the add check keeps SLOTS and sets bit 0
// for `#q` (entry 0 of P's row is a private's slot too) and clears SLOTS for
// `#r` (entry 1 of P's row is the named field `a`). So the probed word of a
// foreign receiver has P's key and bit 0, and no SLOTS and no bit 1.
//
// Sequence at each of Q's two define sites: W = 20 `new Q` (the first
// calls the helper, the rest are hits), then F = 3 foreign receivers through
// `new K`, every one a slow call: the first on its shape or its word, the
// others on the word's key at a row that holds their shape.
//
// Bound, per define of Q: W + F = 23 executions, 1 + F = 4 slow calls.
// P's own define is a third executing site (read in the first run that
// printed the record): W = 20 executions at `new K`, 1 slow call.
//
// The exit the directive allows (script 50, pc 73) is taken on purpose: the
// `guard.ctor` before Q's public store fails for each of the F foreign
// receivers, which are not under construction for Q's row.
//
// Mutant this file exists to kill: the key test of the second case dropped
// or made against another row. The second and third foreign receivers then
// take the arm at `#r`, which keeps SLOTS and sets bit 1.
const SENTINEL = 0x80000000, SLOTS = 0x20000;
const aot = nightTestLane() === "aot";
const W = 20, F = 3;

var seen = 0;
class P { #p = 0; constructor(i) { seen = nightClassWord(this) >>> 0; this.a = i; } }
class Q { #q = 0; #r = 1; constructor(i) { seen = nightClassWord(this) >>> 0; this.b = i; } static sum(o) { return o.#q + o.#r + o.b; } }
var K = P;
var g = this;

var sum = 0, ownP = 0, ownQ = 0, foreign = [];
for (var i = 0; i < W; i++) sum += Q.sum(new Q(i));
ownQ = seen;
for (var i = 0; i < W + F; i++) {
  if (i === W) { ownP = seen; g[["K"][0]] = Q; }
  var o = new K(i);
  if (i >= W) { sum += Q.sum(o); foreign.push(seen); }
}
assertEq(sum, W + 190 + F + 20 + 21 + 22);
if (aot) {
  // (No helper function here: a compiled function given a word above 2^31
  // takes a guard exit, and a census check refuses an exit it was not told
  // of.)
  const keyP = (ownP >>> 18) & 0xfff, keyQ = (ownQ >>> 18) & 0xfff;
  assertEq((ownQ & SENTINEL) !== 0 && (ownQ & SLOTS) !== 0 && (ownQ & 0xffff) === 3, true, "Q at its own site: " + ownQ.toString(16));
  assertEq((ownP & SENTINEL) !== 0 && keyP !== 0 && keyP !== keyQ, true, "P's row has another key: " + ownP.toString(16) + " " + ownQ.toString(16));
  assertEq(foreign.length, F);
  for (var i = 0; i < F; i++) {
    var w = foreign[i];
    assertEq((w & SENTINEL) !== 0 && ((w >>> 18) & 0xfff) === keyP, true, "a foreign receiver carries P's key: " + w.toString(16));
    assertEq(w & SLOTS, 0, "SLOTS cleared at #r, as the helper leaves it: " + w.toString(16));
    assertEq(w & 0xffff, 1, "bit 0 from #q, no bit 1: " + w.toString(16));
  }
}
