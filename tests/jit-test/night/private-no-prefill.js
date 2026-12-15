// |night-test| setpref=experimental.inline_simple_field_initializers=true
// |night-test| mir-lacks=new_this.init
// A constructor whose class has a private field is never a prefill
// candidate: its inlined private defines come before the first store of a
// formal, which is where the candidate rule (ctor_formal_prefix) looks. A
// guard for the day that rule is widened past the private defines: today
// this file cannot go red by removing the prefill's opaque stop alone (the
// mutant that would turn it red needs both changes, and was not run). Today
// no class constructor is a candidate at all (measured: a public twin of
// PrivA has no new_this.init either; a function constructor has one). The
// positive control that the directive sees a prefill is mir-new-this-init.js
// (mir-has=new_this.init).
class PrivA { #p = 0; constructor(a) { this.a = a; this.b = 1; } get p() { return this.#p; } }
function mkPriv(i) { return new PrivA(i); }
var s = 0;
for (var i = 0; i < 20000; i++) { var o = mkPriv(i); s += o.a + o.b + o.p; }
assertEq(s, 20000 * 19999 / 2 + 20000);
