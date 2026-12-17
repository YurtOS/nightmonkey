// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1 --site js.rt.initelem:hidden=600:1..1 --site js.rt.initelem:hidden=600:1..1 --site js.rt.initelem:hidden=600:1..1 --site js.rt.initelem:hidden=600:1..1
// |night-test| census=--allow-exit 72:462 --allow-exit 99:46 --allow-exit 131:3
//
// End to end on the constructor path: a class with private fields is
// stamped like its public twin. Its finished object has a nonzero id, the
// same for every instance, SLOTS and CLOSED as the twin has, and TYPES
// whenever the twin has TYPES (under --pipeline baseline the private class
// can have TYPES where the twin has not: an implication, not an equality).
// A class whose fields are all private has no row: word 0.
//
// The census directives: the five hidden define sites (Only's, PrivLast's,
// PrivMid's and Priv's two) each made one slow call, the cold one, so every
// object asserted below, the last of its loop, was built by the inline arm.
const SENTINEL = 0x80000000, SLOTS = 0x20000, CLOSED = 0x80000, TYPES = 0x10000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => nightClassWord(o) >>> 0;
const aot = nightTestLane() === "aot";

class Priv { #x = 0; #y = -1; constructor(a, b) { this.a = a; this.b = b; } get xy() { return this.#x + this.#y; } }
class Pub { x = 0; y = -1; constructor(a, b) { this.a = a; this.b = b; } }
class PrivLast { x = 1; #z = 2; constructor(a, b) { this.a = a; this.b = b; } get z() { return this.#z; } }
class PubLast { x = 1; z = 2; constructor(a, b) { this.a = a; this.b = b; } }
class PrivMid { a = 0; #m = 1; b = 2; constructor(i) {} get m() { return this.#m; } }
class PubMid { a = 0; m = 1; b = 2; constructor(i) {} }
var wOnly = -1;
class Only { #only = 5; constructor(i) { if (i === 299) wOnly = word(this); } get only() { return this.#only; } }

// One `new` site per class: a site that sees several constructors predicts
// none, and its objects get no key.
var names = ["Priv", "PrivLast", "PrivMid"];
var last, only, sum = 0;
for (var i = 0; i < 300; i++) {
  last = [
    [new Priv(i, 2), new Priv(i, 3), new Pub(i, 2)],
    [new PrivLast(i, 2), new PrivLast(i, 3), new PubLast(i, 2)],
    [new PrivMid(i), new PrivMid(i), new PubMid(i)],
  ];
  only = new Only(i);
  sum += last[0][0].xy + last[1][0].z + last[2][0].m + only.only;
}
assertEq(sum, 300 * (-1 + 2 + 1 + 5));

if (aot) {
  last.forEach(([p1, p2, q], k) => {
    const tag = names[k];
    const [w1, w2, wq] = [word(p1), word(p2), word(q)];
    assertEq(!constructing(w1) && id(w1) !== 0, true, tag + " stamped: " + w1.toString(16));
    assertEq(id(w2), id(w1), tag + ": one id for every instance");
    assertEq(!constructing(wq) && id(wq) !== 0 && id(wq) !== id(w1), true, tag + " twin: " + wq.toString(16));
    assertEq(w1 & (SLOTS | CLOSED), wq & (SLOTS | CLOSED), tag + ": SLOTS and CLOSED as the twin: " + w1.toString(16) + " " + wq.toString(16));
    assertEq(w1 & SLOTS, SLOTS, tag + ": SLOTS");
    if (wq & TYPES) assertEq(w1 & TYPES, TYPES, tag + ": TYPES as the twin");
  });
  // Privates only: no row, so no word during construction or after.
  assertEq(wOnly, 0, "Only in its constructor");
  assertEq(word(only), 0, "Only finished");
}
