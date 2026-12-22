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
//   3: Firefox 161 (ff161): 160's opcode table and Value tags, with the
//      shape's permuted-slots bit moved (runtime/NightInlineHeap.cpp), and
//      the emitter's inlined simple field initializers (InitProp and
//      InitHiddenElem in a base constructor). Every `>= 2` gate holds.
//      Details of 2:
//      159: JSWhyMagic renumbered and JS_GENERATOR_CLOSING
//      removed; a resumed generator gets [value, resume kind] and handles
//      throw and return resumptions in bytecode (no CheckResumeKind or
//      closing magic); DynamicImport takes an ImportPhase; the
//      explicit-resource-management ops are unconditional; module
//      generators hold their ModuleObject in the callee slot.

#ifndef runtime_NightEngineVersion_h
#define runtime_NightEngineVersion_h

#include "js/Value.h"    // JSWhyMagic, JSVAL_TAG_*
#include "vm/ConstantCompareOperand.h"  // js::ConstantCompareOperand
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

// The value tags the compiler emits, _(name, the engine's JSVAL_TAG_<name>):
// compiler/build.rs generates the Rust constants (compiler/src/wasm/value_tags.rs)
// from this block and refuses any other form of it. Newest version first.
// Nothing else in this file may name the macro, not even a comment.
// 160 gives every non-GC, non-double type an even code, so its immediates are
// not consecutive (translate.rs TAG_IMMEDIATE_SPAN). GCTHING_MIN is the lowest
// tag of a GC thing.
#if NIGHT_ENGINE_FF >= 160
#define NIGHT_VALUE_TAGS(_)     \
  _(CLEAR, 0xFFFFFF80)          \
  _(INT32, 0xFFFFFF82)          \
  _(NULL, 0xFFFFFF84)           \
  _(UNDEFINED, 0xFFFFFF86)      \
  _(BOOLEAN, 0xFFFFFF88)        \
  _(MAGIC, 0xFFFFFF8A)          \
  _(OBJECT, 0xFFFFFF8C)         \
  _(BIGINT, 0xFFFFFF8D)         \
  _(STRING, 0xFFFFFF8E)         \
  _(SYMBOL, 0xFFFFFF8F)         \
  _(GCTHING_MIN, 0xFFFFFF8B)
#elif NIGHT_ENGINE_FF >= 159
#define NIGHT_VALUE_TAGS(_)     \
  _(CLEAR, 0xFFFFFF80)          \
  _(INT32, 0xFFFFFF81)          \
  _(BOOLEAN, 0xFFFFFF82)        \
  _(UNDEFINED, 0xFFFFFF83)      \
  _(NULL, 0xFFFFFF84)           \
  _(MAGIC, 0xFFFFFF85)          \
  _(SYMBOL, 0xFFFFFF88)         \
  _(BIGINT, 0xFFFFFF89)         \
  _(OBJECT, 0xFFFFFF8C)         \
  _(STRING, 0xFFFFFF8E)         \
  _(GCTHING_MIN, 0xFFFFFF87)
#elif NIGHT_ENGINE_FF >= 147
#define NIGHT_VALUE_TAGS(_)     \
  _(CLEAR, 0xFFFFFF80)          \
  _(INT32, 0xFFFFFF81)          \
  _(BOOLEAN, 0xFFFFFF82)        \
  _(UNDEFINED, 0xFFFFFF83)      \
  _(NULL, 0xFFFFFF84)           \
  _(MAGIC, 0xFFFFFF85)          \
  _(STRING, 0xFFFFFF86)         \
  _(SYMBOL, 0xFFFFFF87)         \
  _(BIGINT, 0xFFFFFF89)         \
  _(OBJECT, 0xFFFFFF8C)         \
  _(GCTHING_MIN, 0xFFFFFF86)
#endif
#define JSVAL_TAG_GCTHING_MIN JS::detail::ValueLowerInclGCThingTag
#define NIGHT_CHECK_TAG(name, tag) \
  static_assert(uint32_t(JSVAL_TAG_##name) == tag, "value tag, compiler and engine: " #name);
NIGHT_VALUE_TAGS(NIGHT_CHECK_TAG)
#define NIGHT_VALUE_TAGS_CHECKED
#undef NIGHT_CHECK_TAG
#undef JSVAL_TAG_GCTHING_MIN

// The operand of StrictConstantEq/Ne, which the compiler decodes itself
// (translate.rs CMP_TYPE_*): the payload byte, then the type byte, a tag's low
// bits. The encoder's own shift and masks are private to the engine.
#define NIGHT_CHECK_CMP_TYPE(type, tag)                                    \
  static_assert(uint32_t(js::ConstantCompareOperand::EncodedType::type) == \
                    uint32_t(tag) - uint32_t(JSVAL_TAG_CLEAR),             \
                "translate.rs CMP_TYPE_*: " #type)
NIGHT_CHECK_CMP_TYPE(Int32, JSVAL_TAG_INT32);
NIGHT_CHECK_CMP_TYPE(Boolean, JSVAL_TAG_BOOLEAN);
NIGHT_CHECK_CMP_TYPE(Undefined, JSVAL_TAG_UNDEFINED);
NIGHT_CHECK_CMP_TYPE(Null, JSVAL_TAG_NULL);
#undef NIGHT_CHECK_CMP_TYPE
static_assert(sizeof(js::ConstantCompareOperand) == 2 &&
                  js::ConstantCompareOperand::OFFSET_OF_VALUE == 1 &&
                  js::ConstantCompareOperand::OFFSET_OF_TYPE == 2,
              "ConstantCompareOperand: not the opcode's next two bytes");

namespace js {
namespace night {

// The magic payloads the compiler emits (translate.rs MAGIC_*), and the
// resume sentinel EnterNightResume stages as `this` (MAGIC_RESUME_THIS):
// a magic no call passes as `this`.
static_assert(JSOP_SEMANTICS_VERSION >= 1 && JSOP_SEMANTICS_VERSION <= 3,
              "unsupported JSOP_SEMANTICS_VERSION: add the engine version (README, Engine versions)");
#if JSOP_SEMANTICS_VERSION == 1
static_assert(JS_ELEMENTS_HOLE == 0 && JS_NO_ITER_VALUE == 1 &&
                  JS_GENERATOR_CLOSING == 2 && JS_IS_CONSTRUCTING == 5 &&
                  JS_UNINITIALIZED_LEXICAL == 10,
              "translate.rs MAGIC_* (ff147)");
inline constexpr JSWhyMagic kNightResumeThisMagic = JS_GENERATOR_CLOSING;
#else  // 2 and 3
static_assert(JS_UNINITIALIZED_LEXICAL == 0 && JS_ELEMENTS_HOLE == 1 &&
                  JS_NO_ITER_VALUE == 2 && JS_IS_CONSTRUCTING == 5 &&
                  JS_ION_BAILOUT == 8,
              "translate.rs MAGIC_* (ff159)");
// Only Ion creates JS_ION_BAILOUT, and the wasm32 engine has no Ion; the
// runtime returns JS_GENERIC_MAGIC as a failure value, so not that.
inline constexpr JSWhyMagic kNightResumeThisMagic = JS_ION_BAILOUT;
#endif

}  // namespace night
}  // namespace js

#endif  // runtime_NightEngineVersion_h
