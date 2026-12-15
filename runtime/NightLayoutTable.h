/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The layout table's pre-install check and the primitives it is built from.
// Header-only and free of engine symbols at link time, so the wasm32 unit
// tests (tests/runtime/layout_table_test.cpp) link it without the engine.

#ifndef night_runtime_NightLayoutTable_h
#define night_runtime_NightLayoutTable_h

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>   // fprintf
#include <stdlib.h>  // malloc, free, abort
#include <string.h>  // memcpy, memmove

#include <algorithm>  // std::equal, std::lexicographical_compare, std::sort
#include <vector>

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

// A row entry with this bit is opaque: its slot holds a property keyed by
// some private name (occupancy, never identity). The low bits number the
// private names of one table; any other entry is an atom id
// (`LAYOUT_OPAQUE`, compiler/src/wasm/mod.rs).
constexpr uint32_t kLayoutOpaque = 0x8000'0000;
inline bool LayoutEntryIsOpaque(uint32_t entry) {
  return (entry & kLayoutOpaque) != 0;
}

// Whether none of a row's first n entries is opaque.
inline bool LayoutRowPrefixIsNamed(const uint32_t* row, size_t n) {
  return std::none_of(row, row + n, LayoutEntryIsOpaque);
}

// The installed row a named prefill of `n` fields fills, for an allocation
// whose stamp word is `stampWord`: the row of the word's early key, when it
// has at least `n` entries and none of its first `n` is opaque (a named
// prefill stops before the first opaque entry; entries past `n` are not
// looked at). Null: not prefilled.
inline const std::vector<uint32_t>* NightPrefillRow(
    const std::vector<std::vector<uint32_t>>& rows, uint32_t stampWord,
    uint32_t n) {
  uint32_t half = stampWord >> 16;
  uint32_t k = (half & 0x8000) ? (half >> 2) & 0xfff : 0;
  if (k == 0 || k - 1 >= rows.size() || rows[k - 1].size() < n ||
      !LayoutRowPrefixIsNamed(rows[k - 1].data(), n)) {
    return nullptr;
  }
  return &rows[k - 1];
}

// Whether the stamp helpers may publish installed row `layoutId` on an
// object whose class word is `word` (D9): a row with an opaque entry only
// when the word is the constructing sentinel with the row's own early key.
// Never from a keyless or prefix-keyed word, never from a stamped one: only
// under the row's own key was every add that kept SLOTS checked against
// this row. A named row is not this function's to refuse, nor is an id with
// no installed row. An id with no twelve-bit key (D10: id + 1 >= 0x1000)
// matches no word: the comparison is on the unmasked id + 1.
inline bool NightRowStampAllowed(
    const std::vector<std::vector<uint32_t>>& rows, uint32_t layoutId,
    uint32_t word) {
  if (layoutId >= rows.size() ||
      LayoutRowPrefixIsNamed(rows[layoutId].data(), rows[layoutId].size())) {
    return true;
  }
  uint32_t half = word >> 16;
  return (half & 0x8000) && ((half >> 2) & 0xfff) == layoutId + 1;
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

// The one pre-install sequence; it alone marks a block accepted. See the
// definition.
inline const char* NightAcceptLayout(const NightEnvDesc& env, uint64_t memBytes,
                                     NightRange extraProtected,
                                     NightRange extraWrite,
                                     NightLayoutBlock* out);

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
  ~NightLayoutBlock() {
    free(words_);
    free(atoms_);
  }
  NightLayoutBlock(const NightLayoutBlock&) = delete;
  NightLayoutBlock& operator=(const NightLayoutBlock&) = delete;
  NightLayoutBlock(NightLayoutBlock&& o)
      : words_(o.words_),
        nwords_(o.nwords_),
        atoms_(o.atoms_),
        atomsLen_(o.atomsLen_),
        atomCount_(o.atomCount_),
        accepted_(o.accepted_) {
    o.words_ = nullptr;
    o.nwords_ = 0;
    o.atoms_ = nullptr;
    o.atomsLen_ = 0;
    o.atomCount_ = 0;
    o.accepted_ = false;
  }
  NightLayoutBlock& operator=(NightLayoutBlock&& o) {
    if (this != &o) {
      free(words_);
      free(atoms_);
      words_ = o.words_;
      nwords_ = o.nwords_;
      atoms_ = o.atoms_;
      atomsLen_ = o.atomsLen_;
      atomCount_ = o.atomCount_;
      accepted_ = o.accepted_;
      o.words_ = nullptr;
      o.nwords_ = 0;
      o.atoms_ = nullptr;
      o.atomsLen_ = 0;
      o.atomCount_ = 0;
      o.accepted_ = false;
    }
    return *this;
  }

  uint32_t flags() const { return words_ ? words_[0] : 0; }
  uint32_t rowCount() const { return words_ ? words_[1] : 0; }
  // The layout words, as the address range install reads.
  NightRange range() const {
    return {uint32_t(uintptr_t(words_)), uint32_t(nwords_ * 4)};
  }
  bool accepted() const { return accepted_; }
  // The block's copy of the atom table, taken at acceptance: what install
  // builds the atoms from, never the input range.
  NightRange atoms() const { return {uint32_t(uintptr_t(atoms_)), atomsLen_}; }
  // The atom count of that copy, which the row ids were checked against.
  uint32_t atomCount() const { return atomCount_; }
  Cursor cursor() const { return Cursor(*this); }

  // Takes ownership of `words` (malloc'd, `nwords` long); not accepted.
  void adopt(NightLayoutParseKey, uint32_t* words, uint32_t nwords) {
    *this = NightLayoutBlock();
    words_ = words;
    nwords_ = nwords;
  }

 private:
  friend const char* NightAcceptLayout(const NightEnvDesc&, uint64_t,
                                       NightRange, NightRange,
                                       NightLayoutBlock*);
  // Takes ownership of `atoms` (malloc'd or null, `len` bytes).
  void setAtoms(uint8_t* atoms, uint32_t len, uint32_t count) {
    free(atoms_);
    atoms_ = atoms;
    atomsLen_ = len;
    atomCount_ = count;
  }
  void setAccepted() { accepted_ = true; }

  uint32_t* words_ = nullptr;
  uint32_t nwords_ = 0;
  uint8_t* atoms_ = nullptr;
  uint32_t atomsLen_ = 0;
  uint32_t atomCount_ = 0;
  bool accepted_ = false;
};

// The wire (compiler/src/wasm/mod.rs, serialize_layout_table): `u32 flags,
// u32 rowCount`, then per row `u32 nfields`, `nfields` x `u32 entry`,
// `u32 bound`, `nfields` x `u32 claim`. An entry is an atom id or
// `kLayoutOpaque | k`. The checks, in this order, each with
// its own reason; every count is checked before arithmetic that uses it:
//   1. an 8-byte header;
//   2. rowCount < LayoutKey::LIMIT (0x7FFF), before anything is sized by it;
//   3. per row, in wire order: the nfields word is present; nfields <= 16
//      (before the row's extent 4 * (2 * nfields + 1) is formed, which wraps
//      on wasm32 for large nfields); the rest of the row is present; every
//      entry, in order, is an atom id < atomCount, or opaque with: k at
//      most the number of distinct k before it in the table (dense, in
//      first-use order: no gap, no count word needed), no equal entry
//      earlier in its row, and claim word 0;
//   4. no bytes remain;
//   5. 8 * rowCount == cells.len (one [bound, own bound] cell per row);
//   6. cells.base is 8-aligned;
//   7. each bound is 16 + 8 * the longest row it is a prefix of (itself
//      included), recomputed by sorting the rows and one stack pass.
// After check 1 the input is copied, once, into the buffer that becomes the
// block, and checks 2-7 read only that copy: the input range is only known to
// be inside linear memory (NightAcceptLayout checks it first, so the copy is
// bounded by real memory), not to be owned, and it may name heap memory this
// function's own allocations reuse. The only other allocation is the
// temporary row index, sized by the checked rowCount.
template <typename OnCompare>
const char* NightParseLayoutTable(NightRange layout, NightRange cells,
                                  uint32_t atomCount, NightLayoutBlock* out,
                                  OnCompare&& onCompare) {
  if (layout.len < 8) {
    return "layout table has no header";
  }
  struct Owned {
    uint32_t* p;
    ~Owned() { free(p); }
  } copy{static_cast<uint32_t*>(malloc(layout.len))};
  if (!copy.p) {
    return "out of memory";
  }
  // memmove: the input may overlap the new buffer when it names free memory.
  memmove(copy.p, LinMem<const uint8_t>(layout.base), layout.len);
  const uint8_t* in = reinterpret_cast<const uint8_t*>(copy.p);
  auto word = [in](uint32_t off) {
    uint32_t v;
    memcpy(&v, in + off, sizeof(v));
    return v;
  };
  // A checked row's atom ids, copied out. The count is re-read from the copy,
  // which nothing else writes; check 3 bounded it.
  auto fieldsOf = [&](uint32_t off, uint32_t (&f)[16]) {
    uint32_t n = word(off);
    if (n > 16) {
      fprintf(stderr, "night: layout row has %u fields after the check\n", n);
      abort();
    }
    memcpy(f, in + off + 4, 4 * size_t(n));
    return n;
  };

  uint32_t rowCount = word(4);
  if (rowCount >= 0x7FFF) {
    return "row count out of range";
  }
  // Row offsets, then the bound pass's stack of (offset, longest extension).
  struct Index {
    uint32_t* p;
    ~Index() { free(p); }
  } index{static_cast<uint32_t*>(malloc(3 * 4 * size_t(rowCount) + 4))};
  if (!index.p) {
    return "out of memory";
  }

  uint32_t pos = 8;
  uint32_t opaqueSeen = 0;  // distinct k so far; at most 16 * rowCount
  for (uint32_t i = 0; i < rowCount; i++) {
    uint32_t remaining = layout.len - pos;
    if (remaining < 4) {
      return "partial row";
    }
    uint32_t nfields = word(pos);
    if (nfields > 16) {
      return "row has more than 16 fields";
    }
    uint32_t rest = 4 * (2 * nfields + 1);
    if (remaining - 4 < rest) {
      return "partial row";
    }
    for (uint32_t j = 0; j < nfields; j++) {
      uint32_t entry = word(pos + 4 + 4 * j);
      if (!LayoutEntryIsOpaque(entry)) {
        if (entry >= atomCount) {
          return "atom id out of range";
        }
        continue;
      }
      uint32_t k = entry & ~kLayoutOpaque;
      if (k > opaqueSeen) {
        return "opaque index out of order";
      }
      opaqueSeen += k == opaqueSeen;
      for (uint32_t e = 0; e < j; e++) {
        if (word(pos + 4 + 4 * e) == entry) {
          return "opaque entry twice in a row";
        }
      }
      if (word(pos + 4 * (nfields + 2 + j)) != 0) {
        return "opaque entry has a claim";
      }
    }
    index.p[i] = pos;
    pos += 4 + rest;
  }
  if (pos != layout.len) {
    return "trailing bytes";
  }
  if (uint64_t(8) * rowCount != cells.len) {
    return "cells length does not match the row count";
  }
  if (cells.base % 8 != 0) {
    return "cells not aligned";
  }

  // Sorted by fields, a row's extensions follow it directly (a prefix sorts
  // before its extensions). The stack holds the open prefixes of the current
  // row; a popped row's longest extension passes to the new top, so each row
  // is pushed and popped once even when many rows are identical.
  uint32_t* order = index.p;
  std::sort(order, order + rowCount, [&](uint32_t a, uint32_t b) {
    onCompare();
    uint32_t fa[16], fb[16];
    uint32_t na = fieldsOf(a, fa);
    uint32_t nb = fieldsOf(b, fb);
    return std::lexicographical_compare(fa, fa + na, fb, fb + nb);
  });
  uint32_t* stackOff = index.p + rowCount;
  uint32_t* stackMax = index.p + 2 * size_t(rowCount);
  uint32_t depth = 0;
  auto popBoundOk = [&]() {
    depth--;
    uint32_t off = stackOff[depth];
    uint32_t max = stackMax[depth];
    if (depth) {
      stackMax[depth - 1] = std::max(stackMax[depth - 1], max);
    }
    return word(off + 4 + 4 * word(off)) == 16 + 8 * max;
  };
  for (uint32_t i = 0; i < rowCount; i++) {
    uint32_t cur[16];
    uint32_t ncur = fieldsOf(order[i], cur);
    while (depth) {
      onCompare();
      uint32_t top[16];
      uint32_t ntop = fieldsOf(stackOff[depth - 1], top);
      if (LayoutRowIsPrefix(top, ntop, cur, ncur)) {
        break;
      }
      if (!popBoundOk()) {
        return "wrong bound";
      }
    }
    stackOff[depth] = order[i];
    stackMax[depth] = ncur;
    depth++;
  }
  while (depth) {
    if (!popBoundOk()) {
      return "wrong bound";
    }
  }

  out->adopt(NightLayoutParseKey(), copy.p, layout.len / 4);
  copy.p = nullptr;
  return nullptr;
}

// Pure; the last step of NightAcceptLayout. The two writes H controls, the
// cells first, then the string-literal destination: each must end at or
// below 2^32 (install forms its addresses in 32 bits, so a range that
// crosses it would be checked as one interval and written as another), and
// overlap none of the five input tables, extraProtected and the block (its
// layout words and its atom copy). An empty range is no write.
inline const char* NightCheckWrites(const NightEnvDesc& env,
                                    NightRange extraProtected, NightRange cells,
                                    NightRange extraWrite, NightRange block,
                                    NightRange blockAtoms) {
  const NightRange tables[] = {
      {env.atomPtr, env.atomLen},   {env.gbindPtr, env.gbindLen},
      {env.layoutPtr, env.layoutLen}, {env.fusePtr, env.fuseLen},
      {env.regexPtr, env.regexLen}};
  auto check = [&](NightRange w, const char* wraps, const char* table,
                   const char* desc, const char* blk) -> const char* {
    if (!w.len) {
      return nullptr;
    }
    if (w.end() > (uint64_t(1) << 32)) {
      return wraps;
    }
    for (NightRange t : tables) {
      if (NightRangesOverlap(w, t)) {
        return table;
      }
    }
    if (NightRangesOverlap(w, extraProtected)) {
      return desc;
    }
    return NightRangesOverlap(w, block) || NightRangesOverlap(w, blockAtoms)
               ? blk
               : nullptr;
  };
  if (const char* why = check(cells, "cells range wraps",
                              "cells overlap an input table",
                              "cells overlap the descriptor",
                              "cells overlap the layout block")) {
    return why;
  }
  return check(extraWrite, "string-literal range wraps",
               "string-literal destination overlaps an input table",
               "string-literal destination overlaps the descriptor",
               "string-literal destination overlaps the layout block");
}

// The one pre-install sequence, for both entry paths: the input ranges, the
// atom copy and its count, the parse, then the writes. extraProtected: a
// further range no write may touch (in-process: the descriptor). extraWrite:
// the string-literal destination, when there is one. Pure: writes nothing but
// *out, which it resets first and marks accepted only when every check
// passed.
inline const char* NightAcceptLayout(const NightEnvDesc& env, uint64_t memBytes,
                                     NightRange extraProtected,
                                     NightRange extraWrite,
                                     NightLayoutBlock* out) {
  *out = NightLayoutBlock();
  NightRange layout{env.layoutPtr, env.layoutLen};
  if (!NightInputRangeOk(layout, memBytes)) {
    return "layout input out of range";
  }
  if (!NightInputRangeOk({env.atomPtr, env.atomLen}, memBytes)) {
    return "atom input out of range";
  }
  // The atom input is copied before anything else is allocated, for the
  // reason the parser copies the layout: the range is only known to be inside
  // linear memory, not owned (memmove: it may overlap the new buffer). The
  // count and install read only the copy.
  struct Owned {
    uint8_t* p;
    ~Owned() { free(p); }
  } atoms{nullptr};
  if (env.atomLen) {
    atoms.p = static_cast<uint8_t*>(malloc(env.atomLen));
    if (!atoms.p) {
      return "out of memory";
    }
    memmove(atoms.p, LinMem<const uint8_t>(env.atomPtr), env.atomLen);
  }
  uint32_t atomCount =
      NightCountAtoms(uint32_t(uintptr_t(atoms.p)), env.atomLen);
  NightRange cells{env.layoutCellsPtr, env.layoutCellsLen};
  if (const char* why = NightParseLayoutTable(layout, cells, atomCount, out)) {
    return why;
  }
  out->setAtoms(atoms.p, env.atomLen, atomCount);
  atoms.p = nullptr;
  // Install writes no cell when layoutCellsPtr is 0.
  if (const char* why = NightCheckWrites(
          env, extraProtected, env.layoutCellsPtr ? cells : NightRange{},
          extraWrite, out->range(), out->atoms())) {
    *out = NightLayoutBlock();
    return why;
  }
  out->setAccepted();
  return nullptr;
}

// The in-process pre-mount work on the env_desc buffer (see NightEnv.h for
// its wire), in this order: the header checks; the raw layout and atom
// offsets and lengths against the buffer, before rebasing; the region words
// into *env; NightAcceptLayout, with the buffer as a range no write may
// touch and the string-literal destination as a second write; the
// string-literal extent; the copy, last. nullptr = ok; on a failure *table
// holds no accepted block.
inline const char* NightInprocPrepare(const uint8_t* desc, uint32_t descLen,
                                      uint64_t memBytes, NightEnvDesc* env,
                                      NightLayoutBlock* table) {
  auto word = [&](uint32_t i) {
    uint32_t w;
    memcpy(&w, desc + 4 * i, sizeof(w));
    return w;
  };
  *table = NightLayoutBlock();
  if (descLen < NightEnvDescHeaderWords * sizeof(uint32_t)) {
    return "environment descriptor too short";
  }
  if (word(0) != NightAotAbiVersion || word(1) != NightEnvRegionCount) {
    fprintf(stderr,
            "night: inprocess: environment descriptor is ABI v%u with %u "
            "regions, engine expects v%u with %u\n",
            word(0), word(1), NightAotAbiVersion, NightEnvRegionCount);
    return "environment descriptor ABI mismatch";
  }
  if (descLen <
      (NightEnvDescHeaderWords + NightEnvRegionCount) * sizeof(uint32_t)) {
    return "environment descriptor truncated";
  }
  auto inside = [&](NightEnvRegion ptr, NightEnvRegion len) {
    uint32_t off = word(NightEnvDescHeaderWords + uint32_t(ptr));
    uint32_t n = word(NightEnvDescHeaderWords + uint32_t(len));
    return off <= descLen && n <= descLen - off;
  };
  if (!inside(NightEnvRegion::layoutPtr, NightEnvRegion::layoutLen)) {
    return "layout table outside the descriptor";
  }
  if (!inside(NightEnvRegion::atomPtr, NightEnvRegion::atomLen)) {
    return "atom table outside the descriptor";
  }
  uint32_t descBase = static_cast<uint32_t>(reinterpret_cast<uintptr_t>(desc));
#define NIGHT_INPROC_REGION_WORD(name, kind)                                 \
  env->name = NightEnvRegionValue(                                           \
      NightEnvRegionKind::kind,                                              \
      word(NightEnvDescHeaderWords + uint32_t(NightEnvRegion::name)), descBase);
  NIGHT_ENV_REGIONS(NIGHT_INPROC_REGION_WORD)
#undef NIGHT_INPROC_REGION_WORD

  // String-literal payload: copied into its reserved region before any
  // compiled code runs (bodies read literals at absolute addresses), and
  // only after every check. No copy happens unless both words are nonzero.
  uint32_t strlitOff = word(2);
  uint32_t strlitLen = word(3);
  uint32_t strlitAddr = word(4);
  NightRange strlit = strlitAddr && strlitLen
                          ? NightRange{strlitAddr, strlitLen}
                          : NightRange{};
  if (const char* why = NightAcceptLayout(*env, memBytes, {descBase, descLen},
                                          strlit, table)) {
    return why;
  }
  if (strlit.len) {
    if (strlitOff > descLen || strlitLen > descLen - strlitOff) {
      *table = NightLayoutBlock();  // accepted above; a failure leaves none
      return "environment descriptor string table truncated";
    }
    memcpy(LinMem<void>(strlitAddr), desc + strlitOff, strlitLen);
  }
  return nullptr;
}

// Wasm pages to bytes, widened before the multiply: 65,536 pages is 2^32.
constexpr uint64_t NightPagesToBytes(uint32_t pages) {
  return uint64_t(pages) * 65536;
}

// The current size of linear memory, the memBytes both entry paths pass.
inline uint64_t NightLinearMemoryBytes() {
  return NightPagesToBytes(uint32_t(__builtin_wasm_memory_size(0)));
}

}  // namespace js::night

#endif  // night_runtime_NightLayoutTable_h
