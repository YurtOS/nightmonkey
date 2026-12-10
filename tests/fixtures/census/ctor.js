class P { constructor(a) { this.x = a; this.y = 1; } }
var t = 0;
for (var i = 0; i < 500; i++) t += new P(i).x;
assertEq(t, 124750);
