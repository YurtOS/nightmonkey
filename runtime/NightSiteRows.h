/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The fill rule of a site row that names raw cell addresses (a private-define
// row: two shapes and a symbol). Engine-free, so the runtime's unit-test
// program can test it (tests/runtime/layout_table_test.cpp).

#ifndef night_runtime_NightSiteRows_h
#define night_runtime_NightSiteRows_h

#include <stdint.h>

namespace js {
namespace night {

// Whether a row may be filled from an operation that began at the
// "before" samples and has just ended.
constexpr bool NightSiteRowFillAllowed(bool busyBefore, uint32_t genBefore,
                                       uint32_t genAfter, bool busyAfter) {
  // Stub: the rule comes with the populate.
  return true;
}

}  // namespace night
}  // namespace js

#endif  // night_runtime_NightSiteRows_h
