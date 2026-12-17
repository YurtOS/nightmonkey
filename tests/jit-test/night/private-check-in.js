// `#x in o` is a different check from the one before a private field's
// define (spec 8.3): it has no inline arm and answers as before, on objects
// with the field, without it, with another class's field of the same name,
// and it throws a TypeError on a value that is not an object. A control:
// results only, the same in both lanes.
class B { constructor(o) { return o; } }
class P extends B { #x = 1; static has(o) { return #x in o; } }
class Q extends B { #x = 2; static has(o) { return #x in o; } }
var seen = [];
for (var i = 0; i < 40; i++) {
  var o = {};
  if (i % 2) new P(o);
  if (i % 3 == 0) new Q(o);
  seen.push((P.has(o) ? "p" : "-") + (Q.has(o) ? "q" : "-"));
  assertEq(P.has(o), i % 2 == 1);
  assertEq(Q.has(o), i % 3 == 0);
}
assertEq(seen.slice(0, 6).join(), "-q,p-,--,pq,--,p-");
assertEq(P.has({}), false);
assertEq(P.has(function () {}), false);
for (var v of [1, "s", null, undefined, Symbol()]) {
  var error = null;
  try {
    P.has(v);
  } catch (e) {
    error = e;
  }
  assertEq(error instanceof TypeError, true);
}
