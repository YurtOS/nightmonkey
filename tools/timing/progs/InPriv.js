class InPriv { #x = 3; constructor(a, b) { this.a = a; this.b = b; } lp(n) { var s = 0; for (var i = 0; i < n; i++) if (#x in this) s = (s + i) | 0; return s; } }
var O = new InPriv(1, 2);
function go(n) { return O.lp(n); }
var WARM = 5, WARM_N = 20000, REPS = 7, N = 5000000;
for (var k = 0; k < WARM; k++) go(WARM_N);
var t = [];
for (var r = 0; r < REPS; r++) { var t0 = dateNow(); go(N); t.push(dateNow() - t0); }
var ms = t.slice().sort(function (a, b) { return a - b; });
print("InPriv ms " + t.map(function (x) { return x.toFixed(2); }).join(" ") +
      " best_ns " + (ms[0] * 1e6 / N).toFixed(1) + " median_ns " + (ms[REPS >> 1] * 1e6 / N).toFixed(1));
