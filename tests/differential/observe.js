// The AOT differential runner's observation hook (scripts/aot-differential.py).
// Loaded in both lanes, after the test harness and right before the test, it
// makes the numbers that print and SameValue hide visible: every -0 or NaN
// passed to print/printErr/putstr, and every NaN `actual` an assertion
// accepts (assertEq, reportCompare, test262's assert.sameValue and
// assert.notSameValue), is printed as one line
//   NIGHT-DIFF <where> <the 16 hex digits of its IEEE-754 bits>
// (big-endian, read through a Float64Array/Uint8Array view), so -0 against 0
// and one NaN payload against another are differences in stdout. Other
// numbers print exactly already. The runner compares these lines with the
// rest of stdout and strips them from what it passes on to the harness.
//
// Everything used after load is captured at load: a test may replace the
// globals it touches. Wrappers keep the original's name and length.
(function (global) {
  "use strict";
  var apply = Reflect.apply;
  var defineProperty = Object.defineProperty;
  var f64 = new Float64Array(1);
  var u8 = new Uint8Array(f64.buffer);
  var HEX = "0123456789abcdef";
  var out = global.print;
  if (typeof out !== "function") {
    return;
  }

  function hidden(x) {
    return typeof x === "number" && (x !== x || x === 0);
  }
  function record(where, x) {
    f64[0] = x;
    var s = "";
    for (var i = 7; i >= 0; i--) {
      var b = u8[i];
      s += HEX[b >> 4] + HEX[b & 15];
    }
    apply(out, undefined, ["NIGHT-DIFF " + where + " " + s]);
  }
  function wrap(holder, name, observe) {
    var orig = holder[name];
    if (typeof orig !== "function") {
      return;
    }
    var w = function () {
      observe(arguments);
      return apply(orig, this, arguments);
    };
    defineProperty(w, "name", { value: orig.name, configurable: true });
    defineProperty(w, "length", { value: orig.length, configurable: true });
    holder[name] = w;
  }
  function printed(where) {
    return function (args) {
      for (var i = 0; i < args.length; i++) {
        if (hidden(args[i])) {
          record(where + "[" + i + "]", args[i]);
        }
      }
    };
  }
  function nanAt(where, index) {
    return function (args) {
      var x = args[index];
      if (typeof x === "number" && x !== x) {
        record(where, x);
      }
    };
  }

  wrap(global, "print", printed("print"));
  wrap(global, "printErr", printed("printErr"));
  wrap(global, "putstr", printed("putstr"));
  wrap(global, "assertEq", nanAt("assertEq", 0));
  wrap(global, "reportCompare", nanAt("reportCompare", 1));
  var assert = global.assert;
  if (assert !== null && (typeof assert === "object" || typeof assert === "function")) {
    wrap(assert, "sameValue", nanAt("assert.sameValue", 0));
    wrap(assert, "notSameValue", nanAt("assert.notSameValue", 0));
  }
})(this);
