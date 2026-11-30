// A deferred build that fails (scripts/test-inproc-warmup.py makes it fail
// with invalid compiler options) happens inside whatever call reached the
// threshold. The catch below must not be able to swallow it: under
// NIGHT_INPROC_STRICT the run ends; without it the run goes on interpreted.
function hot(x) { return x + 1; }
var s = 0;
try {
  for (var i = 0; i < 100000; i++) s = hot(s);
} catch (e) {
  print('caught ' + e);
  s = -1;
}
assertEq(s, 100000);
print('tier ' + nightTierEnabled());
