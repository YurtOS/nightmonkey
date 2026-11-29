// Int32 fast paths at the edges: overflow into doubles, shifts, division
// and remainder that leave int32, string conversion of the results.
function add(a, b) { return a + b; }
function mul(a, b) { return a * b; }
function shl(a, b) { return a << b; }
function shr(a, b) { return a >>> b; }
function div(a, b) { return a / b; }
function rem(a, b) { return a % b; }
var edges = [0, 1, -1, 2147483647, -2147483648, 65536, -65536, 46341, 3];
var acc = [];
for (var r = 0; r < 20; r++) {
  for (var i = 0; i < edges.length; i++) {
    for (var j = 0; j < edges.length; j++) {
      var a = edges[i], b = edges[j];
      if (r === 19) {
        acc.push(add(a, b), mul(a, b), shl(a, b & 31), shr(a, b & 31), div(a, b), rem(a, b));
      }
    }
  }
}
print(acc.join(","));
print(String(2147483647 + 1), (-2147483648) / -1, (-2147483648) % -1, 5 % -0, -5 % 5);
