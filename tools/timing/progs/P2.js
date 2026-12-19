class P2 { #x = 0; #y = -1 }
// The constructor is a parameter, not a global read in the loop: a read of
// the global lexical binding there (check.binding) exits after a major GC.
function run(C, n) { var o; for (var i = 0; i < n; i++) o = new C(); return o; }
var WARM = 5, WARM_N = 20000, REPS = 7, N = 2000000;
for (var k = 0; k < WARM; k++) run(P2, WARM_N);
var t = [];
for (var r = 0; r < REPS; r++) {
  var t0 = dateNow();
  run(P2, N);
  t.push(dateNow() - t0);
}
var ms = t.slice().sort(function (a, b) { return a - b; });
print("P2 ms " + t.map(function (x) { return x.toFixed(2); }).join(" ") +
      " best_ns " + (ms[0] * 1e6 / N).toFixed(1) + " median_ns " + (ms[REPS >> 1] * 1e6 / N).toFixed(1));
