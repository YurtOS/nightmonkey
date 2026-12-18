class Kpriv4 { #x = 0; #y = -1; #z = 2; #w = 3; constructor(a, b) { this.a = a; this.b = b; } }
function run(C, n) { var o; for (var i = 0; i < n; i++) o = new C(1, 2); return o; }
function go(n) { return run(Kpriv4, n); }
var WARM = 5, WARM_N = 20000, REPS = 7, N = 2000000;
for (var k = 0; k < WARM; k++) go(WARM_N);
var t = [];
for (var r = 0; r < REPS; r++) { var t0 = dateNow(); go(N); t.push(dateNow() - t0); }
var ms = t.slice().sort(function (a, b) { return a - b; });
print("Kpriv4 ms " + t.map(function (x) { return x.toFixed(2); }).join(" ") +
      " best_ns " + (ms[0] * 1e6 / N).toFixed(1) + " median_ns " + (ms[REPS >> 1] * 1e6 / N).toFixed(1));
