// NaN payloads through typed arrays and arithmetic. The engine canonicalises
// a NaN read from a typed array; compiled code must not let another NaN
// pattern reach a Value.
var f64 = new Float64Array(4);
var u32 = new Uint32Array(f64.buffer);
var f32 = new Float32Array(4);
function readNaN(i) { return f64[i]; }
function arith(x) { return x * 2 + 1; }
function cvt(x) { f32[0] = x; return f32[0]; }
u32[0] = 0x00000001; u32[1] = 0x7ff00000; // signalling NaN, payload 1
u32[2] = 0xdeadbeef; u32[3] = 0xfff8dead; // negative quiet NaN, payload
for (var n = 0; n < 50; n++) {
  var a = readNaN(0), b = readNaN(1);
  if (n === 49) {
    print(a, b, arith(a), arith(b), cvt(a), cvt(b), Math.sqrt(-1), 0 / 0, Infinity - Infinity);
    var copy = new Float64Array(2);
    copy[0] = a; copy[1] = b;
    var w = new Uint32Array(copy.buffer);
    print(w[0], w[1], w[2], w[3]);
  }
}
