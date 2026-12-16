// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1
// |night-test| census=--allow-exit 69:0 --allow-exit 92:12 --allow-exit 94:3
//
// The two extension loops that read a row's entries by name, with an opaque
// entry in the row: the slot table's extension loop (NightShapeForAdd) and
// the add check's extension search (NightAddPropCheck). Each must read an
// opaque entry as no name (LayoutRowKey), never as the atom of its index.
//
// The alias: the file's only private id has index 0, and atom 0 of this
// module is `nightTestLane`, the first name the script references (hence
// `nightTestLane()` first, and one private-bearing row family per file). A
// loop that read `ids[entry & 0x7FFFFFFF]` would take the opaque entry for
// a property named `nightTestLane`. Mutants L1 and L2 prove the alias. Known
// weakness: a change of the atom order can silently stop this file from
// killing them.
//
// The census directives: T's define site ran 300 times with one slow call,
// the cold one, so `t`, whose word is asserted below, was built by the
// inline arm.
const lane = nightTestLane();
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV = 0x40000, TYPES = 0x10000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => (nightClassWord(o) & ~TYPES) >>> 0;
const aot = lane === "aot";
const PD = v => ({ value: v, writable: true, enumerable: true, configurable: true });
const ALIAS = "nightTestLane";

// Rows: A [a] and its extension [a, c, d] (three fixed slots); T [a, P, b].
class A { constructor(f) { this.a = 0; if (f) this.fill(); } fill() { this.c = 1; this.d = 2; } }
class T { a = 0; #t = 1; b = 2; constructor() {} get t() { return this.#t; } }
var a, t;
for (var i = 0; i < 300; i++) { a = new A(false); new A(true); t = new T(); }

const stamped = w => !constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0;
if (aot) {
  const wa = word(a), wt = word(t);
  assertEq(stamped(wa) && (wa & ADV) === 0, true, "[a] stamped, eligible: " + wa.toString(16));
  assertEq(stamped(wt), true, "[a, P, b] stamped: " + wt.toString(16));
  // Both rows installed and related: [a] is a proper prefix of T's row (the
  // hook would throw otherwise). One slot is too few, so nothing changes.
  const p = new A(false), wp = nightClassWord(p);
  nightTestStamp(p, id(wt) - 1, 3, SLOTS, id(wa), 0, 0, 0);
  assertEq(nightClassWord(p), wp);
}

// Slot table, extension loop: `b` first, which the table places at slot 2
// of [a, P, b] (slot 1 stays empty; the add check finds b at its slot:
// unchanged, eligible). Then the alias: no pair for it, the engine appends
// at the span (slot 3, the extension's bound): eligible. With the alias
// read as P, it would be placed in the hole at slot 1: advance-ineligible.
var o = new A(false), w0 = word(o);
Object.defineProperty(o, "b", PD(7));
if (aot) assertEq(word(o), w0, "st-ext: after b, unchanged");
Object.defineProperty(o, ALIAS, PD(8));
assertEq(Object.keys(o).join(), "a,b," + ALIAS);
if (aot) assertEq(word(o), w0, "st-ext: after the alias, SLOTS kept and eligible");

// Add check, extension search: on [a], the alias lands at slot 1, which no
// extension predicts for it: advance-ineligible. With the alias read as P
// at position 1 of [a, P, b], it would stay eligible.
var o2 = new A(false), w2 = word(o2);
Object.defineProperty(o2, ALIAS, PD(8));
if (aot) assertEq(word(o2), (w2 | ADV) >>> 0, "ac-ext: the alias at slot 1, advance-ineligible");
// Controls: the search runs for this receiver (`c` is predicted at slot 1
// by [a, c, d]: eligible), and a name no row predicts goes ineligible.
var o3 = new A(false), w3 = word(o3);
Object.defineProperty(o3, "c", PD(8));
if (aot) assertEq(word(o3), w3, "ac-ext control: c, eligible");
var o4 = new A(false), w4 = word(o4);
Object.defineProperty(o4, "zz", PD(8));
if (aot) assertEq(word(o4), (w4 | ADV) >>> 0, "ac-ext control: zz, advance-ineligible");
assertEq(t.t, 1);
