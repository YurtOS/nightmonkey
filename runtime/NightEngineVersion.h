/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The engine version the runtime is built for, and what the compiler
// assumes of that engine beyond its opcode table.
//
// NIGHT_JSOP_SEMANTICS_VERSION is the JSOP_SEMANTICS_VERSION recorded in
// the opcode table NIGHT_ENGINE_VERSION selects (compiler/src/opcodes/,
// passed by CMake); it must be the engine's own. The per-version code in
// the runtime keys on it.
//
//   1: Firefox 147 (ff147).
//   2: Firefox 159 (ff159) and 160 (ff160; the same opcode table and
//      semantics, different Value tags: NIGHT_ENGINE_FF tells them apart).
//      159: JSWhyMagic renumbered and JS_GENERATOR_CLOSING
//      removed; a resumed generator gets [value, resume kind] and handles
//      throw and return resumptions in bytecode (no CheckResumeKind or
//      closing magic); DynamicImport takes an ImportPhase; the
//      explicit-resource-management ops are unconditional; module
//      generators hold their ModuleObject in the callee slot.
//   3: Firefox 161 (ff161): 160's opcode table and Value tags; the emitter
//      inlines simple field initializers into class constructors by
//      default, and the shape's permuted-slots bit moved
//      (runtime/NightInlineHeap.cpp). It takes the 159 arms: the runtime's
//      per-version checks are `>= 2`, and the JSWhyMagic block below names
//      3 next to 2.

#ifndef runtime_NightEngineVersion_h
#define runtime_NightEngineVersion_h

#include "js/Value.h"    // JSWhyMagic, JSVAL_TAG_*
#include "vm/Opcodes.h"  // JSOP_SEMANTICS_VERSION

#ifndef NIGHT_ENGINE_FF
#  error "NIGHT_ENGINE_FF (the Firefox major version) is set by CMake from NIGHT_ENGINE_VERSION"
#endif
#ifndef NIGHT_JSOP_SEMANTICS_VERSION
#  error "NIGHT_JSOP_SEMANTICS_VERSION is set by CMake from the selected opcode table"
#endif
static_assert(JSOP_SEMANTICS_VERSION == NIGHT_JSOP_SEMANTICS_VERSION,
              "the engine's bytecode semantics are not the selected opcode "
              "table's: build with the NIGHT_ENGINE_VERSION of this engine");

// The value tags the compiler emits (compiler/src/wasm/translate.rs TAG_*
// and mir/abi.rs VAL_GCTHING_TAG_MIN, the engine's
// ValueLowerInclGCThingTag). 159 renumbered JSVAL_TYPE_STRING, _SYMBOL and
// _PRIVATE_GCTHING.
static_assert(JSVAL_TAG_CLEAR == 0xFFFFFF80, "translate.rs TAG_CLEAR");
static_assert(JSVAL_TAG_NULL == 0xFFFFFF84, "translate.rs TAG_NULL");
static_assert(JSVAL_TAG_OBJECT == 0xFFFFFF8C, "translate.rs TAG_OBJECT");
#if NIGHT_ENGINE_FF >= 160
// 160 gave every non-GC, non-double type an even code (Value.h); the immediates
// are no longer consecutive (translate.rs TAG_IMMEDIATE_SPAN).
static_assert(JSVAL_TAG_INT32 == 0xFFFFFF82, "translate.rs TAG_INT32 (ff160)");
static_assert(JSVAL_TAG_UNDEFINED == 0xFFFFFF86, "translate.rs TAG_UNDEFINED (ff160)");
static_assert(JSVAL_TAG_BOOLEAN == 0xFFFFFF88, "translate.rs TAG_BOOLEAN (ff160)");
static_assert(JSVAL_TAG_MAGIC == 0xFFFFFF8A, "translate.rs TAG_MAGIC (ff160)");
static_assert(JSVAL_TAG_BIGINT == 0xFFFFFF8D, "translate.rs TAG_BIGINT_HI (ff160)");
static_assert(JSVAL_TAG_STRING == 0xFFFFFF8E, "translate.rs TAG_STRING (ff160)");
static_assert(JSVAL_TAG_SYMBOL == 0xFFFFFF8F, "translate.rs TAG_SYMBOL (ff160)");
static_assert(uint32_t(JS::detail::ValueLowerInclGCThingTag) == 0xFFFFFF8Bu,
              "abi.rs VAL_GCTHING_TAG_MIN (ff160)");
#else
static_assert(JSVAL_TAG_INT32 == 0xFFFFFF81, "translate.rs TAG_INT32");
static_assert(JSVAL_TAG_BOOLEAN == 0xFFFFFF82, "translate.rs TAG_BOOLEAN");
static_assert(JSVAL_TAG_UNDEFINED == 0xFFFFFF83, "translate.rs TAG_UNDEFINED");
static_assert(JSVAL_TAG_MAGIC == 0xFFFFFF85, "translate.rs TAG_MAGIC");
static_assert(JSVAL_TAG_BIGINT == 0xFFFFFF89, "translate.rs TAG_BIGINT_HI");
#if JSOP_SEMANTICS_VERSION == 1
static_assert(JSVAL_TAG_STRING == 0xFFFFFF86, "translate.rs TAG_STRING (ff147)");
static_assert(JSVAL_TAG_SYMBOL == 0xFFFFFF87, "translate.rs TAG_SYMBOL (ff147)");
static_assert(uint32_t(JS::detail::ValueLowerInclGCThingTag) == 0xFFFFFF86u,
              "abi.rs VAL_GCTHING_TAG_MIN (ff147)");
#elif JSOP_SEMANTICS_VERSION == 2
static_assert(JSVAL_TAG_STRING == 0xFFFFFF8E, "translate.rs TAG_STRING (ff159)");
static_assert(JSVAL_TAG_SYMBOL == 0xFFFFFF88, "translate.rs TAG_SYMBOL (ff159)");
static_assert(uint32_t(JS::detail::ValueLowerInclGCThingTag) == 0xFFFFFF87u,
              "abi.rs VAL_GCTHING_TAG_MIN (ff159)");
#endif
#endif  // NIGHT_ENGINE_FF

namespace js {
namespace night {

// The magic payloads the compiler emits (translate.rs MAGIC_*), and the
// resume sentinel EnterNightResume stages as `this` (MAGIC_RESUME_THIS):
// a magic no call passes as `this`.
#if JSOP_SEMANTICS_VERSION == 1
static_assert(JS_ELEMENTS_HOLE == 0 && JS_NO_ITER_VALUE == 1 &&
                  JS_GENERATOR_CLOSING == 2 && JS_IS_CONSTRUCTING == 5 &&
                  JS_UNINITIALIZED_LEXICAL == 10,
              "translate.rs MAGIC_* (ff147)");
inline constexpr JSWhyMagic kNightResumeThisMagic = JS_GENERATOR_CLOSING;
#elif JSOP_SEMANTICS_VERSION == 2 || JSOP_SEMANTICS_VERSION == 3
// 161 (3) keeps 159's JSWhyMagic numbering.
static_assert(JS_UNINITIALIZED_LEXICAL == 0 && JS_ELEMENTS_HOLE == 1 &&
                  JS_NO_ITER_VALUE == 2 && JS_IS_CONSTRUCTING == 5 &&
                  JS_ION_BAILOUT == 8,
              "translate.rs MAGIC_* (ff159)");
// Only Ion creates JS_ION_BAILOUT, and the wasm32 engine has no Ion; the
// runtime returns JS_GENERIC_MAGIC as a failure value, so not that.
inline constexpr JSWhyMagic kNightResumeThisMagic = JS_ION_BAILOUT;
#else
#  error "unsupported JSOP_SEMANTICS_VERSION: add the engine version (README, Engine versions)"
#endif

}  // namespace night
}  // namespace js

#endif  // runtime_NightEngineVersion_h
