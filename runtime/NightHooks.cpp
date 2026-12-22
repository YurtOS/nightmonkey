/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

#include "runtime/NightHooks.h"

#include "runtime/Night.h"
#include "runtime/NightContext.h"
#include "runtime/NightEntry.h"
#include "runtime/NightEngineVersion.h"  // JSOP_SEMANTICS_VERSION
#include "runtime/NightEnv.h"
#include "runtime/NightObjectWord.h"
#include "runtime/NightRegExp.h"
#include "runtime/NightRegistration.h"
#include "runtime/NightRuntime.h"  // js::night::NightInvalidateSiteRows
#include "runtime/NightStack.h"
#include "vm/GeneratorObject.h"
#include "vm/Interpreter.h"
#include "vm/JSFunction.h"
#include "vm/JSScript.h"
#include "vm/NativeObject.h"

#include "vm/BytecodeIterator-inl.h"
#include "vm/BytecodeLocation-inl.h"

#ifndef NIGHT_VALUE_TAGS_CHECKED
#  error "NightEngineVersion.h: the check of NIGHT_VALUE_TAGS was not compiled"
#endif

using namespace js;
using namespace js::night;

static uint32_t BumpSiteOf(JS::ExternalObjectMutation why) {
  switch (why) {
    case JS::ExternalObjectMutation::ToDictionary:
      return NightBumpSite::ToDictionary;
    case JS::ExternalObjectMutation::ChangeProperty:
      return NightBumpSite::ChangeProperty;
    case JS::ExternalObjectMutation::ChangeCustomDataProp:
      return NightBumpSite::ChangeCustomDataProp;
    case JS::ExternalObjectMutation::RemoveProperty:
      return NightBumpSite::RemoveProperty;
    case JS::ExternalObjectMutation::FreezeOrSeal:
      return NightBumpSite::FreezeOrSeal;
    case JS::ExternalObjectMutation::Swap:
      return NightBumpSite::ObjectSwap;
    case JS::ExternalObjectMutation::ObjectFlagChange:
      return NightBumpSite::ObjectFlagChange;
    case JS::ExternalObjectMutation::StoredValue:
      return NightBumpSite::StoredValue;
  }
  return 0;
}

// The tier's per-context state (NightStack.h): the context's value stack.
// A context whose state cannot be made (or whose stack region cannot) runs
// no compiled code: every entry checks for it.
extern "C" void NightCensusDumpContext(JSContext* cx);

static void NightDestroyContext(JSContext* cx, void* state) {
  auto* s = static_cast<nightrt::NightContextState*>(state);
  // The module's tables outlive this context's heap (JS::NightClearCaches).
  // The engine calls this hook before it tears the heap down, with the
  // state still attached.
  if (s->runtime && nightrt::NightStateOf(cx) == s) {
    // The census counts live in this state: print them before it goes.
    NightCensusDumpContext(cx);
    JS::NightClearCaches(cx);
  }
  if (s->runtime) {
    js::night::DeleteNightRuntimeState(s->runtime);
  }
  js_delete(s);
}

static void* NightNewContext(JSContext* cx) {
  auto* state = js_new<nightrt::NightContextState>();
  if (!state) {
    return nullptr;
  }
  state->runtime = js::night::NewNightRuntimeState();
  if (!state->stack.valid() || !state->runtime) {
    NightDestroyContext(cx, state);
    return nullptr;
  }
  return state;
}

extern "C" void NightCensusTraceConstructing(uint32_t oldWord,
                                             uint32_t newWord, uint32_t site);

// A context whose state could not be made keeps the hooks installed but runs
// no compiled code: the hooks that read per-context state do nothing for it.
#define NIGHT_NEEDS_STATE(cx) \
  if (!nightrt::NightStateOf(cx)) return

static void ObjectDemoted(JSContext* cx, JSObject* obj, uintptr_t oldWord,
                          JS::ExternalObjectMutation why) {
  NIGHT_NEEDS_STATE(cx);
  NightNoteDemotion(oldWord, BumpSiteOf(why));
  NightCensusTraceConstructing(oldWord, obj->externalWord(), BumpSiteOf(why));
}

static void PropertyAdded(JSContext* cx, NativeObject* obj, JS::PropertyKey id,
                          uint32_t slot, uint32_t numFixedSlots) {
  NIGHT_NEEDS_STATE(cx);
  NightAddPropCheck(obj, id, slot, numFixedSlots);
}

static void GlobalKeyChanged(JSContext* cx, JS::PropertyKey id) {
  NIGHT_NEEDS_STATE(cx);
  NightGlobalKeyBlow(id);
}

static void GlobalDataStored(JSContext* cx, JS::PropertyKey id,
                             uint64_t valueBits) {
  NIGHT_NEEDS_STATE(cx);
  NightGlobalDataStore(id, valueBits);
}

static void GlobalLexicalShadowAdded(JSContext* cx, uint64_t idBits) {
  NIGHT_NEEDS_STATE(cx);
  night_runtime_global_lexical_shadow_added(uintptr_t(idBits));
}

static void ObjectFuseInvalidated(JSContext* cx, js::ObjectFuse* fuse,
                                  uint32_t propSlot) {
  NIGHT_NEEDS_STATE(cx);
  NightObjectFuseInvalidated(fuse, propSlot);
}

static JS::ExternalEnterStatus Convert(EnterNightStatus status) {
  switch (status) {
    case EnterNightStatus::Error:
      return JS::ExternalEnterStatus::Error;
    case EnterNightStatus::Ok:
      return JS::ExternalEnterStatus::Ok;
    case EnterNightStatus::NotEntered:
      break;
  }
  return JS::ExternalEnterStatus::NotEntered;
}

// A script carrying a warm-up word (NightRegistration.h) has no compiled
// body yet: count the call, which may build the batch, and let the
// interpreter run this one.
static JS::ExternalEnterStatus WarmupCall(JSContext* cx, JSScript* script) {
  if (gNightWarmupCall && !gNightWarmupCall(cx, script)) {
    return JS::ExternalEnterStatus::Error;
  }
  return JS::ExternalEnterStatus::NotEntered;
}

static JS::ExternalEnterStatus EnterScript(JSContext* cx, RunState& state) {
  if (IsNightWarmupWord(state.script()->externalTierWord())) {
    return WarmupCall(cx, state.script());
  }
  return Convert(MaybeEnterNight(cx, state));
}

static JS::ExternalEnterStatus EnterCall(JSContext* cx, const CallArgs& args,
                                         JSScript* script, bool constructing) {
  if (IsNightWarmupWord(script->externalTierWord())) {
    return WarmupCall(cx, script);
  }
  return Convert(MaybeEnterNight(cx, args, script, constructing));
}

static bool IsForeignGenerator(JSContext* cx, AbstractGeneratorObject* gen) {
  return IsNightResumable(gen);
}

static JS::ExternalEnterStatus NightResumeGeneratorHook(
    JSContext* cx, JS::Handle<AbstractGeneratorObject*> gen,
    JS::HandleValue arg, JS::HandleValue resumeKind,
    JS::MutableHandleValue rval) {
  return Convert(EnterNightResume(cx, gen, arg, resumeKind, rval));
}

static void TraceRoots(JSContext* cx, JSTracer* trc) {
  // The AOT value stack is the sole root region for compiled frames (their
  // args/this/locals/operands are boxed JS::Values living there, not in the
  // GC heap); the engine calls this on every GC, minor and major, so a
  // nursery collection forwards the nursery pointers it holds.
  if (nightrt::NightContextState* state = nightrt::NightStateOf(cx)) {
    state->stack.trace(trc);
    // The start of marking and a compaction's pointer update both trace the
    // roots with the heap in a major collection: the point where the site
    // rows are emptied whatever the slice callback does. (The hook also runs
    // in minor collections and plain heap traces.) After the state is
    // destroyed this hook finds none, and no compiled code runs.
    if (state->runtime && JS::RuntimeHeapIsMajorCollecting()) {
      NightInvalidateSiteRows(cx);
    }
  }
}

static void SourceAssigned(JSContext* cx) {
  NIGHT_NEEDS_STATE(cx);
  NightBlowDynamicCodeFuse();
}

#if JSOP_SEMANTICS_VERSION >= 2
// 159's js::CanSkipAwait asks before it skips an await: compiled frames sit
// on no engine activation, so while one is executing (AutoLiveCompiledFrame)
// an interpreted generator resumed under it must not look alone.
static bool ExternalFramesLive(JSContext* cx) {
  nightrt::NightContextState* state = nightrt::NightStateOf(cx);
  return state && state->liveFrames != 0;
}

// The engine's scripted-caller queries (JS::DescribeScriptedCaller,
// js::DescribeScriptedCallerForCompilation) cannot see compiled frames; this
// names the innermost one that is calling out, if any (patch 0015). The
// guards (nightrt::AutoCallerFrame) are walked newest first: a frame's script
// comes from its slot 0, the callee or, for global code, the script as a
// private GC thing. Slot 0 is traced in place, so the script is current even
// after a compacting GC; nothing here is held across a call. A self-hosted
// frame (the compiled Array.prototype.forEach and friends) is skipped, as the
// engine's iterators skip it, so the caller it was called from is reported.
static JSScript* InnermostFrame(JSContext* cx, js::Activation** activation) {
  nightrt::NightContextState* state = nightrt::NightStateOf(cx);
  if (!state) {
    return nullptr;
  }
  for (nightrt::AutoCallerFrame* g = state->callerTop; g; g = g->prev()) {
    JS::Value slot0 = g->frame()[0];
    JSScript* script = nullptr;
    if (slot0.isObject()) {
      JSObject& obj = slot0.toObject();
      if (obj.is<JSFunction>()) {
        JSFunction& fun = obj.as<JSFunction>();
        if (fun.hasBaseScript() && fun.baseScript()->hasBytecode()) {
          script = fun.nonLazyScript();
        }
      }
    } else if (slot0.isPrivateGCThing()) {
      script = static_cast<JSScript*>(slot0.toGCThing());
    }
    if (script && !script->selfHosted()) {
      *activation = g->activation();
      return script;
    }
  }
  return nullptr;
}
#endif

#if JSOP_SEMANTICS_VERSION >= 2
// The engine's stack captures (Error.stack, an Error's location, an error
// report's; ExternalCompilerHooks::forEachFrame) cannot see compiled frames.
// Each entry guard (nightrt::AutoCallerFrame::isEntry) starts a run of
// compiled frames on the value stack: from the entry frame, each frame's
// site word (FrameLayout::site, SiteWord in compiler/src/wasm/baseline/
// layout.rs) names the op it is calling out at and, for a direct call of a
// compiled body or an inlined callee's frame, where the callee's frame is;
// the frame whose word names no callee is the run's innermost. A frame
// stores its word before every call out that can run script, allocate or
// throw, so each word on the walk is current. Nothing here allocates on the
// GC heap or runs script.

// Whether a frame of `script` has its variable region past the actuals
// beyond its formals (FrameLayout::rebase_vp; layout::reads_actuals): a
// mapped arguments object, or an op reading the actuals. Asked only for a
// frame called with more actuals than formals; it scans the bytecode each
// time (a capture is not a hot path).
static bool FrameReadsActuals(JSScript* script) {
  if (script->needsArgsObj() && script->hasMappedArgsObj()) {
    return true;
  }
  for (js::BytecodeLocation loc : js::AllBytecodesIterable(script)) {
    JSOp op = loc.getOp();
    if (op == JSOp::Arguments || op == JSOp::Rest ||
        op == JSOp::GetActualArg) {
      return true;
    }
  }
  return false;
}

// A compiled frame's script, from its slot 0: the callee or, for global
// code, the script itself (see InnermostFrame).
static JSScript* FrameScript(const JS::Value& slot0) {
  if (slot0.isObject()) {
    JSObject& obj = slot0.toObject();
    if (obj.is<JSFunction>()) {
      JSFunction& fun = obj.as<JSFunction>();
      if (fun.hasBaseScript() && fun.baseScript()->hasBytecode()) {
        return fun.nonLazyScript();
      }
    }
    return nullptr;
  }
  if (slot0.isPrivateGCThing()) {
    return static_cast<JSScript*>(slot0.toGCThing());
  }
  return nullptr;
}

namespace {
struct SiteWordFields {
  bool call;
  uint32_t pc, offset, argc;
};
}  // namespace

// Decode a site word (SiteWord::encode); false for SiteWord::NONE.
static bool DecodeSiteWord(uint64_t w, SiteWordFields* out) {
  constexpr uint32_t pcShift = 2;
  constexpr uint32_t offShift = pcShift + js::night::Night_siteWordPcBits;
  constexpr uint32_t argcShift = offShift + js::night::Night_siteWordOffsetBits;
  static_assert(argcShift + js::night::Night_siteWordArgcBits <= 52,
                "a site word must stay a double Value below 2^52");
  auto field = [w](uint32_t shift, uint32_t bits) {
    return uint32_t((w >> shift) & ((uint64_t(1) << bits) - 1));
  };
  if (!(w & 1)) {
    return false;
  }
  out->call = (w & 2) != 0;
  out->pc = field(pcShift, js::night::Night_siteWordPcBits);
  out->offset = field(offShift, js::night::Night_siteWordOffsetBits);
  out->argc = field(argcShift, js::night::Night_siteWordArgcBits);
  return true;
}

static void ForEachFrame(JSContext* cx,
                         bool (*frame)(void* closure,
                                       const JS::ExternalTierFrame& f),
                         void* closure) {
  nightrt::NightContextState* state = nightrt::NightStateOf(cx);
  if (!state) {
    return;
  }
  // Every live frame's slots are below the top the innermost call out
  // published; a word past it would be a dead frame's. The walk counts
  // slots from the stack's base and compares counts before it forms a
  // pointer (DESIGN.md section 9).
  JS::Value* base = state->stack.base();
  size_t live = size_t(state->stack.top() - base);
  // One run's frames, oldest first, reported newest first.
  js::Vector<JS::ExternalTierFrame, 32, js::SystemAllocPolicy> run;
  for (nightrt::AutoCallerFrame* g = state->callerTop; g; g = g->prev()) {
    if (!g->isEntry()) {
      continue;
    }
    run.clear();
    if (g->frame() < base) {
      continue;
    }
    size_t sp = size_t(g->frame() - base);
    size_t argc = g->argc();
    // Each step moves up the stack (a callee's frame is at least two slots
    // above its caller's `vp`), so the walk ends.
    while (sp < live && live - sp >= 2) {
      JSScript* script = FrameScript(base[sp]);
      if (!script) {
        break;
      }
      JSFunction* fun = script->function();
      size_t nargs = fun ? fun->nargs() : 0;
      size_t vp = sp;
      if (argc > nargs && FrameReadsActuals(script)) {
        vp += argc - nargs;
      }
      size_t slot = vp + 2 + nargs;
      if (slot >= live) {
        break;
      }
      SiteWordFields site;
      if (!DecodeSiteWord(base[slot].asRawBits(), &site)) {
        break;
      }
      if (!run.append(
              JS::ExternalTierFrame{script, site.pc, g->activation()})) {
        break;
      }
      if (!site.call || site.offset < 2) {
        break;
      }
      sp = vp + site.offset;
      argc = site.argc;
    }
    for (size_t i = run.length(); i > 0; i--) {
      if (!frame(closure, run[i - 1])) {
        return;
      }
    }
  }
}

#endif

JS::ExternalCompilerHooks js::night::gNightHooks = {
    /* newContext */ NightNewContext,
    /* destroyContext */ NightDestroyContext,
    /* objectDemoted */ ObjectDemoted,
    /* storeClearMask */ kStoreClearMask,
    /* storeNonNumberClearMask */ kStoreNonNumberClearMask,
    /* propertyAdded */ PropertyAdded,
    /* shapeForAdd */ NightShapeForAdd,
    /* globalKeyChanged */ GlobalKeyChanged,
    /* globalDataStored */ GlobalDataStored,
    /* globalLexicalShadowAdded */ GlobalLexicalShadowAdded,
    /* objectFuseInvalidated */ ObjectFuseInvalidated,
    /* enterScript */ EnterScript,
    /* enterCall */ EnterCall,
    /* isForeignGenerator */ IsForeignGenerator,
    /* resumeGenerator */ NightResumeGeneratorHook,
    /* traceRoots */ TraceRoots,
    /* sourceAssigned */ SourceAssigned,
    /* minConstructorThisSlots */ 0,
    /* regexpMatch */ irregexp::TryNightRegexMatch,
#if JSOP_SEMANTICS_VERSION >= 2
    /* externalFramesLive */ ExternalFramesLive,
    /* innermostFrame */ InnermostFrame,
    /* forEachFrame */ ForEachFrame,
#endif
};

void js::night::NightInstallHooks(JSRuntime* rt) {
  JS::SetExternalCompilerHooks(rt, &gNightHooks);
}
