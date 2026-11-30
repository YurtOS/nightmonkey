// A function body whose MIR is irreducible (an onramp into an inner loop
// side-enters the loop around it) and large enough that waffle's
// reducifier would duplicate it many times over. This is the shape of
// Node's test-fs-readdir-types.js under its CommonJS wrapper (#56): its
// body reducified from about 3,000 blocks into more blocks than the
// in-process compiler could hold, and the allocation failure aborted the
// process. The body must compile (or decline) within bounded memory and
// run to the right answer.
//
// The helpers come from evaluate(), outside the compiled tree, so the
// analysis sees them as opaque, like the modules Node's require returns.
var lib = evaluate(`({
  files: ['empty', 'files', 'for', 'just', 'testing'],
  constants: { UNKNOWN: 0, FILE: 1, DIR: 2, LINK: 3, FIFO: 4, SOCKET: 5, CHAR: 6, BLOCK: 7 },
  log: [],
  Dirent: function Dirent(name, type) { this.name = name; this.type = type; },
  eq(a, b) { if (a !== b) throw new Error('expected ' + b + ', got ' + a); },
  ok(v) { if (!v) throw new Error('expected a truthy value'); },
  list(path, opts) {
    var out = [];
    for (var i = 0; i < this.files.length; i++) out.push(new this.Dirent(this.files[i], this.constants.FILE));
    return out;
  },
  listAsync(path, opts, cb) { cb(path === 'self' ? new Error('ENOTDIR') : null, this.list(path, opts)); },
  promise(path, opts) { return Promise.resolve(this.list(path, opts)); },
  wrap(f) { var log = this.log; return function () { log.push(1); return f.apply(this, arguments); }; },
  write(path, data) { this.log.push(path); },
})`);
(function () {
  var D = lib.Dirent.prototype;
  var c = lib.constants;
  D.isDirectory = function () { return this.type === c.DIR; };
  D.isFile = function () { return this.type === c.FILE; };
  D.isBlockDevice = function () { return this.type === c.BLOCK; };
  D.isCharacterDevice = function () { return this.type === c.CHAR; };
  D.isSymbolicLink = function () { return this.type === c.LINK; };
  D.isFIFO = function () { return this.type === c.FIFO; };
  D.isSocket = function () { return this.type === c.SOCKET; };
})();

var result = (function (lib, dir) {
  'use strict';
  const files = lib.files;
  const constants = lib.constants;
  const types = {
    isDirectory: constants.DIR,
    isFile: constants.FILE,
    isBlockDevice: constants.BLOCK,
    isCharacterDevice: constants.CHAR,
    isSymbolicLink: constants.LINK,
    isFIFO: constants.FIFO,
    isSocket: constants.SOCKET,
  };
  const typeMethods = Object.keys(types);

  files.forEach(function (f) {
    lib.write(`${dir}/${f}`, '');
  });

  function check(dirents) {
    lib.eq(files.length, dirents.length);
    for (const [i, d] of dirents.entries()) {
      lib.ok(d instanceof lib.Dirent);
      lib.eq(d.name, files[i]);
      lib.eq(d.isFile(), true);
      lib.eq(d.isDirectory(), false);
      lib.eq(d.isSocket(), false);
      lib.eq(d.isBlockDevice(), false);
      lib.eq(d.isCharacterDevice(), false);
      lib.eq(d.isFIFO(), false);
      lib.eq(d.isSymbolicLink(), false);
    }
  }

  check(lib.list(dir, { withFileTypes: true }));

  lib.listAsync('self', { withFileTypes: true }, lib.wrap((err) => {
    lib.ok(err instanceof Error);
    lib.eq(err.message, 'ENOTDIR');
  }));

  lib.listAsync(dir, { withFileTypes: true }, lib.wrap((err, dirents) => {
    lib.eq(err, null);
    check(dirents);
  }));

  (async () => {
    check(await lib.promise(dir, { withFileTypes: true }));
  })().then(lib.wrap(() => {}));

  (async () => {
    const options = { withFileTypes: true };
    const pending = lib.promise(dir, options);
    options.withFileTypes = false;
    check(await pending);
  })().then(lib.wrap(() => {}));

  {
    const options = { recursive: true, withFileTypes: true };
    lib.listAsync(dir, options, lib.wrap((err, dirents) => {
      lib.eq(err, null);
      check(dirents);
    }));
    options.withFileTypes = false;
  }

  const UNKNOWN = constants.UNKNOWN;
  const oldList = lib.list;
  lib.list = lib.wrap(function (path, opts, req) {
    if (req) {
      const oldCb = req.oncomplete;
      req.oncomplete = (err, results) => {
        if (err) {
          oldCb(err);
          return;
        }
        oldCb(null, results.map(() => UNKNOWN));
      };
      oldList.call(this, path, opts, req);
    } else {
      const results = oldList.call(this, path, opts);
      results.forEach((d) => lib.ok(d.type !== UNKNOWN));
      return results;
    }
  });
  check(lib.list(dir, { withFileTypes: true }));
  lib.listAsync(dir, { withFileTypes: true }, lib.wrap((err, dirents) => {
    lib.eq(err, null);
    check(dirents);
  }));
  lib.list = oldList;

  let n = 0;
  for (const method of typeMethods) {
    const d = new lib.Dirent('foo', types[method]);
    for (const testMethod of typeMethods) {
      lib.eq(d[testMethod](), testMethod === method);
      n++;
    }
  }
  return n;
})(lib, '/tmp/night-56');

assertEq(result, 49);
drainJobQueue();
// The five writes, four list callbacks, two promise continuations and the
// two calls of the wrapped list (one direct, one from listAsync).
assertEq(lib.log.length, 5 + 4 + 2 + 2);
