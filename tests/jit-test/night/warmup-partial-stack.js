// Error.stack across a partially compiled batch (#57's exactness, with a
// deferred build): a generator started before the build stays interpreted,
// and so does a self-hosted builtin the warm-up never called, while the
// scripts around them run compiled. Every frame keeps the interpreter's
// line and column; the same assertions are the language's answer in every
// lane. scripts/test-inproc-warmup.py checks the batch was partial.
//
// The positions below are this file's lines and columns: keep the code
// where it is, or update them.
function frames(e) {
  return e.stack.split("\n").filter(Boolean)
    .map(l => l.replace(/@.*?:(\d+):(\d+)$/, ":$1:$2")).join(" ");
}
function mkErr(x) { return new Error("p" + x); }
function* gen() { var v = yield 1; yield mkErr(v); }
function viaForEach() {
  var r;
  [1].forEach(function each(v) { r = mkErr(v); });
  return r;
}
function viaGen(it) { return it.next(7).value; }
function hot(x) { return x + 1; }

var it = gen();
assertEq(it.next().value, 1);

// The build happens inside one of these calls.
var s = 0;
for (var i = 0; i < 100000; i++) s = hot(s);
assertEq(s, 100000);

// Compiled mkErr under the interpreted generator under compiled viaGen.
var e1 = viaGen(it);
assertEq(frames(e1), "mkErr:14:28 gen:15:42 viaGen:21:33 :33:16");
assertEq(e1.lineNumber, 14);
assertEq(e1.columnNumber, 28);
// Compiled mkErr and each under Array.prototype.forEach (interpreted, and
// self-hosted, so not in the string) under compiled viaForEach.
for (var i = 0; i < 3; i++) {
  assertEq(frames(viaForEach()), "mkErr:14:28 each:18:38 viaForEach:18:7 :40:19");
}
