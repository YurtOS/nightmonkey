/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The fill rule of a site row that names raw cell addresses (a private-define
// row: two shapes and a symbol), and when such a row already holds a define.
// Engine-free, so the runtime's unit-test program can test both
// (tests/runtime/layout_table_test.cpp).

#ifndef night_runtime_NightSiteRows_h
#define night_runtime_NightSiteRows_h

#include <stdint.h>

namespace js {
namespace night {

// Whether a row may be filled from an operation that began at the
// "before" samples and has just ended: only across an idle collector. Then
// every address read before the operation is still that cell's.
constexpr bool NightSiteRowFillAllowed(bool busyBefore, uint32_t genBefore,
                                       uint32_t genAfter, bool busyAfter) {
  // Idle before, no start of marking in between (it moves the generation:
  // NightInvalidateSiteRows), idle after.
  return !busyBefore && genBefore == genAfter && !busyAfter;
}

// Whether a private-define row already holds the add of `key` to an object of
// shape `shape`: the row's old shape and key are this define's, the two
// compares of the compiled arm. A fill would then store what the row has: the
// same old shape and key give the same add (the new shape and the slot follow
// from them). An empty row (old shape 0) holds nothing: no object's shape is
// 0.
constexpr bool NightPrivateDefineRowHolds(uint32_t rowOldShape, uint32_t rowKey,
                                          uint32_t shape, uint32_t key) {
  return rowOldShape == shape && rowKey == key;
}

}  // namespace night
}  // namespace js

#endif  // night_runtime_NightSiteRows_h
