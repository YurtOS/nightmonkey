class P { constructor(a) { this.x = a; this.y = 1; } }
function run(n) { var t = 0; for (var i = 0; i < n; i++) t += new P(i).x; return t; }
for (var k = 0; k < 4; k++) assertEq(run(500), 124750);
