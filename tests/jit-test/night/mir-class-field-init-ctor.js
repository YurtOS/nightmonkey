// A class whose fields are initialized by the engine's field-initializer
// call (`.initializers[0]`, run from the constructor's prologue) and whose
// constructor then stores to `this`. The initializer adds its fields to the
// object under construction before the constructor's own stores, so the
// predicted layout (the constructor's stores alone) is not what the object
// holds. The add must reach the engine's add check, which retires the claims
// the early class word made; an inline add that skipped it left the object
// stamped as the shorter layout, and a typed read of `z` returned the first
// field's slot.

class P {
  x = 0;
  constructor(a) { this.z = a; }
  sum() { return this.z; }
}
function run(n) {
  var t = 0;
  for (var i = 0; i < n; i++) t += new P(i).sum();
  return t;
}
for (var k = 0; k < 6; k++) assertEq(run(500), 124750);

// Two fields, the second read together with the constructor's own store.
class Q {
  x = 0;
  y = 0;
  constructor(a) { this.z = a; }
  sum() { return this.x + this.y + this.z; }
}
function runQ(n) {
  var t = 0;
  for (var i = 0; i < n; i++) t += new Q(i).sum();
  return t;
}
for (var k = 0; k < 6; k++) assertEq(runQ(500), 124750);

// Fields with values, read back by name after construction.
class R {
  a = 3;
  b = "s";
  constructor(c) { this.c = c; }
}
function runR(n) {
  var t = 0;
  for (var i = 0; i < n; i++) {
    var r = new R(i);
    t += r.a + r.c + r.b.length;
  }
  return t;
}
for (var k = 0; k < 6; k++) assertEq(runR(500), 3 * 500 + 124750 + 500);

// A derived class: its fields are initialized after `super()` returns. This
// case read correctly before the fix too; it pins the shape.
class Base {
  constructor(a) { this.a = a; }
}
class D extends Base {
  x = 0;
  constructor(a, z) { super(a); this.z = z; }
  sum() { return this.a + this.x + this.z; }
}
function runD(n) {
  var t = 0;
  for (var i = 0; i < n; i++) t += new D(i, 2 * i).sum();
  return t;
}
for (var k = 0; k < 6; k++) assertEq(runD(500), 124750 * 3);
