/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The layout table's pre-install check and the primitives it is built from.
// Header-only and free of engine symbols at link time, so the wasm32 unit
// tests (tests/runtime/layout_table_test.cpp) link it without the engine.

#ifndef night_runtime_NightLayoutTable_h
#define night_runtime_NightLayoutTable_h

#include <stddef.h>
#include <stdint.h>
#include <string.h>  // memcpy

#include <algorithm>  // std::equal

#include "runtime/NightEnv.h"           // NightEnvDesc, NightEnvDescHeaderWords
#include "runtime/NightRegistration.h"  // NightAotAbiVersion

// Reinterpret a linear-memory byte offset as a typed host pointer. The reactor
// identity-maps its linear memory, so the u32 offset IS the host address; this
// centralizes the dozens of offset-to-typed-pointer casts. Taking `uintptr_t`
// matches the original static_cast for any integer offset width (u32 offsets
// widen; already-wide offsets pass through).
template <typename T>
inline T* LinMem(uintptr_t addr) {
  return reinterpret_cast<T*>(addr);
}

// Little-endian cursor over a merge-embedded byte table. `u32()` reads without
// its own bounds check -- callers gate on `remaining()` exactly as the
// hand-written parsers did; the raw `p`/`end` stay accessible for
// variable-length byte fields.
struct ByteReader {
  const uint8_t* p;
  const uint8_t* end;
  ByteReader(uint32_t base, uint32_t len)
      : p(LinMem<const uint8_t>(base)), end(p + len) {}
  size_t remaining() const { return size_t(end - p); }
  uint32_t u32() {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    p += sizeof(v);
    return v;
  }
};

namespace js::night {

// A range named by two 32-bit wire words; sums are formed in 64 bits and
// cannot wrap.
struct NightRange {
  uint32_t base = 0;
  uint32_t len = 0;
  uint64_t end() const { return uint64_t(base) + len; }
};

// A readable, representable input range: len <= PTRDIFF_MAX (0x7FFF'FFFF),
// end <= memBytes, end < 2^32.
inline bool NightInputRangeOk(NightRange r, uint64_t memBytes) {
  return r.len <= 0x7FFF'FFFFu && r.end() <= memBytes &&
         r.end() < (uint64_t(1) << 32);
}

// Half-open; an empty range overlaps nothing.
inline bool NightRangesOverlap(NightRange a, NightRange b) {
  return a.len && b.len && a.base < b.end() && b.base < a.end();
}

// Non-strict: an <= bn and b[0..an) == a. A row is its own prefix; the empty
// row is a prefix of every row.
inline bool LayoutRowIsPrefix(const uint32_t* a, size_t an, const uint32_t* b,
                              size_t bn) {
  return an <= bn && std::equal(a, a + an, b);
}

// The atom table: `u32 count`, then `count` x (`u32 char_len`, `char_len` x
// LE `u16`). Visits each atom that decodes completely, in order, as
// each(chars, clen); returns how many. 0 when len < 4. The length test is a
// divide: `clen * 2` wraps in a 32-bit size_t, and after `clen <=
// remaining / 2` advancing by 2 * clen cannot.
// Precondition: NightInputRangeOk({base, len}, memory size).
template <typename F>
uint32_t NightWalkAtoms(uint32_t base, uint32_t len, F&& each) {
  if (len < sizeof(uint32_t)) {
    return 0;
  }
  ByteReader br(base, len);
  uint32_t count = br.u32();
  uint32_t n = 0;
  for (; n < count; n++) {
    if (br.remaining() < sizeof(uint32_t)) {
      break;
    }
    uint32_t clen = br.u32();
    if (clen > br.remaining() / 2) {
      break;
    }
    each(br.p, clen);
    br.p += size_t(clen) * 2;
  }
  return n;
}

inline uint32_t NightCountAtoms(uint32_t base, uint32_t len) {
  return NightWalkAtoms(base, len, [](const uint8_t*, uint32_t) {});
}

// Wasm pages to bytes, widened before the multiply: 65,536 pages is 2^32.
constexpr uint64_t NightPagesToBytes(uint32_t pages) {
  return uint64_t(pages) * 65536;
}

}  // namespace js::night

#endif  // night_runtime_NightLayoutTable_h
