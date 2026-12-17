// The shell tears the context down with a collection in progress (spec 8.2,
// "Teardown with a collection pending"). A control: the file passes on its
// results and the shell's exit status; it has no census directive and
// claims no mutant.
//
// Sequence: a retained heap, so that startgc(1) leaves the collection
// unfinished; W = 20 constructions at one private-define site; then, as the
// file's last statements, startgc(1) and an assertion that gcstate() is
// "Mark". With startgc the phase the spec names, "Prepare", was not
// reachable in this shell: marking has begun when the file ends, so this
// does not show the engine reaching the start of marking after the runtime's
// state is gone.
const W = 20;
var keep = [];
for (var i = 0; i < 20000; i++) keep.push({a: i, b: [i]});
class B { constructor(o) { return o; } }
class F extends B { #p = 5; static get(o) { return o.#p; } }
var sum = 0;
for (var i = 0; i < W; i++) {
  var o = {};
  o.a = i;
  new F(o);
  sum += F.get(o) + o.a;
}
assertEq(sum, 5 * W + 190);
assertEq(keep.length, 20000);
startgc(1);
assertEq(gcstate(), "Mark");
