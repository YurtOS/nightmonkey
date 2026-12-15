// |night-test| lane-marker=required
// |night-test| setpref=experimental.inline_simple_field_initializers=true
//
// Spec section 4 and 8, the pref-on fallbacks: a constructor with a
// `.call(this)` delegate keeps its public row, resolved callee or not, and
// its private lands where the row predicts a public name. A class
// constructor is never inlined at a `new` site (mir/build/calls/inline.rs),
// so every variant is compiled standalone; the try/catch variants only vary
// the body.
const SENTINEL = 0x80000000, SLOTS = 0x20000;
const id = w => w & 0xffff;
const constructing = w => (w & SENTINEL) !== 0;
const aot = nightTestLane() === "aot";
function helper() { this.z = 1; }
// A callee the analysis cannot see: made from source text at run time.
var unknown = Function("this.z = 1;");
var w = 0;
function check(word, resolved) {
  // Read at the top of the constructor body, right after the inlined
  // private define: the private landed at slot 0, where the row predicts a
  // public name, so SLOTS is gone; and where the word is still constructing
  // (it is not for the unresolved variants in the MIR pipeline) the private
  // set no field bit.
  if (!aot) return;
  assertEq(word & SLOTS, 0);
  if (constructing(word)) {
    assertEq(id(word) & 1, 0);
  } else {
    // Only the unresolved variants, and only published: an id, no SLOTS.
    assertEq(resolved, false);
    assertEq(id(word) !== 0, true);
  }
}
class Res { #p = 5; constructor(pr) { if (pr) w = nightClassWord(this); helper.call(this); this.a = 1; }
            get p() { return this.#p; } }
class ResS { #p = 5; constructor(pr) { try { if (pr) w = nightClassWord(this); } catch (e) { throw e; }
                                       helper.call(this); this.a = 1; }
             get p() { return this.#p; } }
class Unr { #p = 5; constructor(pr) { if (pr) w = nightClassWord(this); unknown.call(this); this.a = 1; }
            get p() { return this.#p; } }
class UnrS { #p = 5; constructor(pr) { try { if (pr) w = nightClassWord(this); } catch (e) { throw e; }
                                          unknown.call(this); this.a = 1; }
             get p() { return this.#p; } }
// The `new` sites are in functions of their own: the global script is not
// compiled by the MIR pipeline, so a `new` in it inlines nothing.
function mkRes(pr) { return new Res(pr); }
function mkResS(pr) { return new ResS(pr); }
function mkUnr(pr) { return new Unr(pr); }
function mkUnrS(pr) { return new UnrS(pr); }
var s = 0;
for (var i = 0; i < 300; i++) {
  var pr = i === 299;
  var a = mkRes(pr); if (pr) check(w, true);
  var b = mkResS(pr); if (pr) check(w, true);
  var c = mkUnr(pr); if (pr) check(w, false);
  var d = mkUnrS(pr); if (pr) check(w, false);
  s += a.p + a.z + a.a + b.p + b.z + b.a + c.p + c.z + c.a + d.p + d.z + d.a;
  assertEq(Object.keys(c).join(), "z,a");
}
assertEq(s, 300 * 4 * 7);
