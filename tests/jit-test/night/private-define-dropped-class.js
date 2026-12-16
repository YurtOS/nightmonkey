// A class and its private name are dropped and collected, and the define
// site is used again by a new evaluation of the class expression (spec 8.2,
// "A dropped class"). A control: results only. It has no census directive
// and claims no mutant: it could show a stale key in a row only if an
// address were reused.
//
// Nothing outlives a round that holds the round's private name: the class
// and every receiver that gets its field are locals of `round`, which
// returns before the gc(). The weak references show that the class and its
// last receiver were collected (they do not show the symbol's address was
// freed or reused). `ref` is the reference receiver for the negative brand
// check; no class ever defines its field on it.
//
// `round` must stay a real call: the AOT value stack is traced from its base
// to its top with no liveness (runtime/NightStack.cpp:35-42), so a `K` or `o`
// that lived in the top-level frame would be a root at the gc(). What keeps
// `round` out of that frame is the loop inside it together with the loop
// around its call: a callee with a loop is not inlined at a call that is in
// a loop (compiler/src/wasm/mir/build/calls/inline.rs:475-488). If `round`
// is ever inlined and its slots still hold `K` or `o` at the gc(), the
// WeakRef assertions below fail.
//
// Sequence, R = 4 times: evaluate the class expression, check that `ref`
// lacks the field, W = 20 constructions over fresh `{}` each checked through
// that class, return, gc().
const W = 20, R = 4;
class Base { constructor(o) { return o; } }
function make(base, v) { return class extends base { #x = v; static has(o) { return #x in o; } static get(o) { return o.#x; } }; }
const ref = {};
const weak = [];
function round(r) {
  const K = make(Base, r);
  assertEq(K.has(ref), false);
  let s = 0, o;
  for (let i = 0; i < W; i++) {
    o = {};
    new K(o);
    assertEq(K.has(o), true);
    s += K.get(o);
  }
  weak.push(new WeakRef(K), new WeakRef(o));
  return s;
}
var sum = 0;
for (var r = 0; r < R; r++) {
  sum += round(r);
  clearKeptObjects();
  gc();
  assertEq(weak.length, 2 * (r + 1));
  for (const w of weak) assertEq(w.deref(), undefined);
}
assertEq(Object.getOwnPropertyNames(ref).length, 0);
assertEq(sum, W * (0 + 1 + 2 + 3));
