// An object literal that MIR's escape analysis keeps virtual is allocated
// later, where it escapes (pea's materialization) or where an exit needs it
// (sroa's and pea's rebuilds). That allocation can fail like the literal's
// own: past the GC heap limit it must end in the engine's out-of-memory
// exception, as in the interpreter, not in a trap (#57: Node never reported
// its heap limit with the tier on).
gcparam('maxBytes', 32 * 1024 * 1024);

var keep = new Array(1000000).fill(0);

// The literal escapes only at the return: pea materializes it there. Three
// fields, so the million kept literals are well past the 32 MiB limit.
function make(j) {
  return { j, a: j, b: j };
}

function fill() {
  for (var j = 0; j < 1e8; j++) {
    keep[j % 1000000] = make(j);
  }
}

var caught = null;
try {
  fill();
} catch (e) {
  caught = e;
}
keep = null;
gc();
if (caught !== "out of memory") {
  throw new Error("expected the out-of-memory exception, got " + String(caught));
}
