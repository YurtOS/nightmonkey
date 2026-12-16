// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=603:1..1
// |night-test| census=--allow-exit 71:12 --allow-exit 74:3
//
// The add check's own-row search (NightAddPropCheck) with an opaque entry in
// the own row: it must read the entry as no name (LayoutRowKey), never as the
// atom of its index. The alias is `nightTestLane` (atom 0, the module's
// first name; the only private id has index 0), so this file starts with
// `nightTestLane()` and holds one private-bearing row family. Mutant L4
// proves the alias. Known weakness: a change of the atom order can silently
// stop this file from killing it.
//
// The census directives: C4's define site ran 603 times with one slow call,
// the cold one, so every C4 object asserted below was built by the inline
// arm.
const lane = nightTestLane();
const SENTINEL = 0x80000000, SLOTS = 0x20000, ADV = 0x40000, TYPES = 0x10000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const word = o => (nightClassWord(o) & ~TYPES) >>> 0;
const aot = lane === "aot";
const PD = v => ({ value: v, writable: true, enumerable: true, configurable: true });
const ALIAS = "nightTestLane";

// Rows: [P, a] (stamped) and its extension [P, a, b].
class C4 { #p = 0; constructor(i, f) { this.a = i; if (f) this.init(); } init() { this.b = 1; } get p() { return this.#p; } }
var c4;
for (var i = 0; i < 300; i++) { c4 = new C4(i, false); new C4(i, true); }
if (aot) {
  const w = word(c4);
  assertEq(!constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0 && (w & ADV) === 0, true, "[P, a] stamped, eligible: " + w.toString(16));
}

// The alias lands at slot 2, inside the extension's bound, where no row
// predicts it: SLOTS kept, advance-ineligible. Read as P, the own row's
// entry at position 0 would match it at slot 2: SLOTS cleared.
var o = new C4(1, false), w0 = word(o);
Object.defineProperty(o, ALIAS, PD(8));
assertEq(Object.keys(o).join(), "a," + ALIAS);
if (aot) assertEq(word(o), (w0 | ADV) >>> 0, "the alias at slot 2: SLOTS kept, advance-ineligible");
// Controls on siblings: `b`, predicted by the extension, stays eligible;
// `zz` goes ineligible with SLOTS kept (the alias differs from the mutant
// by SLOTS, not by eligibility).
var o2 = new C4(1, false), w2 = word(o2);
Object.defineProperty(o2, "b", PD(8));
if (aot) assertEq(word(o2), w2, "control b: eligible");
var o3 = new C4(1, false), w3 = word(o3);
Object.defineProperty(o3, "zz", PD(8));
if (aot) assertEq(word(o3), (w3 | ADV) >>> 0, "control zz: SLOTS kept, advance-ineligible");
assertEq(o.p, 0);
