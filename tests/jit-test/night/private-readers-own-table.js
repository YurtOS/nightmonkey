// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=602:1..1
// |night-test| census=--allow-exit 68:12 --allow-exit 71:3
//
// The slot table's own-row loop (NightShapeForAdd) with an opaque entry in
// the own row: it must read the entry as no name (LayoutRowKey), never as
// the atom of its index. The alias is `nightTestLane` (atom 0, the module's
// first name; the only private id has index 0), so this file starts with
// `nightTestLane()` and holds one private-bearing row family. Mutant L3
// proves the alias. Known weakness: a change of the atom order can silently
// stop this file from killing it.
//
// The census directives: C5's define site ran 602 times with one slow call,
// the cold one, so every C5 object asserted below was built by the inline
// arm.
const lane = nightTestLane();
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV = 0x40000, TYPES = 0x10000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => (nightClassWord(o) & ~TYPES) >>> 0;
const aot = lane === "aot";
const PD = v => ({ value: v, writable: true, enumerable: true, configurable: true });
const ALIAS = "nightTestLane";

// Rows: [P, a] (stamped) and its extension [P, a, b, alias], which
// predicts the alias at slot 3.
class C5 { #q = 0; constructor(i, f) { this.a = i; if (f) this.init(); } init() { this.b = 1; this.nightTestLane = 2; } get q() { return this.#q; } }
var c5;
for (var i = 0; i < 300; i++) { c5 = new C5(i, false); new C5(i, true); }
if (aot) {
  const w = word(c5);
  assertEq(!constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0 && (w & ADV) === 0, true, "[P, a] stamped, eligible: " + w.toString(16));
}

// The alias first: the table places it at slot 3, where the extension
// predicts it: SLOTS, eligible; then `b` at slot 2. Read as P, the own
// row's pair (alias, 0) would shadow the extension's (alias, 3): the alias
// is not placed at 3 and the word goes advance-ineligible.
var o = new C5(1, false), w0 = word(o);
Object.defineProperty(o, ALIAS, PD(8));
assertEq(Object.keys(o).join(), "a," + ALIAS);
if (aot) assertEq(word(o), w0, "the alias first: SLOTS kept, eligible");
Object.defineProperty(o, "b", PD(9));
if (aot) assertEq(word(o), w0, "then b: SLOTS kept, eligible");
// Control: `b` first, then the alias.
var o2 = new C5(1, false), w2 = word(o2);
Object.defineProperty(o2, "b", PD(9));
Object.defineProperty(o2, ALIAS, PD(8));
if (aot) assertEq(word(o2), w2, "control b then the alias: eligible");
assertEq(o.q, 0);
