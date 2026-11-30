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
#include "runtime/NightStack.h"
#include "vm/GeneratorObject.h"
#include "vm/Interpreter.h"
#include "vm/JSFunction.h"
#include "vm/JSScript.h"
#include "vm/NativeObject.h"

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
#endif
};

void js::night::NightInstallHooks(JSRuntime* rt) {
  JS::SetExternalCompilerHooks(rt, &gNightHooks);
}
