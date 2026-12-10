// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
//
// The test-only shell globals of a -DNIGHT_TEST_HOOKS=ON build (shell/nightshell.cpp):
// nightTestLane, nightClassWord, nightTestStamp.
const SENTINEL = 0x80000000, SLOTS = 0x20000, CLOSED = 0x80000, TYPES = 0x10000, RANGES = 0x40000000;
const key = w => (w >>> 18) & 0xfff, id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;

const lane = nightTestLane();
assertEq(lane === "aot" || lane === "interpreter", true);
const aot = lane === "aot";

var last = 0, foreign = 0, own = 0, rowA = 0, rowP = 0;
class P {
  x = 0;
  y = -1;
  constructor(a, probe) {
    this.z = a;
    if (probe) {
      // After the last field: still under the sentinel where the tier stamps
      // at the return (baseline), already stamped where it publishes at the
      // last field (MIR).
      last = nightClassWord(this);
      if (aot) {
        // A's row is not this allocation's: the stamp helper refuses.
        nightTestStamp(this, rowA, 1, SLOTS);
        foreign = nightClassWord(this);
        // Its own row: the helper stamps a word that is still constructing.
        nightTestStamp(this, rowP, 3, SLOTS);
        own = nightClassWord(this);
      }
    }
  }
}
class A { constructor(a) { this.a = a; } }
class A2 { constructor(a) { this.a = a; } }
class B { constructor(a, b) { this.a = a; this.b = b; } }
var p, q, bare, r, s;
for (var i = 0; i < 300; i++) { p = new P(i, false); bare = q; q = new A(i); r = new B(i, i); s = new A2(i); }
const wp = nightClassWord(p), wr = nightClassWord(r), ws = nightClassWord(s);
rowA = id(nightClassWord(q)) - 1;
rowP = id(wp) - 1;
const rowB = id(wr) - 1;
new P(1, true);
// `q` gets B's second field: its row [a] is a prefix of B's [a, b], and the
// add keeps its stamp.
q.b = 5;
const wq = nightClassWord(q);

// What nightTestStamp refuses: it throws and the word stays as it was. In the
// AOT lane each call is the accepted restamp below with one argument changed.
// In the interpreter lane nothing is installed: a call that keeps the row id
// read from a (zero) word passes -1 and is refused for it, others fail an
// earlier argument check, and the last two pass row 0, valid but for the
// missing row.
function refused(...args) {
  var threw = false;
  try { nightTestStamp(...args); } catch (e) { threw = true; }
  assertEq(threw, true, JSON.stringify(args.slice(1)));
  assertEq(nightClassWord(q), wq);
}
const good = [rowB, 2, SLOTS | CLOSED, id(wq), 0, 0, 0];
const change = (i, v) => good.map((g, k) => k === i ? v : g);
for (var bad of [-1, NaN, 1.5, 2 ** 32 + Math.max(rowB, 0), 0xffff, 60000, "1", undefined]) refused(q, ...change(0, bad));
// Not the row's field count: short, long, wrapped.
for (var bad of [-1, 1.5, 1, 3, 17, 2 ** 32 + 2]) refused(q, ...change(1, bad));
for (var bad of [-1, SLOTS + 0.5, SLOTS | SENTINEL, SLOTS | 0x40000, SLOTS | 1, 2 ** 32 + SLOTS]) refused(q, ...change(2, bad));
// Not a row, or not a proper prefix of the target row: P's row, and B's own.
for (var bad of [-1, 1.5, 60001, 0x10000, 2 ** 32 + id(wq), id(wp), id(wr)]) refused(q, ...change(3, bad));
// A2's row has A's fields under another id: equal, so not a proper prefix.
refused(q, rowA, 1, SLOTS, id(ws), 0, 0, 0);
// (No empty row to try: a class without fields gets no layout.)
refused(q, rowB);
refused(q, rowB, 2, SLOTS, 0);
refused(1, rowB, 2, SLOTS);
var threw = false;
try { nightClassWord(1); } catch (e) { threw = true; }
assertEq(threw, true);

if (aot) {
  // Finished instances: a stamped id and SLOTS; four classes, four ids.
  for (var w of [wp, wq, wr, ws]) assertEq(!constructing(w) && id(w) !== 0 && (w & SLOTS) !== 0, true);
  assertEq(new Set([id(wp), id(wq), id(wr), id(ws)]).size, 4);
  assertEq(nightClassWord(new (class { constructor() {} })()), 0);
  // The stamp helper in the constructor: never the foreign row; its own row
  // exactly when the word was still constructing.
  assertEq(foreign, last);
  if (constructing(last)) {
    assertEq(key(last), id(wp));
    assertEq(id(last), 0b111);
    assertEq(own >>> 0, (id(wp) | SLOTS) >>> 0);
  } else {
    assertEq(id(last), id(wp));
    assertEq(own, last);
  }
  // TYPES and RANGES are claims about values under one layout's predictions,
  // which only the compiler can establish: a script may not keep them.
  for (var bad of [TYPES, RANGES, SLOTS | TYPES, SLOTS | RANGES]) refused(q, ...change(2, bad));
  // The restamp helper: through a prefix id it advances, keeping the kept
  // bits and setting CLOSED (q holds exactly B's fields); not without the
  // prefix, and not an object without the slots.
  nightTestStamp(q, rowB, 2, SLOTS, 0, 0, 0, 0);
  assertEq(nightClassWord(q), wq);
  const wbare = nightClassWord(bare);
  nightTestStamp(bare, ...good);
  assertEq(nightClassWord(bare), wbare);
  nightTestStamp(q, ...good);
  assertEq(nightClassWord(q), id(wr) | SLOTS | CLOSED);
  assertEq(q.a + q.b, 304);
} else {
  for (var v of [last, foreign, own, wp, wq, wr, ws]) assertEq(v, 0);
  refused(q, ...good);
  // Integers in range, a field count, keepable bits, no prefix: refused only
  // because row 0 is not installed (good's row id here is -1).
  refused(q, 0, 1, SLOTS, 0, 0, 0, 0);
  refused(q, 0, 1, SLOTS);
}
