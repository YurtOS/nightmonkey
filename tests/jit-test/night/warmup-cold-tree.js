// A start-up-shaped script: a large tree of which one function runs once.
// With a deferred in-process build (--night-warmup N > 0) the tree never gets
// warm, so nothing compiles and the run costs what the interpreter does
// (scripts/test-inproc-warmup.py checks the stderr side).
var lib = {};
lib.f0 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 0);
  return r.join(',');
};
lib.f1 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 1);
  return r.join(',');
};
lib.f2 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 2);
  return r.join(',');
};
lib.f3 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 3);
  return r.join(',');
};
lib.f4 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 4);
  return r.join(',');
};
lib.f5 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 5);
  return r.join(',');
};
lib.f6 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 6);
  return r.join(',');
};
lib.f7 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 7);
  return r.join(',');
};
lib.f8 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 8);
  return r.join(',');
};
lib.f9 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 9);
  return r.join(',');
};
lib.f10 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 10);
  return r.join(',');
};
lib.f11 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 11);
  return r.join(',');
};
lib.f12 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 12);
  return r.join(',');
};
lib.f13 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 13);
  return r.join(',');
};
lib.f14 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 14);
  return r.join(',');
};
lib.f15 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 15);
  return r.join(',');
};
lib.f16 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 16);
  return r.join(',');
};
lib.f17 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 17);
  return r.join(',');
};
lib.f18 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 18);
  return r.join(',');
};
lib.f19 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 19);
  return r.join(',');
};
lib.f20 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 20);
  return r.join(',');
};
lib.f21 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 21);
  return r.join(',');
};
lib.f22 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 22);
  return r.join(',');
};
lib.f23 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 23);
  return r.join(',');
};
lib.f24 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 24);
  return r.join(',');
};
lib.f25 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 25);
  return r.join(',');
};
lib.f26 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 26);
  return r.join(',');
};
lib.f27 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 27);
  return r.join(',');
};
lib.f28 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 28);
  return r.join(',');
};
lib.f29 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 29);
  return r.join(',');
};
lib.f30 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 30);
  return r.join(',');
};
lib.f31 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 31);
  return r.join(',');
};
lib.f32 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 32);
  return r.join(',');
};
lib.f33 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 33);
  return r.join(',');
};
lib.f34 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 34);
  return r.join(',');
};
lib.f35 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 35);
  return r.join(',');
};
lib.f36 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 36);
  return r.join(',');
};
lib.f37 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 37);
  return r.join(',');
};
lib.f38 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 38);
  return r.join(',');
};
lib.f39 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 39);
  return r.join(',');
};
lib.f40 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 40);
  return r.join(',');
};
lib.f41 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 41);
  return r.join(',');
};
lib.f42 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 42);
  return r.join(',');
};
lib.f43 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 43);
  return r.join(',');
};
lib.f44 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 44);
  return r.join(',');
};
lib.f45 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 45);
  return r.join(',');
};
lib.f46 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 46);
  return r.join(',');
};
lib.f47 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 47);
  return r.join(',');
};
lib.f48 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 48);
  return r.join(',');
};
lib.f49 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 49);
  return r.join(',');
};
lib.f50 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 50);
  return r.join(',');
};
lib.f51 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 51);
  return r.join(',');
};
lib.f52 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 52);
  return r.join(',');
};
lib.f53 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 53);
  return r.join(',');
};
lib.f54 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 54);
  return r.join(',');
};
lib.f55 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 55);
  return r.join(',');
};
lib.f56 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 56);
  return r.join(',');
};
lib.f57 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 57);
  return r.join(',');
};
lib.f58 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 58);
  return r.join(',');
};
lib.f59 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 59);
  return r.join(',');
};
lib.f60 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 60);
  return r.join(',');
};
lib.f61 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 61);
  return r.join(',');
};
lib.f62 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 62);
  return r.join(',');
};
lib.f63 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 63);
  return r.join(',');
};
lib.f64 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 64);
  return r.join(',');
};
lib.f65 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 65);
  return r.join(',');
};
lib.f66 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 66);
  return r.join(',');
};
lib.f67 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 67);
  return r.join(',');
};
lib.f68 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 68);
  return r.join(',');
};
lib.f69 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 69);
  return r.join(',');
};
lib.f70 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 70);
  return r.join(',');
};
lib.f71 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 71);
  return r.join(',');
};
lib.f72 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 72);
  return r.join(',');
};
lib.f73 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 73);
  return r.join(',');
};
lib.f74 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 74);
  return r.join(',');
};
lib.f75 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 75);
  return r.join(',');
};
lib.f76 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 76);
  return r.join(',');
};
lib.f77 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 77);
  return r.join(',');
};
lib.f78 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 78);
  return r.join(',');
};
lib.f79 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 79);
  return r.join(',');
};
lib.f80 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 80);
  return r.join(',');
};
lib.f81 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 81);
  return r.join(',');
};
lib.f82 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 82);
  return r.join(',');
};
lib.f83 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 83);
  return r.join(',');
};
lib.f84 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 84);
  return r.join(',');
};
lib.f85 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 85);
  return r.join(',');
};
lib.f86 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 86);
  return r.join(',');
};
lib.f87 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 87);
  return r.join(',');
};
lib.f88 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 88);
  return r.join(',');
};
lib.f89 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 89);
  return r.join(',');
};
lib.f90 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 90);
  return r.join(',');
};
lib.f91 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 91);
  return r.join(',');
};
lib.f92 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 92);
  return r.join(',');
};
lib.f93 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 93);
  return r.join(',');
};
lib.f94 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 94);
  return r.join(',');
};
lib.f95 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 95);
  return r.join(',');
};
lib.f96 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 96);
  return r.join(',');
};
lib.f97 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 97);
  return r.join(',');
};
lib.f98 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 98);
  return r.join(',');
};
lib.f99 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 99);
  return r.join(',');
};
lib.f100 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 100);
  return r.join(',');
};
lib.f101 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 101);
  return r.join(',');
};
lib.f102 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 102);
  return r.join(',');
};
lib.f103 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 103);
  return r.join(',');
};
lib.f104 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 104);
  return r.join(',');
};
lib.f105 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 105);
  return r.join(',');
};
lib.f106 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 106);
  return r.join(',');
};
lib.f107 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 107);
  return r.join(',');
};
lib.f108 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 108);
  return r.join(',');
};
lib.f109 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 109);
  return r.join(',');
};
lib.f110 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 110);
  return r.join(',');
};
lib.f111 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 111);
  return r.join(',');
};
lib.f112 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 112);
  return r.join(',');
};
lib.f113 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 113);
  return r.join(',');
};
lib.f114 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 114);
  return r.join(',');
};
lib.f115 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 115);
  return r.join(',');
};
lib.f116 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 116);
  return r.join(',');
};
lib.f117 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 117);
  return r.join(',');
};
lib.f118 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 118);
  return r.join(',');
};
lib.f119 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 119);
  return r.join(',');
};
lib.f120 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 120);
  return r.join(',');
};
lib.f121 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 121);
  return r.join(',');
};
lib.f122 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 122);
  return r.join(',');
};
lib.f123 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 123);
  return r.join(',');
};
lib.f124 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 124);
  return r.join(',');
};
lib.f125 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 125);
  return r.join(',');
};
lib.f126 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 126);
  return r.join(',');
};
lib.f127 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 127);
  return r.join(',');
};
lib.f128 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 128);
  return r.join(',');
};
lib.f129 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 129);
  return r.join(',');
};
lib.f130 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 130);
  return r.join(',');
};
lib.f131 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 131);
  return r.join(',');
};
lib.f132 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 132);
  return r.join(',');
};
lib.f133 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 133);
  return r.join(',');
};
lib.f134 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 134);
  return r.join(',');
};
lib.f135 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 135);
  return r.join(',');
};
lib.f136 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 136);
  return r.join(',');
};
lib.f137 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 137);
  return r.join(',');
};
lib.f138 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 138);
  return r.join(',');
};
lib.f139 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 139);
  return r.join(',');
};
lib.f140 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 140);
  return r.join(',');
};
lib.f141 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 141);
  return r.join(',');
};
lib.f142 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 142);
  return r.join(',');
};
lib.f143 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 143);
  return r.join(',');
};
lib.f144 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 144);
  return r.join(',');
};
lib.f145 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 145);
  return r.join(',');
};
lib.f146 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 146);
  return r.join(',');
};
lib.f147 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 147);
  return r.join(',');
};
lib.f148 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 148);
  return r.join(',');
};
lib.f149 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 149);
  return r.join(',');
};
lib.f150 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 150);
  return r.join(',');
};
lib.f151 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 151);
  return r.join(',');
};
lib.f152 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 152);
  return r.join(',');
};
lib.f153 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 153);
  return r.join(',');
};
lib.f154 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 154);
  return r.join(',');
};
lib.f155 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 155);
  return r.join(',');
};
lib.f156 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 156);
  return r.join(',');
};
lib.f157 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 157);
  return r.join(',');
};
lib.f158 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 158);
  return r.join(',');
};
lib.f159 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 159);
  return r.join(',');
};
lib.f160 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 160);
  return r.join(',');
};
lib.f161 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 161);
  return r.join(',');
};
lib.f162 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 162);
  return r.join(',');
};
lib.f163 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 163);
  return r.join(',');
};
lib.f164 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 164);
  return r.join(',');
};
lib.f165 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 165);
  return r.join(',');
};
lib.f166 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 166);
  return r.join(',');
};
lib.f167 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 167);
  return r.join(',');
};
lib.f168 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 168);
  return r.join(',');
};
lib.f169 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 169);
  return r.join(',');
};
lib.f170 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 170);
  return r.join(',');
};
lib.f171 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 171);
  return r.join(',');
};
lib.f172 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 172);
  return r.join(',');
};
lib.f173 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 173);
  return r.join(',');
};
lib.f174 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 174);
  return r.join(',');
};
lib.f175 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 175);
  return r.join(',');
};
lib.f176 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 176);
  return r.join(',');
};
lib.f177 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 177);
  return r.join(',');
};
lib.f178 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 178);
  return r.join(',');
};
lib.f179 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 179);
  return r.join(',');
};
lib.f180 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 180);
  return r.join(',');
};
lib.f181 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 181);
  return r.join(',');
};
lib.f182 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 182);
  return r.join(',');
};
lib.f183 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 183);
  return r.join(',');
};
lib.f184 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 184);
  return r.join(',');
};
lib.f185 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 185);
  return r.join(',');
};
lib.f186 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 186);
  return r.join(',');
};
lib.f187 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 187);
  return r.join(',');
};
lib.f188 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 188);
  return r.join(',');
};
lib.f189 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 189);
  return r.join(',');
};
lib.f190 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 190);
  return r.join(',');
};
lib.f191 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 191);
  return r.join(',');
};
lib.f192 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 192);
  return r.join(',');
};
lib.f193 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 193);
  return r.join(',');
};
lib.f194 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 194);
  return r.join(',');
};
lib.f195 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 1) + b : a[k] * 195);
  return r.join(',');
};
lib.f196 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 2) + b : a[k] * 196);
  return r.join(',');
};
lib.f197 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 3) + b : a[k] * 197);
  return r.join(',');
};
lib.f198 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 4) + b : a[k] * 198);
  return r.join(',');
};
lib.f199 = function (a, b) {
  var r = [];
  for (var k = 0; k < a.length; k++) r.push(typeof a[k] === 'string' ? a[k].slice(0, 5) + b : a[k] * 199);
  return r.join(',');
};
assertEq(lib.f3(['abcdef', 2], 'z'), 'abcdz,6');
print('tier ' + nightTierEnabled());
