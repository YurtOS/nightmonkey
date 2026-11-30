// -0 through arithmetic, Math and conversions, in hot functions the AOT
// lane compiles. print shows -0 as "0"; the observation hook prints its bits.
function mul(a, b) { return a * b; }
function neg(a) { return -a; }
function sub(a, b) { return a - b; }
function div(a, b) { return a / b; }
function mod(a, b) { return a % b; }
var cases = [
  [0, -1], [-0, 1], [-0, -0], [0, 0], [-1, 0], [1e-320, -1e-10], [-5, 5],
];
for (var round = 0; round < 50; round++) {
  for (var i = 0; i < cases.length; i++) {
    var a = cases[i][0], b = cases[i][1];
    if (round === 49) {
      print(mul(a, b), neg(a), sub(a, a), div(a, b === 0 ? Infinity : b), mod(a, b || 1));
      print(Math.round(-0.4), Math.ceil(-0.5), Math.trunc(-0.9), Math.sign(-0), Math.min(0, -0),
            Math.max(-0, 0), Math.atan2(-0, 1), Math.fround(-0), Math.abs(-0), -0 + 0, -0 - 0);
      print(Number("-0"), parseFloat("-0"), +"-0.0", Math.imul(0, -1), (-0) | 0, -0 >>> 0);
    }
  }
}
