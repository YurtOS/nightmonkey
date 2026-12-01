// A NaN keeps its sign bit through compiled code, as it does in the
// interpreter: the engine boxes any double that is not a tag as it is, so a
// negated NaN stays negative (nightmonkey#55, seen on x86-64 hosts, whose
// arithmetic NaN is negative; a negation shows it on any host). Both NaNs
// come from the hardware in both lanes (the engine's own 0 / 0 is its
// canonical NaN, a different question).
function negProduct(x) { return -(Infinity * x); }
function negDifference(x) { return -(Infinity - x); }
var a, b;
for (var n = 0; n < 100; n++) {
  a = negProduct(0);
  b = negDifference(Infinity);
}
var f64 = new Float64Array(2);
f64[0] = a;
f64[1] = b;
var u32 = new Uint32Array(f64.buffer);
print(u32[1].toString(16), u32[0].toString(16), u32[3].toString(16), u32[2].toString(16));
print(a, b);
