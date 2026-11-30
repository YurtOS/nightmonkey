// The differential runner's self-test (scripts/aot-differential.py selftest).
// With the injection on (wasm-jit-runner/src/inject.rs), compiled code reads
// the constant 1234.5 below as -1234.5, so `scale(0)` is -0 in the AOT lane
// and 0 in the interpreter. print shows both as "0"; only the observation
// hook's bit-exact record differs. Keep the constant and the call as they are.
function scale(x) {
  return x * 1234.5;
}
var r;
for (var i = 0; i < 100; i++) {
  r = scale(0);
}
print(r);
