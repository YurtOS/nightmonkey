// Error messages from compiled code, and an uncaught exception's report.
// The interpreter names the expression that failed ("o.x is undefined",
// "f is not a function") and reports an uncaught exception with its location
// and stack; see tests/aot-differential-allow.txt.
function prop(o) { return o.x.y; }
function call(f) { return f(); }
var probes = [
  function () { return prop({}); },
  function () { return prop(null); },
  function () { return call(42); },
];
for (var r = 0; r < 20; r++) {
  for (var i = 0; i < probes.length; i++) {
    try {
      probes[i]();
    } catch (e) {
      if (r === 19) print(i, String(e));
    }
  }
}
prop(undefined);
