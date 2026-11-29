// Exception types, thrown values and control flow out of compiled code. The
// messages are compared in exception-messages.js.
function prop(o) { return o.x.y; }
function call(f) { return f(); }
function range(n) { return new Array(n); }
function conv(s) { return BigInt(s); }
function thrower(v) { throw v; }
var probes = [
  function () { return prop({}); },
  function () { return prop(null); },
  function () { return call(42); },
  function () { return range(-1); },
  function () { return conv("1.5"); },
  function () { return thrower(-0); },
  function () { return thrower({ toString: function () { return "custom"; } }); },
  function () { return undefinedName; },
  function () { "use strict"; Object.freeze([1]).push(2); },
];
for (var r = 0; r < 20; r++) {
  for (var i = 0; i < probes.length; i++) {
    try {
      probes[i]();
      if (r === 19) print(i, "no exception");
    } catch (e) {
      if (r === 19) print(i, e && e.constructor && e.constructor.name, typeof e === "number" ? e : "");
    }
  }
}
// finally blocks run on the way out of a compiled frame.
function unwind() {
  try {
    prop(undefined);
  } finally {
    print("finally ran");
  }
}
try {
  unwind();
} catch (e) {
  print("caught", e.constructor.name);
}
