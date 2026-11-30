// The runtime's inline arms stand for the original builtins, captured as the
// batch is installed. A deferred build installs after the program ran: a
// builtin the program replaced during the warm-up must not be captured as
// the original (scripts/test-inproc-warmup.py checks the build is refused).
Math.floor = Math.ceil;
String.prototype.indexOf = String.prototype.lastIndexOf;
function f(x) { return Math.floor(x) + 'abcabc'.indexOf('b'); }
var s = 0;
for (var i = 0; i < 100000; i++) s += f(1.5);
assertEq(s, 600000);
assertEq(f(1.5), 6);
print('tier ' + nightTierEnabled());
