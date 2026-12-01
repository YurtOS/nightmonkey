/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// In-process AOT compilation (the --night-inprocess shell flag): register the
// script as an AOT root, walk the live heap with the night-snapshot reader,
// compile the tree into function blobs with night_inproc_build, bind the
// table base through its exact-count host callback, and hand the blobs to the
// host to install at that base, install the runtime environment, and arm
// each compiled script's nightFuncIndex. A failure before the module is
// mounted degrades to the interpreter (fatal under NIGHT_INPROC_STRICT). One
// after it (the environment install) ends the run with an error: the module
// stays mounted, nothing is armed, and its data stays alive for it. (A
// deferred build, below, ends the process for either error.)
// NIGHT_INPROCESS_STATS=1 in the environment prints a one-line summary.
//
// Warm-up: with a nonzero warm-up the build waits. CompileInProcess only
// prepares the batch (registers the root, resolves the self-hosted builtins
// while they are pristine, collects the regex programs) and puts a warm-up
// word on every script of the tree (NightRegistration.h). The entry hooks
// count the tree's calls; when they reach `warmup` per script of the tree
// the batch is built and armed from inside that call, which itself runs
// interpreted. A short-lived process never pays for the compile. Scripts
// that already have interpreter frames keep them; a generator or async
// script that was called before the build stays interpreted, because the
// interpreter may hold one of its suspended generators, and only the tier
// can resume the ones its own bodies made (NightGenerator.cpp). The
// self-hosted builtins of the batch carry warm-up words too (flagged
// kNightWarmupSelfHosted, not counted toward the tree's warm-up); one the
// warm-up never called is cold, and the build leaves it interpreted.

#include "mozilla/Assertions.h"

#include <set>
#include <stdio.h>
#include <stdlib.h>
#include <string>
#include <string.h>
#include <time.h>
#include <utility>
#include <vector>

#include "jsapi.h"
#include "js/GCVector.h"
#include "compiler/night-compiler.h"
#include "runtime/Night.h"
#include "runtime/NightEnv.h"
#include "runtime/NightHelperList.h"
#include "runtime/NightInprocHost.h"
#include "runtime/NightRegistration.h"
#include "runtime/NightSnapshotExtras.h"
#include "snapshot/night-snapshot.h"
#include "vm/JSContext.h"
#include "vm/JSFunction.h"
#include "vm/JSScript.h"

#include "vm/JSScript-inl.h"

using namespace js;

// night_alloc_fn: zeroed, 8-aligned, never freed (the regions live for the
// rest of the process, matching the reserved-region discipline).
static uint32_t InprocAlloc(size_t size) {
  void* p = calloc(1, size + 8);
  if (!p) {
    return 0;
  }
  uintptr_t addr = reinterpret_cast<uintptr_t>(p);
  return static_cast<uint32_t>((addr + 7) & ~uintptr_t(7));
}

static double NowMs() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1e3 + ts.tv_nsec / 1e6;
}

// NIGHT_INPROC_STRICT=1 (qualification runs): a failed batch is an error,
// not a silent fall back to the interpreter.
static bool InprocStrict() {
  const char* v = getenv("NIGHT_INPROC_STRICT");
  return v && v[0] && strcmp(v, "0") != 0;
}

static bool InprocFail(JSContext* cx, const char* what) {
  const bool strict = InprocStrict();
  // The host refused the tier as unsupported: stay interpreted quietly
  // (NIGHT_INPROC_VERBOSE=1 shows the host's own message). Strict runs
  // still fail.
  const bool quiet =
      !strict && night::InprocHostRefused() && !night::InprocVerbose();
  if (!quiet) {
    fprintf(stderr, "night: inprocess: %s%s\n", what,
            strict ? "" : "; staying interpreted");
  }
#ifdef NIGHTMONKEY_DEBUG
  if (!night::InprocHostRefused()) {
    MOZ_CRASH("in-process AOT compilation failed");
  }
#endif
  if (strict) {
    JS_ReportErrorASCII(cx, "night: inprocess: %s", what);
    return false;
  }
  return true;
}

namespace {

// What CompileInProcess prepared, kept until the batch is built.
struct PreparedBatch {
  explicit PreparedBatch(JSContext* cx)
      : shScripts(cx, GCVector<JSScript*, 0, SystemAllocPolicy>()) {}
  // The self-hosted roots, resolved while the builtins are pristine.
  PersistentRooted<GCVector<JSScript*, 0, SystemAllocPolicy>> shScripts;
  std::vector<const char*> shPaths;
  std::vector<night::NightRegexProgram> regexPrograms;
  std::string options;
  bool hasOptions = false;
  // The registered user tree: NightAllScriptAt(0 .. treeLength-1).
  size_t treeLength = 0;
  // The scripts carrying warm-up words, the tree plus the self-hosted trees:
  // NightAllScriptAt(0 .. batchLength-1). 0 for an eager build (no words).
  size_t batchLength = 0;
  // Deferred: the tree carries warm-up words until the build.
  bool deferred = false;
  uint64_t calls = 0;
  uint64_t threshold = 0;
  // Scripts the build left interpreted as cold.
  size_t coldScripts = 0;
  // The native stack at preparation (the wasm stack grows down): the build
  // runs only within kWarmupStackMargin of it, so a call deep in a recursion
  // does not start the compiler, which recurses on the same stack, there.
  uintptr_t stackAnchor = 0;
};

PreparedBatch* gBatch = nullptr;

// Whether a script still carrying warm-up word `word` at the build is left
// out of the batch as cold: a self-hosted builtin nothing called during the
// warm-up. Every script of the tree compiles, called or not (except the
// generator rule in BuildBatchImpl): the batch is the only one, so tree code
// that gets hot after it is compiled now or never.
bool IsCold(uintptr_t word) {
  return js::night::IsNightWarmupWord(word) &&
         (word & js::night::kNightWarmupSelfHosted) &&
         (word & js::night::kNightWarmupCountMask) == 0;
}

constexpr uintptr_t kWarmupStackMargin = 512 * 1024;

uintptr_t StackPosition() {
  char here;
  return reinterpret_cast<uintptr_t>(&here);
}

}  // namespace

// Replace every warm-up word left on the batch with 0: the batch is built (or
// failed), and no hook may count these scripts again.
static void ClearWarmupWords(size_t batchLength) {
  for (size_t i = 0; i < batchLength; i++) {
    JSScript* s = night::NightAllScriptAt(i);
    if (night::IsNightWarmupWord(s->externalTierWord())) {
      s->setExternalTierWord(0);
    }
  }
}

// Build, install and arm the prepared batch. Same contract as
// CompileInProcess: false is a real error; a degraded batch returns true.
static bool BuildBatchImpl(JSContext* cx, PreparedBatch& b) {
  if (b.deferred) {
    // The runtime's install captures builtins as the originals its inline
    // arms stand for; the program has run since they were snapshotted.
    // A program that replaced one is not a failure of the batch (it is the
    // fallback working, strict or not): the run stays interpreted.
    if (!night_runtime_pristine_builtins_unchanged(cx)) {
      fprintf(stderr,
              "night: inprocess: a builtin changed during the warm-up; "
              "staying interpreted\n");
      return true;
    }
    // Registration delazified every script the walk reads. SpiderMonkey
    // relazifies only scripts of a realm not in use (or on the shell's
    // relazifyFunctions()), but a script that lost its bytecode since is
    // delazified again rather than read lazy.
    JS::Rooted<JSFunction*> fun(cx);
    for (size_t i = 0; i < night::NightAllScriptsLength(); i++) {
      JSScript* s = night::NightAllScriptAt(i);
      if (s->hasBytecode()) {
        continue;
      }
      fun = s->function();
      if (!fun || !JSFunction::getOrCreateScript(cx, fun) ||
          !night::NightAllScriptAt(i)->hasBytecode()) {
        JS_ClearPendingException(cx);
        return InprocFail(cx, "delazifying a relazified script failed");
      }
    }
  }
  std::vector<uint32_t> shAddrs;
  for (size_t i = 0; i < b.shScripts.get().length(); i++) {
    shAddrs.push_back(
        static_cast<uint32_t>(reinterpret_cast<uintptr_t>(b.shScripts.get()[i])));
  }

  // The walk reads the registration block's raw addresses, and the
  // delazification and regex compilation above can GC. Re-derive the mirror
  // from the traced copies first, exactly as the snapshot flow does before
  // its capture (NightRegistration.h).
  if (!night::NightSealSnapshotAddresses(cx)) {
    return InprocFail(cx, "sealing the registration addresses failed");
  }

  night_snapshot_walk_t* walk = night_snapshot_walk_live(
      static_cast<uint32_t>(
          reinterpret_cast<uintptr_t>(&night::gNightRegistration)),
      shAddrs.empty() ? nullptr : shAddrs.data(),
      static_cast<uint32_t>(shAddrs.size()));
  if (!walk) {
    return InprocFail(cx, "live-heap walk failed");
  }

  night_source_t* walkSource = night_snapshot_walk_source(walk);
  for (size_t i = 0; i < b.shPaths.size(); i++) {
    night_source_mark_selfhosted(
        walkSource,
        night_snapshot_walk_extra_root(walk, static_cast<uint32_t>(i)),
        reinterpret_cast<const uint8_t*>(b.shPaths[i]),
        static_cast<uint32_t>(strlen(b.shPaths[i])));
  }
  for (const night::NightRegexProgram& rp : b.regexPrograms) {
    night_source_add_regex_program(
        walkSource, reinterpret_cast<const uint16_t*>(rp.pattern.data()),
        static_cast<uint32_t>(rp.pattern.size()), rp.flags,
        rp.latin1.empty() ? nullptr : rp.latin1.data(),
        static_cast<uint32_t>(rp.latin1.size()),
        rp.twobyte.empty() ? nullptr : rp.twobyte.data(),
        static_cast<uint32_t>(rp.twobyte.size()), rp.numRegisters,
        rp.pairCount);
  }

  const char* names[night::kNightHelperCount];
  const char* sigs[night::kNightHelperCount];
  uint32_t funcptrs[night::kNightHelperCount];
  for (size_t i = 0; i < night::kNightHelperCount; i++) {
    names[i] = night::kNightHelpers[i].name;
    sigs[i] = night::kNightHelpers[i].sig;
    funcptrs[i] = night::kNightHelpers[i].funcptr;
  }

  // Cold scripts: analysed with the batch, left interpreted.
  std::vector<uint32_t> skipIds;
  if (b.deferred) {
    uint32_t nwalked = night_snapshot_walk_num_scripts(walk);
    for (uint32_t i = 0; i < nwalked; i++) {
      uint32_t sid = night_snapshot_walk_script_id_at(walk, i);
      uint32_t addr = night_snapshot_walk_script_addr(walk, sid);
      if (!addr) {
        continue;
      }
      auto* base =
          reinterpret_cast<js::BaseScript*>(static_cast<uintptr_t>(addr));
      if (IsCold(base->externalTierWord())) {
        skipIds.push_back(sid);
      }
    }
  }
  b.coldScripts = skipIds.size();

  double t0 = NowMs();
  night_inproc_out_t* out = night_inproc_build(
      walkSource, night_snapshot_walk_root(walk), names, sigs, funcptrs,
      static_cast<uint32_t>(night::kNightHelperCount),
      [](uint32_t count, uint32_t* base) -> int32_t {
        return night::InprocHostReserve(count, base) ? 0 : -1;
      },
      b.hasOptions ? b.options.c_str() : nullptr, InprocAlloc,
      skipIds.empty() ? nullptr : skipIds.data(),
      static_cast<uint32_t>(skipIds.size()));
  if (!out) {
    night::InprocHostRelease();
    night_snapshot_walk_delete(walk);
    return InprocFail(cx, "batch build failed");
  }
  double t1 = NowMs();
  uint32_t nblobs = night_inproc_num_blobs(out);
  uint32_t tableBase = night_inproc_table_base(out);

  // The env_desc wire is documented at NightEnvDescHeaderWords in
  // NightEnv.h: a fixed header, then one word per NIGHT_ENV_REGIONS entry.
  // Check the version and the region count the same way the external
  // reader checks the layout descriptor -- a silently shifted word here is
  // a wrong region base, which no guard downstream can catch. The
  // descriptor is complete as soon as the build returns, so validate it
  // (and copy the string literals) before mounting anything: past
  // InprocHostInstall the module cannot be unmounted, and a failure here
  // must leave the reservation released and nothing leaked.
  const uint8_t* desc = night_inproc_env_desc_ptr(out);
  uint32_t descLen = night_inproc_env_desc_len(out);
  auto word = [&](uint32_t i) {
    uint32_t w;
    memcpy(&w, desc + 4 * i, sizeof(w));
    return w;
  };
  auto failBeforeInstall = [&](const char* what) {
    night::InprocHostRelease();
    night_snapshot_walk_delete(walk);
    night_inproc_delete(out);
    return InprocFail(cx, what);
  };
  if (descLen < night::NightEnvDescHeaderWords * sizeof(uint32_t)) {
    return failBeforeInstall("environment descriptor too short");
  }
  if (word(0) != night::NightAotAbiVersion ||
      word(1) != night::NightEnvRegionCount) {
    fprintf(stderr,
            "night: inprocess: environment descriptor is ABI v%u with %u "
            "regions, engine expects v%u with %u\n",
            word(0), word(1), night::NightAotAbiVersion,
            night::NightEnvRegionCount);
    return failBeforeInstall("environment descriptor ABI mismatch");
  }
  if (descLen < (night::NightEnvDescHeaderWords + night::NightEnvRegionCount) *
                    sizeof(uint32_t)) {
    return failBeforeInstall("environment descriptor truncated");
  }
  uint32_t descBase = static_cast<uint32_t>(reinterpret_cast<uintptr_t>(desc));

  // String-literal payload: copy into its reserved region before any
  // compiled code runs (bodies read literals at absolute addresses).
  uint32_t strlitOff = word(2);
  uint32_t strlitLen = word(3);
  uint32_t strlitAddr = word(4);
  if (strlitAddr && strlitLen) {
    if (strlitOff > descLen || strlitLen > descLen - strlitOff) {
      return failBeforeInstall("environment descriptor string table truncated");
    }
    memcpy(reinterpret_cast<void*>(static_cast<uintptr_t>(strlitAddr)),
           desc + strlitOff, strlitLen);
  }

  night::NightEnvDesc env;
#define NIGHT_INPROC_REGION_WORD(name, kind)                                  \
  env.name =                                                                  \
      night::NightEnvRegionValue(night::NightEnvRegionKind::kind,             \
                                 word(night::NightEnvDescHeaderWords +        \
                                      uint32_t(night::NightEnvRegion::name)), \
                                 descBase);
  NIGHT_ENV_REGIONS(NIGHT_INPROC_REGION_WORD)
#undef NIGHT_INPROC_REGION_WORD

  if (!night::InprocHostInstall(out, tableBase)) {
    // Install released the reservation itself.
    night_snapshot_walk_delete(walk);
    night_inproc_delete(out);
    return InprocFail(cx, "installing the batch failed");
  }
  double t2 = NowMs();

  // The installed tables alias the descriptor buffer; `out` is deliberately
  // retained for its environment descriptor and script map only. The
  // compiler's blob/module buffers are released only now that both the
  // install and the environment install have succeeded.
  if (!night_runtime_install_env(cx, env)) {
    night_snapshot_walk_delete(walk);
    // `out` is deliberately not freed: the install may already have published
    // pointers into its descriptor (the environment, regex patterns) before it
    // failed, and the module is mounted. The run reports the error.
    return false;
  }
  night_inproc_release_code(out);
  // In-process mode always has interpreter coverage (skipped scripts, eval,
  // shell evaluate, -f prologues): interpreted global writes bypass the
  // compiled fuse hooks, so the value fuses cannot be trusted.
  night_runtime_distrust_global_fuses();

  uint32_t nscripts = night_inproc_num_scripts(out);
  uint32_t armed = 0;
  uint32_t keptInterpreted = 0;
  for (uint32_t i = 0; i < nscripts; i++) {
    uint32_t sid = night_inproc_script_source_id(out, i);
    uint32_t addr = night_snapshot_walk_script_addr(walk, sid);
    if (!addr) {
      char what[64];
      snprintf(what, sizeof what, "script source#%u has no heap address", sid);
      if (InprocStrict()) {
        night_snapshot_walk_delete(walk);
        return InprocFail(cx, what);
      }
      fprintf(stderr, "night: inprocess: %s\n", what);
      continue;
    }
    auto* base =
        reinterpret_cast<js::BaseScript*>(static_cast<uintptr_t>(addr));
    // A deferred build: a generator or async script the interpreter may hold
    // a suspended generator of stays interpreted. Only a tree script whose
    // warm-up word counted no call is known to have none.
    if (b.deferred && (base->isGenerator() || base->isAsync())) {
      uintptr_t word = base->externalTierWord();
      if (!night::IsNightWarmupWord(word) ||
          (word & night::kNightWarmupCountMask) != 0) {
        keptInterpreted++;
        continue;
      }
    }
    uint32_t index = tableBase + night_inproc_script_blob(out, i);
    MOZ_RELEASE_ASSERT(!night::IsNightWarmupWord(index));
    base->setExternalTierWord(index);
    armed++;
  }
  night_snapshot_walk_delete(walk);

  bool stats = getenv("NIGHT_INPROCESS_STATS") != nullptr;
#ifdef NIGHTMONKEY_DEBUG
  stats = true;
#endif
  if (stats) {
    fprintf(stderr,
            "night: inprocess batch: %u scripts compiled (%u armed), %u "
            "blobs, table base %u, build %.0f ms, install %.0f "
            "ms\n",
            nscripts, armed, nblobs, tableBase, t1 - t0, t2 - t1);
    if (b.deferred) {
      fprintf(stderr,
              "night: inprocess warm-up: built after %llu calls into %zu "
              "scripts, %u generator/async scripts kept interpreted, %zu "
              "cold scripts left interpreted\n",
              (unsigned long long)b.calls, b.treeLength, keptInterpreted,
              b.coldScripts);
    }
  }
  night::gNightActivated = true;
  return true;
}

// Every outcome of a build ends the warm-up: no word stays a warm-up word.
static bool BuildBatch(JSContext* cx) {
  PreparedBatch* b = gBatch;
  MOZ_RELEASE_ASSERT(b);
  night::gNightWarmupCall = nullptr;
  bool ok = BuildBatchImpl(cx, *b);
  ClearWarmupWords(b->batchLength);
  gBatch = nullptr;
  js_delete(b);
  return ok;
}

// The entry hooks' warm-up counter (NightRegistration.h).
static bool WarmupCall(JSContext* cx, JSScript* script) {
  PreparedBatch* b = gBatch;
  if (!b || !b->deferred) {
    return true;
  }
  uintptr_t word = script->externalTierWord();
  if ((word & night::kNightWarmupCountMask) != night::kNightWarmupCountMask) {
    script->setExternalTierWord(word + 1);
  }
  // A self-hosted script's calls make it hot, not the tree warm.
  if (word & night::kNightWarmupSelfHosted) {
    return true;
  }
  if (++b->calls < b->threshold) {
    return true;
  }
  uintptr_t sp = StackPosition();
  if (sp < b->stackAnchor && b->stackAnchor - sp > kWarmupStackMargin) {
    return true;
  }
  if (BuildBatch(cx)) {
    return true;
  }
  // A real error (an environment install that failed after the mount, or
  // any failure under NIGHT_INPROC_STRICT) ends the run, as it does before
  // the script runs. It cannot be an exception or an uncatchable error here:
  // either would surface in whatever call reached the threshold, where a
  // try/catch or the job queue (which drops uncatchable job failures) would
  // let the run go on interpreted.
  fprintf(stderr, "night: inprocess: the deferred batch failed\n");
  fflush(stderr);
  exit(EXIT_FAILURE);
}

bool js::CompileInProcess(JSContext* cx, JS::Handle<JSScript*> script,
                          const char* options, uint32_t warmup) {
  // Single batch: only the first registered tree compiles; everything else
  // (eval, -f prologues, other realms) stays interpreted.
  if (night::gNightActivated || night::gNightRegistration.numRoots != 0) {
    return true;
  }
  // A host that refused the tier once will refuse again: no retry. Strict
  // runs still attempt it so that the refusal is an error.
  if (night::InprocHostRefused() && !InprocStrict()) {
    return true;
  }

  if (!JS::NightRegisterRoot(cx, script, /* executedAtInit = */ false)) {
    return false;
  }
  // The user tree is what registration just recorded; the self-hosted trees
  // are appended after it.
  size_t treeLength = night::NightAllScriptsLength();

  PreparedBatch* b = js_new<PreparedBatch>(cx);
  if (!b) {
    JS_ReportOutOfMemory(cx);
    return false;
  }
  gBatch = b;
  b->treeLength = treeLength;
  if (options && options[0]) {
    b->options = options;
    b->hasOptions = true;
  }

  // Self-hosted builtins join the batch: resolve against the live global,
  // delazify each tree, and add it to the registration digest so the walker
  // can read it.
  {
    JS::RootedVector<JSScript*> shScripts(cx);
    if (!night::ResolveSelfHostedRoots(cx, &shScripts, b->shPaths)) {
      gBatch = nullptr;
      js_delete(b);
      return InprocFail(cx, "selfhosted resolution failed");
    }
    for (size_t i = 0; i < shScripts.length(); i++) {
      if (!b->shScripts.get().append(shScripts[i])) {
        gBatch = nullptr;
        js_delete(b);
        JS_ReportOutOfMemory(cx);
        return false;
      }
    }
  }

  // Regex literal programs (user tree + self-hosted trees). May GC; done
  // before the walk takes raw heap addresses.
  std::set<std::pair<std::u16string, uint32_t>> regexSeen;
  bool collected =
      night::CollectRegexPrograms(cx, script, regexSeen, b->regexPrograms);
  for (size_t i = 0; collected && i < b->shScripts.get().length(); i++) {
    JS::Rooted<JSScript*> sh(cx, b->shScripts.get()[i]);
    collected =
        night::CollectRegexPrograms(cx, sh, regexSeen, b->regexPrograms);
  }
  if (!collected) {
    gBatch = nullptr;
    js_delete(b);
    return InprocFail(cx, "regex collection failed");
  }

  if (warmup == 0) {
    return BuildBatch(cx);
  }
  if (!night_runtime_capture_pristine_builtins(cx)) {
    gBatch = nullptr;
    js_delete(b);
    return InprocFail(cx, "snapshotting the builtins failed");
  }
  b->deferred = true;
  b->threshold = uint64_t(warmup) * treeLength;
  b->stackAnchor = StackPosition();
  for (size_t i = 0; i < treeLength; i++) {
    JSScript* s = night::NightAllScriptAt(i);
    MOZ_RELEASE_ASSERT(s->externalTierWord() == 0);
    s->setExternalTierWord(night::kNightWarmupTag);
  }
  // The self-hosted trees count their own calls, so a cold builtin can be
  // left out of the batch. (A script of both lists keeps its tree word.)
  b->batchLength = night::NightAllScriptsLength();
  for (size_t i = treeLength; i < b->batchLength; i++) {
    JSScript* s = night::NightAllScriptAt(i);
    uintptr_t word = s->externalTierWord();
    if (word == 0) {
      s->setExternalTierWord(night::kNightWarmupTag |
                             night::kNightWarmupSelfHosted);
    } else {
      MOZ_RELEASE_ASSERT(night::IsNightWarmupWord(word));
    }
  }
  night::gNightWarmupCall = WarmupCall;
  return true;
}
