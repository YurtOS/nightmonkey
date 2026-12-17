// |night-test| census=--site js.rt.checkprivatefield:throwhas=46:7..7 --allow-exit 59:19 --allow-exit 53:51
//
// The inline arm of a private field's presence check answers only while
// the engine's HostEnsureCanAddPrivateElement hook is the engine's default
// (spec 6.2): any other hook, null included, goes to the helper, which runs
// what is installed before the presence test, as the interpreter does.
// `nightTestPrivateHook` (shell/nightshell.cpp) installs the hook.
//
// Four phases at the one check of `H` (initializer-function form), each
// over fresh `{}`:
// 1. W = 20 constructions: the first calls the helper, the rest are hits.
//    1 slow call.
// 2. "refuse", after the hits of phase 1, then R = 3 constructions: each
//    throws the hook's own error and the next field's initializer has not
//    run. R slow calls.
// 3. "default", then W constructions: hits again, on the row phase 1 left.
//    0 slow calls.
// 4. "null", then M = 3 constructions: results as with the default hook.
//    M slow calls.
//
// Bound: 2W + R + M = 46 executions, 1 + R + M = 7 slow calls. Phase 2's
// throw leaves compiled code twice, and both exits are allowed: at the
// check, in the field's initializer function, and in the constructor that
// called it. In the compiled lane the bound shows what the
// runtime published: phase 3 reads 0 only if the arm loaded the engine's
// hook word and found the published default in it, phases 2 and 4 read all
// slow only if it loaded the live word.
//
// W is above (1 + M) / 2 on purpose: with 0 published as the default, the
// arm would miss in phases 1 and 3 and hit in phase 4 (a null hook's word is
// 0), 2W + R slow calls, which must differ from 1 + R + M.
//
// Mutants this file exists to kill: the hook rule dropped (phase 2 then
// constructs with no error); a site left slow after phase 2 (1 + R + W + M
// slow calls); the runtime publishing another word's address, 0 as the
// default, or the two words exchanged (the bound).
//
// The loops run in the top-level script, and `make` takes the base class
// and the later field's initializer, a closure over the log, as arguments:
// a function that reads a global binding takes an exit, which a census
// check refuses.
const W = 20, R = 3, M = 3;
var log = [];
function logger(log, name, v) { return function () { log.push(name); return v; }; }
class B { constructor(o) { return o; } }
function make(base, later) {
  return class extends base { #x = 1; y = later(); static has(o) { return #x in o; } };
}
const H = make(B, logger(log, "later", 2));
var phases = [["", W], ["refuse", R], ["default", W], ["null", M]];
for (var p = 0; p < phases.length; p++) {
  var mode = phases[p][0];
  if (mode) nightTestPrivateHook(mode);
  for (var i = 0; i < phases[p][1]; i++) {
    var o = {}, error = null;
    log.length = 0;
    try {
      new H(o);
    } catch (e) {
      error = e;
    }
    if (mode == "refuse") {
      assertEq(error instanceof Error && !(error instanceof TypeError), true);
      assertEq(error.message, "nightTestPrivateHook: refused");
      assertEq(H.has(o), false);
      assertEq("y" in o, false);
      assertEq(log.join(), "");
    } else {
      assertEq(error, null);
      assertEq(H.has(o), true);
      assertEq(o.y, 2);
      assertEq(log.join(), "later");
    }
  }
}
// The hook belongs to the runtime: leave the engine's default installed.
nightTestPrivateHook("default");
