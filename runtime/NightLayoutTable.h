/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The layout table's pre-install check and the primitives it is built from.
// Header-only and free of engine symbols at link time, so the wasm32 unit
// tests (tests/runtime/layout_table_test.cpp) link it without the engine.

#ifndef night_runtime_NightLayoutTable_h
#define night_runtime_NightLayoutTable_h

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>  // malloc, free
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

class NightLayoutBlock;

// The comparison counter's default: nothing.
struct NightNoOp {
  void operator()() const {}
};

// Checks the serialized layout table for internal consistency (the order of
// the checks and their reasons are the contract; see the definition) and
// copies its words into *out. Pure. nullptr = the table is consistent and
// *out holds its words, not yet accepted; otherwise the reason, a static
// string, and *out is untouched. onCompare is called once per row
// comparison of the bound recomputation.
template <typename OnCompare = NightNoOp>
const char* NightParseLayoutTable(NightRange layout, NightRange cells,
                                  uint32_t atomCount, NightLayoutBlock* out,
                                  OnCompare&& onCompare = {});

// Only NightParseLayoutTable can make one: it alone fills a block's words.
class NightLayoutParseKey {
  NightLayoutParseKey() = default;
  template <typename OnCompare>
  friend const char* NightParseLayoutTable(NightRange, NightRange, uint32_t,
                                           NightLayoutBlock*, OnCompare&&);
};

// The accepted layout table: the serialized words, in one malloc'd block that
// install reads. Move-only; a move leaves the source empty and not accepted.
// Read sequentially through a Cursor; there is no by-index row access.
class NightLayoutBlock {
 public:
  struct Row {
    uint32_t nfields;
    const uint32_t* fields;
    uint32_t bound;
    const uint32_t* claims;
  };
  // Yields the rows in table order; next() is called rowCount() times.
  class Cursor {
    const uint32_t* p_;

   public:
    explicit Cursor(const NightLayoutBlock& b)
        : p_(b.words_ ? b.words_ + 2 : nullptr) {}
    Row next() {
      uint32_t n = p_[0];
      Row r{n, p_ + 1, p_[1 + n], p_ + 2 + n};
      p_ += 2 + 2 * size_t(n);
      return r;
    }
  };

  NightLayoutBlock() = default;
  ~NightLayoutBlock() { free(words_); }
  NightLayoutBlock(const NightLayoutBlock&) = delete;
  NightLayoutBlock& operator=(const NightLayoutBlock&) = delete;
  NightLayoutBlock(NightLayoutBlock&& o)
      : words_(o.words_), nwords_(o.nwords_), accepted_(o.accepted_) {
    o.words_ = nullptr;
    o.nwords_ = 0;
    o.accepted_ = false;
  }
  NightLayoutBlock& operator=(NightLayoutBlock&& o) {
    if (this != &o) {
      free(words_);
      words_ = o.words_;
      nwords_ = o.nwords_;
      accepted_ = o.accepted_;
      o.words_ = nullptr;
      o.nwords_ = 0;
      o.accepted_ = false;
    }
    return *this;
  }

  uint32_t flags() const { return words_ ? words_[0] : 0; }
  uint32_t rowCount() const { return words_ ? words_[1] : 0; }
  // The block itself, as the address range install reads.
  NightRange range() const {
    return {uint32_t(uintptr_t(words_)), uint32_t(nwords_ * 4)};
  }
  bool accepted() const { return accepted_; }
  Cursor cursor() const { return Cursor(*this); }

  // Takes ownership of `words` (malloc'd, `nwords` long); not accepted.
  void adopt(NightLayoutParseKey, uint32_t* words, uint32_t nwords) {
    *this = NightLayoutBlock();
    words_ = words;
    nwords_ = nwords;
  }

 private:
  uint32_t* words_ = nullptr;
  uint32_t nwords_ = 0;
  bool accepted_ = false;
};

// Stub: copies the bytes and accepts every table (today's install does).
template <typename OnCompare>
const char* NightParseLayoutTable(NightRange layout, NightRange cells,
                                  uint32_t atomCount, NightLayoutBlock* out,
                                  OnCompare&& onCompare) {
  (void)cells;
  (void)atomCount;
  (void)onCompare;
  uint32_t nwords = (layout.len + 3) / 4;
  auto* words = static_cast<uint32_t*>(malloc(nwords ? nwords * 4 : 4));
  if (!words) {
    return "out of memory";
  }
  memcpy(words, LinMem<const uint8_t>(layout.base), layout.len);
  out->adopt(NightLayoutParseKey(), words, nwords);
  return nullptr;
}

// Wasm pages to bytes, widened before the multiply: 65,536 pages is 2^32.
constexpr uint64_t NightPagesToBytes(uint32_t pages) {
  return uint64_t(pages) * 65536;
}

}  // namespace js::night

#endif  // night_runtime_NightLayoutTable_h
