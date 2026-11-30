// Error.stack, an Error's fileName/lineNumber/columnNumber and an error
// report's location name compiled frames as the interpreter does, with each
// frame's exact line and column (#57). Compiled frames sit on no engine
// activation: the engine asks the tier for them (the forEachFrame hook) and
// merges them with its own; each frame's position is the site word it
// stores before it calls out (FrameLayout::site). The same assertions are
// the language's answer in the interpreter lane.
//
// The positions below are this file's lines and columns: keep the code
// where it is, or update them.

// Each frame as "name:line:col", newest first (the global frame has no
// name), from "name@file:line:col"; self-hosted frames are not in a stack
// string.
function frames(e) {
  return e.stack.split("\n").filter(Boolean)
    .map(l => l.replace(/@.*?:(\d+):(\d+)$/, ":$1:$2")).join(" ");
}
function expect(e, want, line, col) {
  assertEq(frames(e), want);
  assertEq(e.lineNumber, line);
  assertEq(e.columnNumber, col);
  assertEq(e.fileName.endsWith("error-stack-frames.js"), true, e.fileName);
}

function leaf(x) { return new Error("e" + x); }
function mid(x) { var e = leaf(x + 1); return e; }
function top(x) { return mid(x * 2); }

// Compiled -> compiled -> compiled -> Error: every frame, at its call.
for (var i = 0; i < 3; i++) {
  expect(top(i), "leaf:26:27 mid:27:31 top:28:26 :32:10", 26, 27);
}

// An engine error from a compiled op (a helper throws the TypeError): the
// op's position.
function getY(o) { return o.x.y; }
function viaGetY(o) { return getY(o); }
for (var i = 0; i < 3; i++) {
  var caught = null;
  try { viaGetY({}); } catch (err) { caught = err; }
  assertEq(caught instanceof TypeError, true);
  expect(caught, "getY:37:20 viaGetY:38:30 :41:16", 37, 20);
}

// Through a self-hosted builtin (not in the string) into compiled code.
function mk(x) { return new Error("m"); }
expect([1].map(mk)[0], "mk:47:25 :48:12", 47, 25);

// Interpreted frames above and below compiled ones (eval'd code stays
// interpreted: the tier compiles this file's scripts only).
var interpTop = eval("(function interpTop() { return new Error('i'); })");
function callsInterp() { return interpTop(); }
assertEq(frames(callsInterp()), "interpTop:1:32 callsInterp:53:33 :54:17");
function compiledLeaf() { return new Error("c"); }
var interpMid = eval("(function interpMid() { return compiledLeaf(); })");
function callsInterpMid() { return interpMid(); }
expect(callsInterpMid(), "compiledLeaf:55:34 interpMid:1:32 callsInterpMid:57:36 :58:8", 55, 34);

// A compiled generator resumed from C++ calls out from its own frame.
function* gen() { yield 1; yield new Error("g"); }
var it = gen();
it.next();
expect(it.next().value, "gen:61:34 :64:11", 61, 34);

// Deep recursion of direct compiled calls.
function down(n) { return n == 0 ? new Error("d") : down(n - 1); }
var deep = frames(down(50)).split(" ");
assertEq(deep.length, 52);
assertEq(deep[0], "down:67:36");
assertEq(deep[1], "down:67:53");
assertEq(deep[50], "down:67:53");
assertEq(deep[51], ":68:19");

// Frames whose variable region is past extra actuals (the walk's vp rebase):
// `arguments`, a rest parameter and apply forwarding, called with more
// actuals than formals; and a direct construct.
function usesArgs(a) { return arguments.length > 1 ? new Error("a") : null; }
function callsArgs() { return usesArgs(1, 2, 3); }
function usesRest(a, ...xs) { return xs.length ? new Error("r") : null; }
function callsRest() { return usesRest(1, 2, 3); }
function applied(a, b) { return new Error("p"); }
function viaApply() { return applied.apply(null, arguments); }
function callsApply() { return viaApply(1, 2, 3, 4); }
function Ctor() { this.e = new Error("c"); }
function callsCtor() { return new Ctor().e; }
for (var i = 0; i < 3; i++) {
  assertEq(frames(callsArgs()), "usesArgs:78:54 callsArgs:79:31 :88:19");
  assertEq(frames(callsRest()), "usesRest:80:50 callsRest:81:31 :89:19");
  assertEq(frames(callsApply()), "applied:82:33 viaApply:83:38 callsApply:84:32 :90:19");
  assertEq(frames(callsCtor()), "Ctor:85:28 callsCtor:86:31 :91:19");
}

// An exception leaving a destructuring closes its iterator: return() runs
// while the frame's last call (the one that threw) is gone.
function thrower() { throw 1; }
var closeStack = null;
var iterable = {
  [Symbol.iterator]() {
    return { next() { return { value: undefined, done: false }; },
             return() { closeStack = frames(new Error("x")); return {}; } };
  }
};
function destructure(it) { try { var [a = thrower(1, 2, 3)] = it; } catch (e) {} }
for (var i = 0; i < 3; i++) {
  destructure(iterable);
  assertEq(closeStack, "return:101:45 destructure:104:43 :106:14");
}
