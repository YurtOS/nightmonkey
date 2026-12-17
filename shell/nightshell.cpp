/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80:
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

// The NightMonkey shell: the SpiderMonkey JS shell (linked as libjsshell)
// with the night runtime's engine hooks installed and the shell extension
// that drives the two compilation flows.
//
// - Snapshot flow (--night-snapshot, always on under wizer initialization):
//   every script the shell compiles is registered as an AOT root and the
//   post-top-level heap is captured; the `nightmonkey` host binary
//   transforms the wizer snapshot, and the resumed image activates the
//   compiled bodies and calls the program's global main().
// - In-process flow (--night-inprocess, test-only, under wasm-jit-runner):
//   the positional script (or -e code without one) is compiled inside the
//   running shell and dispatched into the injected bodies.

#include <optional>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "jsapi.h"        // JS_DefineFunction
#include "jsfriendapi.h"  // js::RunJobs

#include "js/CallAndConstruct.h"  // JS_CallFunctionName
#include "js/CallArgs.h"
#include "js/Context.h"  // SetHostEnsureCanAddPrivateElementHook
#include "js/Value.h"
#include "runtime/Night.h"
#include "runtime/NightHooks.h"
#include "runtime/NightRegistration.h"
#ifdef NIGHT_TEST_HOOKS
#  include "runtime/NightLayoutTable.h"  // LayoutRowIsPrefix
#  include "runtime/NightObjectWord.h"  // the word's bits
#  include "runtime/NightRuntime.h"  // the stamp helpers
#endif
#include "shell/jsoptparse.h"
#include "shell/jsshell.h"
#include "vm/JSContext.h"

#ifdef JS_SHELL_WIZER
#  include <wizer.h>
#endif

using namespace js;
using namespace js::shell;
using js::cli::OptionParser;

static bool enableNightSnapshot = false;
#ifdef ENABLE_JS_NIGHTMONKEY_INPROCESS
static bool enableNightInprocess = false;
// Compiler options for the in-process batch (--night-options); owned by the
// option parser, which outlives every script compile.
static const char* nightInprocOptions = nullptr;
// --night-warmup: calls per script of the tree before the batch is built
// (0: before the script runs).
static uint32_t nightInprocWarmup = kNightDefaultWarmup;
#endif

static bool AddOptions(OptionParser& op) {
  if (!op.addBoolOption('\0', "night-snapshot",
                        "Register the script as an AOT snapshot root and "
                        "capture the post-top-level heap, for wizening by "
                        "the nightmonkey compiler")) {
    return false;
  }
#ifdef ENABLE_JS_NIGHTMONKEY_INPROCESS
  if (!op.addBoolOption('\0', "night-inprocess",
                        "AOT-compile the positional script (or -e code) "
                        "in-process and dispatch into the injected wasm "
                        "bodies (requires the wasm-jit-runner hostcalls)")) {
    return false;
  }
  if (!op.addStringOption('\0', "night-options", "OPTIONS",
                          "Compiler options for --night-inprocess, "
                          "space-separated as the nightmonkey CLI takes them "
                          "(e.g. \"--pipeline baseline --dump-tiers\")")) {
    return false;
  }
  if (!op.addIntOption('\0', "night-warmup",
                       "Defer the --night-inprocess build until the tree's "
                       "scripts have been called N times per script in "
                       "total (0: compile before the script runs)",
                       "N", int(kNightDefaultWarmup))) {
    return false;
  }
#endif
  return true;
}

static bool OptionsParsed(OptionParser& op) {
  enableNightSnapshot = op.getBoolOption("night-snapshot");
  night::NightSetWizening(enableNightSnapshot);
#ifdef ENABLE_JS_NIGHTMONKEY_INPROCESS
  enableNightInprocess = op.getBoolOption("night-inprocess");
  nightInprocOptions = op.getStringOption("night-options");
  int warmup = op.getIntOption("night-warmup");
  if (warmup < 0) {
    fprintf(stderr, "--night-warmup must not be negative\n");
    return false;
  }
  nightInprocWarmup = uint32_t(warmup);
#endif
  return true;
}

// nightTierEnabled(): true iff compiled code is active in this shell (an
// installed in-process batch, or an activated AOT snapshot): false when
// --night-inprocess was asked for but the compile failed and the run stayed
// interpreted. Tests that cannot run
// under the tier are listed in tests/*-excludes.txt rather than consulting
// this, so it is for ad-hoc scripts.
static bool NightTierEnabled(JSContext* cx, unsigned argc, JS::Value* vp) {
  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
  args.rval().setBoolean(night::gNightActivated);
  return true;
}

#ifdef NIGHT_TEST_HOOKS
// Test-only globals. They exist only in a shell compiled with
// NIGHT_TEST_HOOKS, which CMake defines for js-inproc alone and only under
// -DNIGHT_TEST_HOOKS=ON: nightTestStamp gives any object any layout id, so
// the snapshot flow's shell (`js`) and every image made from it must never
// have them (scripts/tests/test_no_test_hooks.py).

// nightClassWord(obj): the object's raw class word (NightObjectWord.h).
static bool NightClassWord(JSContext* cx, unsigned argc, JS::Value* vp) {
  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
  if (!args.get(0).isObject()) {
    JS_ReportErrorASCII(cx, "nightClassWord: not an object");
    return false;
  }
  args.rval().setNumber(args[0].toObject().externalWord());
  return true;
}

// One argument of nightTestStamp: exactly an integer that fits a uint32_t.
static bool TestStampArg(const JS::Value& v, uint32_t* out) {
  if (!v.isNumber()) {
    return false;
  }
  double d = v.toNumber();
  if (!(d >= 0 && d <= double(UINT32_MAX)) || d != double(uint32_t(d))) {
    return false;
  }
  *out = uint32_t(d);
  return true;
}

// nightTestStamp(obj, layoutId, nFields, keepBits): the ctor-exit stamp
// helper on `obj`; with four more arguments (prefix layout ids + 1, 0 for
// none), the restamp helper. The helpers trust their callers (compiled
// code), so a script may pass only what compiled code passes: integers in
// range, `layoutId` an installed row and `nFields` its field count, each
// prefix an installed row that is a proper nonempty prefix of it (the
// compiler's rule for a delegate's prefixes), and as keep bits only SLOTS
// and CLOSED. TYPES and RANGES are claims about the values in the slots
// under one layout's predictions, which only the compiler can establish
// (RANGES is read with no check), so a script may not carry them onto
// another row. A refused call throws and changes nothing. An accepted one
// is still the helper's decision: read the word.
// Not checked here: the object's property names. The helpers check them
// only where a prefix advances (a word stamped with a listed prefix, or the
// sentinel with one as early key): the restamp then requires the slots
// below the field count to hold the row's names (NightSlotsHoldRow). On
// the other paths they test the word and that the slots cover the row. So
// an object under the sentinel with no early key takes any installed row
// its slots cover, with no type or range claim attached; under its own
// row's key it relies on the add check (NightAddPropCheck), which keeps
// SLOTS only for names at their own position in that row. That is why the
// hooks exist in the test lane's shell only.
static bool NightTestStamp(JSContext* cx, unsigned argc, JS::Value* vp) {
  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
  const uint32_t kKeep = js::night::kWordSlots | js::night::kWordClosed;
  uint32_t a[7] = {};
  bool ok = (args.length() == 4 || args.length() == 8) && args[0].isObject();
  for (unsigned i = 1; ok && i < args.length(); i++) {
    ok = TestStampArg(args[i], &a[i - 1]);
  }
  // The word holds id + 1 in 16 bits; a prefix argument is already id + 1.
  const std::vector<uint32_t>* row = ok ? night::NightInstalledLayoutRow(cx, a[0]) : nullptr;
  ok = ok && a[0] < 0xFFFF && row && a[1] == row->size() && !(a[2] & ~kKeep);
  for (unsigned i = 3; ok && i < 7; i++) {
    const std::vector<uint32_t>* p =
        a[i] && a[i] <= 0xFFFF ? night::NightInstalledLayoutRow(cx, a[i] - 1) : nullptr;
    ok = a[i] == 0 ||
         (p && !p->empty() && p->size() < row->size() &&
          js::night::LayoutRowIsPrefix(p->data(), p->size(), row->data(), row->size()));
  }
  if (!ok) {
    JS_ReportErrorASCII(cx, "nightTestStamp: (obj, layoutId, nFields, keepBits[, 4 prefixes]): "
                            "integers, an installed layout and its field count, proper prefixes of it, "
                            "keepable bits");
    return false;
  }
  uint64_t bits = args[0].asRawBits();
  if (args.length() == 4) {
    night_runtime_ctor_stamp(bits, a[0], a[1], a[2]);
  } else {
    night_runtime_ctor_restamp(bits, a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
  }
  args.rval().setUndefined();
  return true;
}

// nightTestLane(): the lane the test runner says this run is in
// (NIGHT_TEST_LANE, scripts/run-night-tests.sh), "aot" or "interpreter",
// checked against what the shell did: it throws when the marker is missing
// or unknown, and when it disagrees with nightTierEnabled() (so also in an
// AOT-lane run that has not compiled yet, NIGHT_WARMUP above 0).
static bool NightTestLane(JSContext* cx, unsigned argc, JS::Value* vp) {
  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
  const char* lane = getenv("NIGHT_TEST_LANE");
  bool aot = lane && !strcmp(lane, "aot");
  if (!aot && (!lane || strcmp(lane, "interpreter"))) {
    JS_ReportErrorASCII(cx, "nightTestLane: NIGHT_TEST_LANE is not aot or interpreter");
    return false;
  }
  if (aot != night::gNightActivated) {
    JS_ReportErrorASCII(cx, "nightTestLane: lane %s, but the compiled tier is %s", lane,
                        night::gNightActivated ? "active" : "not active");
    return false;
  }
  JSString* s = JS_NewStringCopyZ(cx, lane);
  if (!s) {
    return false;
  }
  args.rval().setString(s);
  return true;
}

// The engine's default HostEnsureCanAddPrivateElement callback
// (proxy/Proxy.cpp), declared as the engine's vm/Runtime.cpp declares it.
extern bool DefaultHostEnsureCanAddPrivateElementCallback(JSContext* cx,
                                                          JS::HandleValue val);

// The hook of nightTestPrivateHook("refuse"): its own error, for any value.
static bool RefusingPrivateElementHook(JSContext* cx, JS::HandleValue val) {
  JS_ReportErrorASCII(cx, "nightTestPrivateHook: refused");
  return false;
}

// nightTestPrivateHook(mode): install a HostEnsureCanAddPrivateElement hook,
// which the engine runs before a private element is added to an object.
// "refuse": a hook that throws an Error of its own and fails; "null": no
// hook; "default": the engine's default callback again. Nothing here reads
// what the runtime published about the hook.
static bool NightTestPrivateHook(JSContext* cx, unsigned argc, JS::Value* vp) {
  JS::CallArgs args = JS::CallArgsFromVp(argc, vp);
  static const struct {
    const char* mode;
    JS::EnsureCanAddPrivateElementOp op;
  } kModes[] = {{"refuse", RefusingPrivateElementHook},
                {"null", nullptr},
                {"default", DefaultHostEnsureCanAddPrivateElementCallback}};
  if (args.get(0).isString()) {
    for (const auto& m : kModes) {
      bool match = false;
      if (!JS_StringEqualsAscii(cx, args[0].toString(), m.mode, &match)) {
        return false;
      }
      if (match) {
        JS::SetHostEnsureCanAddPrivateElementHook(cx, m.op);
        args.rval().setUndefined();
        return true;
      }
    }
  }
  JS_ReportErrorASCII(cx, "nightTestPrivateHook: \"refuse\", \"null\" or \"default\"");
  return false;
}
#endif

static bool DefineGlobals(JSContext* cx, JS::HandleObject global) {
#ifdef NIGHT_TEST_HOOKS
  // Never in a shell that is making a snapshot: an image has no test hooks,
  // whichever shell it was made with.
  if (!enableNightSnapshot &&
      (!JS_DefineFunction(cx, global, "nightClassWord", NightClassWord, 1, 0) ||
       !JS_DefineFunction(cx, global, "nightTestStamp", NightTestStamp, 4, 0) ||
       !JS_DefineFunction(cx, global, "nightTestLane", NightTestLane, 0, 0) ||
       !JS_DefineFunction(cx, global, "nightTestPrivateHook", NightTestPrivateHook, 1, 0))) {
    return false;
  }
#endif
  return JS_DefineFunction(cx, global, "nightTierEnabled", NightTierEnabled, 0,
                           0) != nullptr;
}

static bool WantsFullParse(bool primary) {
  if (enableNightSnapshot) {
    return true;
  }
#ifdef ENABLE_JS_NIGHTMONKEY_INPROCESS
  if (enableNightInprocess && primary) {
    return true;
  }
#endif
  return false;
}

static bool ScriptCompiled(JSContext* cx, JS::HandleScript script,
                           bool primary) {
  if (enableNightSnapshot) {
    if (!JS::NightRegisterRoot(cx, script, /* executedAtInit = */ true)) {
      return false;
    }
    if (!NightSnapshotCaptureExtras(cx, script)) {
      return false;
    }
  }
#ifdef ENABLE_JS_NIGHTMONKEY_INPROCESS
  if (enableNightInprocess && primary) {
    if (!CompileInProcess(cx, script, nightInprocOptions, nightInprocWarmup)) {
      return false;
    }
  }
#endif
  return true;
}

static bool ScriptExecuted(JSContext* cx, JS::HandleScript script,
                           bool primary) {
  // The heap the top level just built is the analysis oracle; capture it
  // before the wizer snapshot freezes memory.
  if (enableNightSnapshot && !NightSnapshotCaptureHeap(cx)) {
    return false;
  }
  return true;
}

static bool ContextCreated(JSContext* cx) {
  night::NightInstallHooks(cx->runtime());
  return true;
}

static const ShellExtension kExtension = {
    AddOptions,     OptionsParsed,  ContextCreated, DefineGlobals,
    WantsFullParse, ScriptCompiled, ScriptExecuted,
};

static void Install() { SetShellExtension(&kExtension); }

#ifdef JS_SHELL_WIZER

static std::optional<JSAndShellContext> wizenedContext;

static void WizerInit() {
  Install();
  // Wizening a NightMonkey shell exists only to produce an AOT snapshot, so
  // the snapshot root registration is always on: the top level runs here,
  // during wizening, and the resumed snapshot calls the program's main().
  const int argc = 2;
  char* argv[3] = {strdup("js"), strdup("--night-snapshot"), nullptr};

  auto ret = ShellMain(argc, argv, /* retainContext = */ true);
  if (!ret.is<JSAndShellContext>()) {
    fprintf(stderr, "Could not execute shell main during Wizening!\n");
    abort();
  }
  wizenedContext = std::move(ret.as<JSAndShellContext>());
}

WIZER_INIT(WizerInit);

#  ifdef __wasi__
extern "C" void __wasilibc_deinitialize_environ(void);
#  endif

int main(int argc, char** argv) {
  if (!wizenedContext) {
    Install();
    return ShellMain(argc, argv, /* retainContext = */ false).as<int>();
  }

#  ifdef __wasi__
  // The environment wasi-libc read while wizening is the snapshot's: drop
  // it, so the first getenv after this (the program's `os.getenv`, or the
  // runtime's -DNIGHT_DEBUG_ENV reads) loads this run's. Loading it lazily
  // keeps a program that never reads the environment off the WASI
  // environment imports, which an embedder may stub.
  __wasilibc_deinitialize_environ();
#  endif

  JSContext* cx = wizenedContext.value().cx;
  JS::RootedObject glob(cx, wizenedContext.value().glob);
  JSAutoRealm ar(cx, glob);

  // Activate the compiled bodies of a transformed snapshot; an untransformed
  // one simply runs interpreted.
  JS::NightActivate(cx);

  JS::Rooted<JS::Value> ret(cx);
  if (!JS_CallFunctionName(cx, glob, "main", JS::HandleValueArray::empty(),
                           &ret)) {
    fprintf(stderr, "Failed to call main() in Wizened JS source!\n");
    abort();
  }
  // Drain the microtask queue, as the shell's own run loop does after every
  // script: a program whose main() leaves promise continuations queued would
  // otherwise exit with them unrun.
  RunJobs(cx);
  return 0;
}

#else  // !JS_SHELL_WIZER

int main(int argc, char** argv) {
  Install();
  return ShellMain(argc, argv, /* retainContext = */ false).as<int>();
}

#endif
