// |night-test| lane-marker=required
//
// Issue #83: a restamp to row T must not publish SLOTS for an object whose
// filled slots hold names other than T's at those positions.
//
// Each shape: a constructor publishes a prefix row [a] and calls an init
// delegate that completes its full row T and restamps `this` at its
// returns. On one path the delegate instead hands `this` to a helper that
// adds names another constructor's row predicts at those slots (the add
// check keeps SLOTS through that row), and returns. The restamp to T then
// passes its gates (prefix id, advance-eligible, slots covered) and a
// typed by-slot read of a T field reads the other name's value. The
// interpreter reads `undefined`.
//
// The shapes use disjoint property names so their rows stay independent.

const SLOTS = 0x20000;
const id = w => w & 0xffff;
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
// A word with SLOTS on row R claims the object's first |R| slots hold R's
// names. `good` holds its own row's names in insertion order, so where
// `bad` carries SLOTS on the row `good` is stamped with, their first |R|
// keys must agree. (Whichever row a correct restamp leaves `bad` on, the
// prefix [a] or no stamp, this holds.)
function checkWord(what, bad, good) {
  if (!aot) return;
  const wb = nightClassWord(bad), wg = nightClassWord(good);
  if ((wb & SLOTS) === 0 || id(wb) === 0 || id(wb) !== id(wg)) return;
  const n = rowLength(id(wb) - 1);
  const kb = Object.keys(bad).slice(0, n).join(), kg = Object.keys(good).slice(0, n).join();
  if (kb !== kg) {
    failures.push(what + ": word 0x" + (wb >>> 0).toString(16) + " publishes SLOTS on a row of " +
                  n + " fields named " + kg + " over own keys " + Object.keys(bad).join());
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

var good1, good2, good3;
for (var i = 0; i < 300; i++) {
  new C1(i, i + 0.5);
  new Y2(i, i + 0.5, i + 0.25);
  new X3(i, i + 0.5, i + 0.25);
  good1 = new T1(i, false, 0);
  good2 = new T2(i, false, 0);
  good3 = new T3(i, false, 0);
  assertEq(readB1(good1) + readX2(good2) + readD3(good3), 7.5);
}

var bad1 = new T1(7, true, 1234.5);
var bad2 = new T2(7, true, 1234.5);
var bad3 = new T3(7, true, 1234.5);
assertEq(Object.keys(bad1).join(), "a1,c1");
assertEq(Object.keys(bad2).join(), "a2,b2,c2");
assertEq(Object.keys(bad3).join(), "a3,c3,b3");
var r1, r2, r3;
for (var i = 0; i < 5; i++) { r1 = readB1(bad1); r2 = readX2(bad2); r3 = readD3(bad3); }
check("shape 1 readB1", r1, undefined);
check("shape 2 readX2", r2, undefined);
check("shape 3 readD3", r3, undefined);
checkWord("shape 1", bad1, good1);
checkWord("shape 2", bad2, good2);
checkWord("shape 3", bad3, good3);
assertEq(failures.join("\n"), "");
