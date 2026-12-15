// |night-test| lane-marker=required
//
// Issue #83: a restamp to row T must not publish SLOTS for an object whose
// filled slots hold names other than T's at those positions.
//
// Shapes 1-3: a constructor publishes a prefix row [a] and calls an init
// delegate that completes its full row T and restamps `this` at its
// returns. On one path the delegate instead hands `this` to a helper that
// adds names another constructor's row predicts at those slots (the add
// check keeps SLOTS through that row), and returns. MIR sees the prefix
// stamped at the restamp, the baseline tier the sentinel with the prefix
// as early key. Shape 4: a constructed object stamped with its row [a] is
// filled after construction, and a local restamp advances it to T; on one
// path a helper first adds a name a sibling row predicts. In each, the
// restamp to T passes its other gates (prefix, advance-eligible, slots
// covered), and a typed by-slot read of a T field would read the other
// name's value. The interpreter reads `undefined` in shapes 1-3 (the T
// field was never written) and 2.5 in shape 4 (`b4` was).
//
// The shapes use disjoint property names so their rows stay independent.

const SLOTS = 0x20000, CONSTRUCTING = 0x80000000;
const id = w => w & 0xffff;
const hex = w => "0x" + (w >>> 0).toString(16);
const lane = nightTestLane();
const aot = lane === "aot";
const failures = [];
function check(what, got, want) {
  if (got !== want) failures.push(what + ": got " + got + ", want " + want);
}
// The field count of installed row `row`: nightTestStamp accepts exactly
// that count (on a plain empty object, not under construction, the
// accepted stamp changes nothing).
function rowLength(row) {
  for (var n = 1; n <= 16; n++) {
    try { nightTestStamp({}, row, n, 0); return n; } catch (e) {}
  }
  throw new Error("no field count for row " + row);
}
// The words, compiled tiers only. `good` must carry SLOTS on a published
// row of T's field count with construction over (in these fixtures the
// only such row its keys fit is T): otherwise the setup did not take
// effect and the shape proves nothing. `bad` may keep the
// prefix row (`plen` fields) or no stamp (none, or still the sentinel),
// but never T with SLOTS, and no row with SLOTS other than the prefix.
function checkWords(what, bad, good, tlen, plen) {
  if (!aot) return;
  const wg = nightClassWord(good), wb = nightClassWord(bad);
  const gn = id(wg) ? rowLength(id(wg) - 1) : 0;
  if (!(wg & SLOTS) || (wg & CONSTRUCTING) || gn !== tlen) {
    failures.push(what + ": good word " + hex(wg) + " (row of " + gn + " fields) is not T (" +
                  tlen + " fields) with SLOTS: the setup did not take effect");
    return;
  }
  // Under the sentinel the low half is a set of fields, not a row: the
  // object is unstamped.
  if (wb & CONSTRUCTING) return;
  if (id(wb) === id(wg) && (wb & SLOTS)) {
    failures.push(what + ": bad word " + hex(wb) + " publishes SLOTS on T over own keys " +
                  Object.keys(bad).join());
  } else if (id(wb) !== 0 && (wb & SLOTS) && rowLength(id(wb) - 1) !== plen) {
    failures.push(what + ": bad word " + hex(wb) + " publishes SLOTS on a row of " +
                  rowLength(id(wb) - 1) + " fields, not the prefix's " + plen);
  }
}

// Shape 1. Rows [a1], [a1,b1] (T1 through init), [a1,c1] (C1). The bad
// object takes c1 at slot 1 (kept through [a1,c1]); the restamp to [a1,b1]
// leaves b1's slot holding c1.
function C1(a, c) { this.a1 = a; this.c1 = c; }
function setC1(o, v) { o.c1 = v; }
function T1(a, k, v) { this.a1 = a; this.init(k, v); }
T1.prototype.init = function (k, v) {
  if (k) { setC1(this, v); return; }
  this.b1 = 2.5;
};
function readB1(o) { return o.b1; }

// Shape 2. Rows [a2], [a2,x2,c2] (T2 through init), [a2,b2,c2] (Y2). The
// bad object takes b2 then c2 (both kept through [a2,b2,c2]); the restamp
// to [a2,x2,c2] leaves x2's slot holding b2.
function Y2(a, b, c) { this.a2 = a; this.b2 = b; this.c2 = c; }
function setB2C2(o, v) { o.b2 = v; o.c2 = 0.75; }
function T2(a, k, v) { this.a2 = a; this.init(k, v); }
T2.prototype.init = function (k, v) {
  if (k) { setB2C2(this, v); return; }
  this.x2 = 2.5;
  this.c2 = 3.5;
};
function readX2(o) { return o.x2; }

// Shape 3. Rows [a3], [a3,c3,d3] (T3 through init), [a3,x3,b3] (X3). The
// bad object takes c3 (slot 1, kept through [a3,c3,d3]) and b3 (slot 2,
// kept through [a3,x3,b3]) and returns without d3; the restamp to
// [a3,c3,d3] leaves d3's slot holding b3.
function X3(a, x, b) { this.a3 = a; this.x3 = x; this.b3 = b; }
function setB3(o, v) { o.b3 = v; }
function T3(a, k, v) { this.a3 = a; this.init(k, v); }
T3.prototype.init = function (k, v) {
  this.c3 = 1.5;
  if (k) { setB3(this, v); return; }
  this.d3 = 2.5;
};
function readD3(o) { return o.d3; }

// Shape 4. Rows [a4] (B4), [a4,b4,c4] (filled in mk4), [a4,x4,b4,c4]
// (S4). On the bad path setX4 adds x4 at slot 1 (kept through
// [a4,x4,b4,c4], as are b4 and c4 after it); the local restamp to
// [a4,b4,c4] after the fill leaves b4's slot holding x4. setX4 also takes
// S4 objects, so its write's receiver class is not B4's and it is no
// part of B4's fill row.
function B4(a) { this.a4 = a; }
function S4(a, x, b, c) { this.a4 = a; this.x4 = x; this.b4 = b; this.c4 = c; }
function setX4(o, v) { o.x4 = v; }
function mk4(a, k, v) { var o = new B4(a); if (k) setX4(o, v); o.b4 = 2.5; o.c4 = 3.5; return o; }
function readB4(o) { return o.b4; }

var good1, good2, good3, good4;
for (var i = 0; i < 300; i++) {
  new C1(i, i + 0.5);
  new Y2(i, i + 0.5, i + 0.25);
  new X3(i, i + 0.5, i + 0.25);
  setX4(new S4(i, i + 0.5, i, i), 0.5);
  good1 = new T1(i, false, 0);
  good2 = new T2(i, false, 0);
  good3 = new T3(i, false, 0);
  good4 = mk4(i, false, 0);
  assertEq(readB1(good1) + readX2(good2) + readD3(good3) + readB4(good4), 10);
}

var bad1 = new T1(7, true, 1234.5);
var bad2 = new T2(7, true, 1234.5);
var bad3 = new T3(7, true, 1234.5);
var bad4 = mk4(7, true, 1234.5);
assertEq(Object.keys(bad1).join(), "a1,c1");
assertEq(Object.keys(bad2).join(), "a2,b2,c2");
assertEq(Object.keys(bad3).join(), "a3,c3,b3");
assertEq(Object.keys(bad4).join(), "a4,x4,b4,c4");
var r1, r2, r3, r4;
for (var i = 0; i < 5; i++) {
  r1 = readB1(bad1); r2 = readX2(bad2); r3 = readD3(bad3); r4 = readB4(bad4);
}
check("shape 1 readB1", r1, undefined);
check("shape 2 readX2", r2, undefined);
check("shape 3 readD3", r3, undefined);
check("shape 4 readB4", r4, 2.5);
checkWords("shape 1", bad1, good1, 2, 1);
checkWords("shape 2", bad2, good2, 3, 1);
checkWords("shape 3", bad3, good3, 3, 1);
checkWords("shape 4", bad4, good4, 3, 1);
assertEq(failures.join("\n"), "");
