// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| lane-marker=required
// |night-test| census=--site js.rt.initelem:hidden=300:1..1
// |night-test| census=--allow-exit 79:8 --allow-exit 57:38 --allow-exit 87:14 --allow-exit 104:49 --allow-exit 113:0
//
// Issue #83 (restamp-slot-names.js, shape 3) with a private-bearing row as
// the extension that keeps SLOTS. Rows [a], [a,c,d] (T through its init
// delegate) and [a,#p,b] (X, a class whose field initializers define a,
// #p, b). The bad T object takes c at slot 1 (kept through [a,c,d]) and b
// at slot 2 (kept through [a,#p,b], whose slot 2 is b), and the delegate
// returns without d. The prefix-advance restamp to [a,c,d] must see that
// slot 2 holds b, not d (NightSlotsHoldRow): no SLOTS on [a,c,d], and the
// compiled read of d is the interpreter's `undefined`.
//
// The census directives: X's define site ran 300 times with one slow call,
// the cold one, so `x`, whose word is asserted below, was built by the
// inline arm.

const SLOTS = 0x20000, CONSTRUCTING = 0x80000000;
const id = w => w & 0xffff;
const hex = w => "0x" + (w >>> 0).toString(16);
const aot = nightTestLane() === "aot";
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

class X { a5 = 0; #p = 1; b5 = 2; constructor(i) {} get p() { return this.#p; } }
function setB5(o, v) { o.b5 = v; }
function T5(a, k, v) { this.a5 = a; this.init(k, v); }
T5.prototype.init = function (k, v) {
  this.c5 = 1.5;
  if (k) { setB5(this, v); wMid = nightClassWord(this); return; }
  this.d5 = 2.5;
};
function readD5(o) { return o.d5; }

var good, x, wMid = 0;
for (var i = 0; i < 300; i++) {
  x = new X(i);
  good = new T5(i, false, 0);
  assertEq(readD5(good) + x.p + x.b5, 5.5);
}
var bad = new T5(7, true, 1234.5);
assertEq(Object.keys(bad).join(), "a5,c5,b5");
var r;
for (var i = 0; i < 5; i++) r = readD5(bad);
check("readD5", r, undefined);
assertEq(bad.b5, 1234.5);
checkWords("private extension", bad, good, 3, 1);
// The extension really is the private-bearing row: an X object is stamped
// with SLOTS on a row of three fields, and the bad object kept SLOTS
// through its add of b5 (else the restamp's slot check is never reached).
if (aot) {
  if (!(wMid & SLOTS))
    failures.push("bad word after b5 " + hex(wMid) + " lost SLOTS: the setup did not take effect");
  const wx = nightClassWord(x);
  if (!(wx & SLOTS) || (wx & CONSTRUCTING) || rowLength(id(wx) - 1) !== 3)
    failures.push("X word " + hex(wx) + " is not a three-field row with SLOTS: the setup did not take effect");
}
assertEq(failures.join("\n"), "");
