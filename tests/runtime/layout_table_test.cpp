/* -*- Mode: C++; tab-width: 2; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// Unit tests of runtime/NightLayoutTable.h, built for wasm32-wasi like the
// runtime (a 32-bit size_t is what some of these cases are about) and run
// under wasm-jit-runner by scripts/test-layout-table.py. Every buffer a case
// hands to the code is fully backed by the test's own memory; "past the end
// of memory" is an injected memBytes.
//
// Usage: night-layout-test [case-name]. With a name, only that case runs.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <algorithm>
#include <string>
#include <utility>
#include <vector>

#include "runtime/NightLayoutTable.h"
#include "runtime/NightRegionShape.h"
#include "runtime/NightSiteRows.h"

using namespace js::night;

namespace {

bool gCaseFailed = false;
const char* gCaseName = "";

void Fail(const char* what, int line) {
  if (!gCaseFailed) {
    printf("FAIL %s: %s (line %d)\n", gCaseName, what, line);
  }
  gCaseFailed = true;
}

#define CHECK(cond)          \
  do {                       \
    if (!(cond)) {           \
      Fail(#cond, __LINE__); \
    }                        \
  } while (0)

constexpr uint64_t k4GiB = uint64_t(1) << 32;

uint32_t Addr(const void* p) { return uint32_t(uintptr_t(p)); }

// A little-endian byte buffer built word by word.
struct Bytes {
  std::vector<uint8_t> b;
  Bytes& u32(uint32_t v) {
    uint8_t w[4];
    memcpy(w, &v, 4);
    b.insert(b.end(), w, w + 4);
    return *this;
  }
  Bytes& u16(uint16_t v) {
    uint8_t w[2];
    memcpy(w, &v, 2);
    b.insert(b.end(), w, w + 2);
    return *this;
  }
  Bytes& atom(const char* s) {
    u32(uint32_t(strlen(s)));
    for (const char* c = s; *c; c++) {
      u16(uint16_t(*c));
    }
    return *this;
  }
  uint32_t base() const { return Addr(b.data()); }
  uint32_t len() const { return uint32_t(b.size()); }
};

// --- input ranges ------------------------------------------------------------

void range_end_at_4GiB_rejected() {
  CHECK(!NightInputRangeOk({0xFFFF'FFFC, 4}, k4GiB));
}
void range_below_4GiB_accepted() {
  CHECK(NightInputRangeOk({0xFFFF'FFF8, 4}, k4GiB));
}
void range_len_over_ptrdiff_rejected() {
  CHECK(!NightInputRangeOk({0x10000, 0x8000'0000}, k4GiB));
}
void range_len_ptrdiff_max_accepted() {
  CHECK(NightInputRangeOk({0x10000, 0x7FFF'FFFF}, k4GiB));
}
void range_end_at_memory_accepted() {
  CHECK(NightInputRangeOk({0x10000, 0x10000}, 0x20000));
}
void range_past_memory_rejected() {
  CHECK(!NightInputRangeOk({0x10000, 0x10001}, 0x20000));
}
void range_empty_accepted() { CHECK(NightInputRangeOk({0x10000, 0}, 0x20000)); }

// --- pages -------------------------------------------------------------------

void pages_65536_is_4GiB() {
  CHECK(NightPagesToBytes(65536) == uint64_t(0x1'0000'0000));
}
void pages_one() { CHECK(NightPagesToBytes(1) == 65536); }

// --- overlap -----------------------------------------------------------------

void overlap_adjacent() {
  CHECK(!NightRangesOverlap({100, 10}, {110, 10}));
  CHECK(!NightRangesOverlap({110, 10}, {100, 10}));
}
void overlap_one_byte() {
  CHECK(NightRangesOverlap({100, 10}, {109, 10}));
  CHECK(NightRangesOverlap({109, 10}, {100, 10}));
}
void overlap_containment() {
  CHECK(NightRangesOverlap({100, 100}, {120, 4}));
  CHECK(NightRangesOverlap({120, 4}, {100, 100}));
}
void overlap_empty_inside() {
  CHECK(!NightRangesOverlap({100, 100}, {120, 0}));
  CHECK(!NightRangesOverlap({120, 0}, {100, 100}));
}
void overlap_end_at_4GiB_vs_zero() {
  CHECK(!NightRangesOverlap({0xFFFF'FFF0, 16}, {0, 16}));
  CHECK(!NightRangesOverlap({0, 16}, {0xFFFF'FFF0, 16}));
}

// --- prefix ------------------------------------------------------------------

void prefix_equal_rows() {
  const uint32_t a[] = {1, 2, 3};
  const uint32_t b[] = {1, 2, 3};
  CHECK(LayoutRowIsPrefix(a, 3, b, 3));
  CHECK(LayoutRowIsPrefix(b, 3, a, 3));
}
void prefix_empty_row() {
  const uint32_t b[] = {7, 8};
  CHECK(LayoutRowIsPrefix(nullptr, 0, b, 2));
  CHECK(LayoutRowIsPrefix(nullptr, 0, nullptr, 0));
}
void prefix_shorter() {
  const uint32_t a[] = {1, 2};
  const uint32_t b[] = {1, 2, 3};
  CHECK(LayoutRowIsPrefix(a, 2, b, 3));
}
void prefix_same_length_differs() {
  const uint32_t a[] = {1, 2, 3};
  const uint32_t b[] = {1, 2, 4};
  CHECK(!LayoutRowIsPrefix(a, 3, b, 3));
}
void prefix_shorter_differs() {
  const uint32_t a[] = {9, 2};
  const uint32_t b[] = {1, 2, 3};
  CHECK(!LayoutRowIsPrefix(a, 2, b, 3));
}
void prefix_longer_a() {
  const uint32_t a[] = {1, 2, 3};
  const uint32_t b[] = {1, 2};
  CHECK(!LayoutRowIsPrefix(a, 3, b, 2));
}

// --- atoms -------------------------------------------------------------------

void atoms_three_good() {
  Bytes t;
  t.u32(3).atom("a").atom("bc").atom("def");
  std::vector<std::vector<char>> seen;
  uint32_t n = NightWalkAtoms(t.base(), t.len(),
                              [&](const uint8_t* chars, uint32_t clen) {
                                std::vector<char> s;
                                for (uint32_t i = 0; i < clen; i++) {
                                  uint16_t c;
                                  memcpy(&c, chars + 2 * i, 2);
                                  s.push_back(char(c));
                                }
                                seen.push_back(s);
                              });
  CHECK(n == 3);
  CHECK(seen.size() == 3);
  if (seen.size() == 3) {
    CHECK(std::string(seen[0].begin(), seen[0].end()) == "a");
    CHECK(std::string(seen[1].begin(), seen[1].end()) == "bc");
    CHECK(std::string(seen[2].begin(), seen[2].end()) == "def");
  }
  CHECK(NightCountAtoms(t.base(), t.len()) == 3);
}
void atoms_third_cut() {
  Bytes t;
  t.u32(3).atom("a").atom("bc").atom("def");
  t.b.pop_back();  // the third atom's last char is cut
  CHECK(NightCountAtoms(t.base(), t.len()) == 2);
}
void atoms_short_header() {
  Bytes t;
  t.u32(3);
  CHECK(NightCountAtoms(t.base(), 3) == 0);
  CHECK(NightCountAtoms(t.base(), 0) == 0);
}
void atoms_oversized_length() {
  // The second atom's length word claims 0x8000'0001 chars with 8 bytes
  // after it: it does not decode, so the count stops before it.
  Bytes t;
  t.u32(2).atom("x").u32(0x8000'0001).u32(0).u32(0);
  CHECK(NightCountAtoms(t.base(), t.len()) == 1);
}

// --- the layout table parser ---------------------------------------------------

constexpr uint32_t kFlags = 2 | 0x100;

// A layout row as serialize_layout_table writes it, before its bound.
struct Row {
  std::vector<uint32_t> fields;
  int64_t bound = -1;  // -1: the correct bound, computed by Table::bytes
};

// 16 + 8 * the longest row that `r` is a prefix of (itself included), by the
// direct scan the producer uses (compiler/src/wasm/mod.rs).
uint32_t BruteBound(const std::vector<Row>& rows, const Row& r) {
  size_t max = r.fields.size();
  for (const Row& e : rows) {
    if (e.fields.size() >= r.fields.size() &&
        std::equal(r.fields.begin(), r.fields.end(), e.fields.begin())) {
      max = std::max(max, e.fields.size());
    }
  }
  return 16 + 8 * uint32_t(max);
}

struct Table {
  std::vector<Row> rows;
  // Serialized exactly as serialize_layout_table does: flags, row count,
  // then per row nfields, the atom ids, the bound, one claim per field.
  // `brute` false: every row's bound is given.
  Bytes bytes(bool brute = true) const {
    Bytes t;
    t.u32(kFlags).u32(uint32_t(rows.size()));
    for (const Row& r : rows) {
      t.u32(uint32_t(r.fields.size()));
      for (uint32_t f : r.fields) {
        t.u32(f);
      }
      t.u32(r.bound >= 0 ? uint32_t(r.bound) : brute ? BruteBound(rows, r) : 0);
      for (size_t i = 0; i < r.fields.size(); i++) {
        // Claims: arbitrary and not checked, but 0 on an opaque entry.
        t.u32(LayoutEntryIsOpaque(r.fields[i]) ? 0 : uint32_t(0x10 + i));
      }
    }
    return t;
  }
};

constexpr uint32_t kAtoms = 0x10000;
// An 8-aligned cells base; the parser never dereferences it.
constexpr uint32_t kCells = 0x1000;

NightRange Cells(size_t rows) { return {kCells, uint32_t(8 * rows)}; }

const char* Parse(const Bytes& t, size_t rows, NightLayoutBlock* out,
                  uint32_t atomCount = kAtoms) {
  return NightParseLayoutTable({t.base(), t.len()}, Cells(rows), atomCount, out);
}

void ExpectReason(const char* got, const char* want, int line) {
  if (got && strcmp(got, want) == 0) {
    return;
  }
  if (!gCaseFailed) {
    if (got) {
      printf("FAIL %s: expected \"%s\", got \"%s\" (line %d)\n", gCaseName, want,
             got, line);
    } else {
      printf("FAIL %s: expected \"%s\", got accepted (line %d)\n", gCaseName,
             want, line);
    }
  }
  gCaseFailed = true;
}
#define EXPECT_REASON(got, want) ExpectReason((got), (want), __LINE__)
#define EXPECT_ACCEPTED(got) CHECK((got) == nullptr)

Table Clump() {
  // a=1 b=2 c=3 x=4 d=5: bounds 40, 40, 40, 32, 24.
  return Table{{{{1}}, {{1, 2}}, {{1, 2, 3}}, {{1, 4}}, {{5}}}};
}

// The block holds exactly the input words, and the cursor yields the rows.
// `claims` false: skip the claim words (and so the whole-block compare).
void CheckBlockMatches(const NightLayoutBlock& b, const Bytes& t,
                       const Table& tab, bool claims = true) {
  CHECK(b.range().len == t.len());
  CHECK(b.range().base != 0);
  if (claims && b.range().len == t.len() && b.range().base) {
    CHECK(memcmp(LinMem<const uint8_t>(b.range().base), t.b.data(), t.len()) ==
          0);
  }
  CHECK(b.flags() == kFlags);
  CHECK(b.rowCount() == tab.rows.size());
  CHECK(!b.accepted());
  NightLayoutBlock::Cursor c = b.cursor();
  for (const Row& r : tab.rows) {
    NightLayoutBlock::Row got = c.next();
    CHECK(got.nfields == r.fields.size());
    if (got.nfields != r.fields.size()) {
      return;
    }
    for (size_t i = 0; i < r.fields.size(); i++) {
      CHECK(got.fields[i] == r.fields[i]);
      CHECK(!claims || got.claims[i] == 0x10 + i);
    }
    CHECK(got.bound == BruteBound(tab.rows, r));
  }
}

void parse_accepts_empty_table() {
  Table tab;
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 0, &b));
  CheckBlockMatches(b, t, tab);
}
void parse_accepts_clump() {
  Table tab = Clump();
  Bytes t = tab.bytes();
  CHECK(BruteBound(tab.rows, tab.rows[0]) == 40);
  CHECK(BruteBound(tab.rows, tab.rows[3]) == 32);
  CHECK(BruteBound(tab.rows, tab.rows[4]) == 24);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 5, &b));
  CheckBlockMatches(b, t, tab);
}
void parse_accepts_identical_rows() {
  Table tab{{{{7, 8}}, {{7, 8}}}};
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 2, &b));
  CheckBlockMatches(b, t, tab);
}
void parse_accepts_16_fields() {
  Row r;
  for (uint32_t i = 0; i < 16; i++) {
    r.fields.push_back(i);
  }
  Table tab{{r}};
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 1, &b));
  CheckBlockMatches(b, t, tab);
}
void parse_accepts_more_rows_than_early_keys() {
  // EARLY_KEY_MAX is 0x0FFF (compiler/src/wasm/mir/abi.rs): 0x1001 rows.
  Table tab;
  for (uint32_t i = 0; i < 0x1001; i++) {
    tab.rows.push_back(Row{{i}, 24});
  }
  Bytes t = tab.bytes(false);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 0x1001, &b));
  CHECK(b.rowCount() == 0x1001);
  CHECK(b.range().len == t.len());
}
void parse_accepts_odd_address() {
  Table tab = Clump();
  Bytes t = tab.bytes();
  Bytes odd;
  odd.b.push_back(0xEE);
  odd.b.insert(odd.b.end(), t.b.begin(), t.b.end());
  CHECK((odd.base() + 1) % 2 == 1);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(NightParseLayoutTable({odd.base() + 1, t.len()}, Cells(5),
                                        kAtoms, &b));
  CheckBlockMatches(b, t, tab);
}

void parse_rejects_no_header() {
  Bytes t = Table{}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(NightParseLayoutTable({t.base(), 7}, Cells(0), kAtoms, &b),
                "layout table has no header");
  EXPECT_REASON(NightParseLayoutTable({t.base(), 0}, Cells(0), kAtoms, &b),
                "layout table has no header");
}
void parse_rejects_partial_before_nfields() {
  Bytes t;
  t.u32(kFlags).u32(1);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "partial row");
}
void parse_rejects_partial_in_fields() {
  Bytes t = Table{{{{1, 2, 3}}}}.bytes();
  t.b.resize(8 + 4 + 8);  // nfields and two of the three atom ids
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "partial row");
}
void parse_rejects_partial_before_bound() {
  Bytes t = Table{{{{1, 2, 3}}}}.bytes();
  t.b.resize(8 + 4 + 12);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "partial row");
}
void parse_rejects_partial_in_claims() {
  Bytes t = Table{{{{1, 2, 3}}}}.bytes();
  t.b.resize(t.b.size() - 4);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "partial row");
}
void parse_rejects_trailing_bytes() {
  Bytes t = Clump().bytes();
  t.u32(0);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 5, &b), "trailing bytes");
}
// A layout input in heap memory that is free when the parser runs. The
// snapshot path checks only that the range is inside linear memory, so it can
// name a chunk the parser's own allocations then reuse. Here the input lies
// 24 bytes into a freed 4000-byte chunk (past any allocator bookkeeping) and
// the parser's 40-byte allocation is carved from the chunk's start, so the
// two overlap. The rows are not prefixes of each other, so whatever the
// parser stores there lands on the flags word, which it never reads; a parser
// that reads its input after its own allocations hands back a block that is
// not the table it checked. The allocator's own bookkeeping for the parser's
// allocations may land on claim words (never checked, so any value is a
// valid table), so those are not compared.
//
// Like a snapshot, the case names the memory by its linear-memory address,
// taken while the chunk is live, and after the free reaches it only through
// that integer (LinMem and memcpy), as production does: no C++ pointer to the
// freed object is used. On wasm32 every address below the memory size is
// backed, and this file is built with the runtime's flags (CMakeLists.txt,
// night_engine_target). The precondition shows the reuse happens.
uint32_t volatile gSink;  // keeps the compiler from eliding the allocations
void parse_input_in_reused_heap() {
  Table tab{{{{1}}, {{2}}, {{3}}}};
  Bytes t = tab.bytes();
  void* chunk = malloc(4000);
  void* guard = malloc(16);  // keeps the chunk from merging with the top
  uint32_t chunkAddr = Addr(chunk);
  gSink = chunkAddr;
  gSink = Addr(guard);
  free(chunk);
  void* probe = malloc(40);
  gSink = Addr(probe);
  CHECK(Addr(probe) == chunkAddr);
  free(probe);
  uint32_t in = chunkAddr + 24;
  memcpy(LinMem<void>(in), t.b.data(), t.len());
  if (!gCaseFailed) {
    NightLayoutBlock b;
    EXPECT_ACCEPTED(NightParseLayoutTable({in, t.len()}, Cells(3), kAtoms, &b));
    CheckBlockMatches(b, t, tab, /* claims = */ false);
  }
  free(guard);
}

// A fully backed 17-field row: valid atom ids, the consistent bound
// (16 + 8 * 17) and a matching cells length. Only the field limit rejects it.
void parse_rejects_17_fields_backed() {
  Row r;
  for (uint32_t i = 0; i < 17; i++) {
    r.fields.push_back(i);
  }
  Table tab{{r}};
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "row has more than 16 fields");
}
void parse_rejects_17_fields_no_payload() {
  Bytes t;
  t.u32(kFlags).u32(1).u32(17);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "row has more than 16 fields");
}
void parse_rejects_huge_nfields() {
  // 4 * (2 * 0x2000'0000 + 1) wraps to 4 on wasm32.
  Bytes t;
  t.u32(kFlags).u32(1).u32(0x2000'0000).u32(0);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "row has more than 16 fields");
}
void parse_rejects_atom_id_at_count() {
  Bytes t = Table{{{{1, 9}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b, 9), "atom id out of range");
}
void parse_rejects_row_count_limit() {
  Bytes t;
  t.u32(kFlags).u32(0x7FFF);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 0x7FFF, &b), "row count out of range");
}
void parse_rejects_cells_len_mismatch() {
  Bytes t = Clump().bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 4, &b), "cells length does not match the row count");
  EXPECT_REASON(Parse(t, 6, &b), "cells length does not match the row count");
}
void parse_rejects_cells_unaligned() {
  Bytes t = Clump().bytes();
  NightLayoutBlock b;
  EXPECT_REASON(NightParseLayoutTable({t.base(), t.len()}, {kCells + 4, 40},
                                      kAtoms, &b),
                "cells not aligned");
}
void parse_rejects_bound_too_small() {
  Table tab = Clump();
  tab.rows[0].bound = 32;  // [a] ignores [a,b,c]
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 5, &b), "wrong bound");
}
void parse_rejects_bound_too_large() {
  Table tab = Clump();
  tab.rows[4].bound = 32;  // [d] has no extension
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 5, &b), "wrong bound");
}
void parse_rejects_bound_ignores_far_extension() {
  // Row 0 is [50]; its only extension [50,51,52,53] is the last row, with
  // 200 unrelated rows between them in table order.
  Table tab;
  tab.rows.push_back(Row{{50}, 24});
  for (uint32_t i = 0; i < 200; i++) {
    tab.rows.push_back(Row{{1000 + i}, 24});
  }
  tab.rows.push_back(Row{{50, 51, 52, 53}, 48});
  Bytes t = tab.bytes(false);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, tab.rows.size(), &b), "wrong bound");
  tab.rows[0].bound = 48;
  Bytes good = tab.bytes(false);
  EXPECT_ACCEPTED(Parse(good, tab.rows.size(), &b));
}
void parse_rejects_order_row_before_trailing() {
  Bytes t;
  t.u32(kFlags).u32(1).u32(17);
  for (uint32_t i = 0; i < 2 * 17 + 1; i++) {
    t.u32(0);
  }
  t.u32(0);  // trailing
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "row has more than 16 fields");
}
void parse_rejects_order_atom_before_cells() {
  Bytes t = Table{{{{1, 9}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 2, &b, 9), "atom id out of range");
}

// --- opaque entries ------------------------------------------------------------

constexpr uint32_t kP = kLayoutOpaque;      // the first private name
constexpr uint32_t kQ = kLayoutOpaque | 1;  // the second

void opaque_entry_predicates() {
  CHECK(LayoutEntryIsOpaque(kP));
  CHECK(LayoutEntryIsOpaque(0xFFFF'FFFF));
  CHECK(!LayoutEntryIsOpaque(0));
  CHECK(!LayoutEntryIsOpaque(0x7FFF'FFFF));
  const uint32_t row[] = {1, kP, 2};
  CHECK(LayoutRowPrefixIsNamed(row, 0));
  CHECK(LayoutRowPrefixIsNamed(row, 1));
  CHECK(!LayoutRowPrefixIsNamed(row, 2));
  CHECK(!LayoutRowPrefixIsNamed(row, 3));
  CHECK(LayoutRowPrefixIsNamed(row + 2, 1));
}
void parse_accepts_opaque_rows() {
  // [P], [P,a], [Q,b,c], [a,Q]: bounds 32, 32, 40, 32, with no atom at all
  // for P and Q (atomCount 3).
  Table tab{{{{kP}}, {{kP, 0}}, {{kQ, 1, 2}}, {{0, kQ}}}};
  Bytes t = tab.bytes();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 4, &b, 3));
  CheckBlockMatches(b, t, tab, false);
}
void parse_rejects_opaque_gap() {
  Bytes t = Table{{{{kP}}, {{kLayoutOpaque | 2}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 2, &b), "opaque index out of order");
  // A repeated P does not count as a new index: [P], [P], [P|2] still
  // skips index 1.
  Bytes repeat = Table{{{{kP}}, {{kP}}, {{kLayoutOpaque | 2}}}}.bytes();
  EXPECT_REASON(Parse(repeat, 3, &b), "opaque index out of order");
  Bytes first = Table{{{{kQ}}}}.bytes();
  EXPECT_REASON(Parse(first, 1, &b), "opaque index out of order");
}
void parse_rejects_opaque_huge() {
  Bytes t = Table{{{{0xFFFF'FFFF}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque index out of order");
}
void parse_rejects_opaque_twice_in_row() {
  Bytes t = Table{{{{kP, 1, kP}}}}.bytes();
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque entry twice in a row");
  // Two rows may share one; one row may hold two different ones.
  Bytes ok = Table{{{{kP, kQ}}, {{kP}}}}.bytes();
  EXPECT_ACCEPTED(Parse(ok, 2, &b));
}
void parse_rejects_opaque_claim() {
  // [a, P]: nfields, a, P, bound, claim(a), claim(P).
  Bytes t;
  t.u32(kFlags).u32(1).u32(2).u32(1).u32(kP).u32(32).u32(7).u32(1);
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 1, &b), "opaque entry has a claim");
  Bytes ok;
  ok.u32(kFlags).u32(1).u32(2).u32(1).u32(kP).u32(32).u32(7).u32(0);
  EXPECT_ACCEPTED(Parse(ok, 1, &b));
}
void parse_opaque_is_not_an_atom_id() {
  // An opaque entry is never compared with atomCount, and a named entry
  // still is: with no atoms at all, [P] is accepted and [P,0] is not.
  NightLayoutBlock b;
  Bytes ok = Table{{{{kP}}}}.bytes();
  EXPECT_ACCEPTED(Parse(ok, 1, &b, 0));
  Bytes t = Table{{{{kP, 0}}}}.bytes();
  EXPECT_REASON(Parse(t, 1, &b, 0), "atom id out of range");
}

// --- what the readers decide, on synthetic installed rows ------------------------

// A class word under construction with early key `k` (0: keyless).
constexpr uint32_t CtorWord(uint32_t k) { return 0x8000'0000 | (k << 18); }

// Installed rows 0..3: [a, b], [P, a], [a, P, b], []. Built in each case, not
// at start-up: parse_input_in_reused_heap needs the heap it starts with.
std::vector<std::vector<uint32_t>> Installed() {
  return {{0, 1}, {kP, 0}, {0, kP, 1}, {}};
}

void prefill_row_named_requests() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // The row of the word's early key, when it has n entries.
  CHECK(NightPrefillRow(rows, CtorWord(1), 2) == &rows[0]);
  CHECK(NightPrefillRow(rows, CtorWord(1), 0) == &rows[0]);
  CHECK(NightPrefillRow(rows, CtorWord(4), 0) == &rows[3]);
  // RANGES (bit 30) is not part of the key.
  CHECK(NightPrefillRow(rows, CtorWord(1) | 0x4000'0000, 2) == &rows[0]);
  // More fields than the row; keyless; no such row; not under construction.
  CHECK(NightPrefillRow(rows, CtorWord(1), 3) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(0), 1) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(5), 0) == nullptr);
  CHECK(NightPrefillRow(rows, 1 | (1u << 18), 1) == nullptr);
}
void prefill_row_refuses_opaque() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // [P, a]: no named prefill at all (the empty one crosses nothing).
  CHECK(NightPrefillRow(rows, CtorWord(2), 0) == &rows[1]);
  CHECK(NightPrefillRow(rows, CtorWord(2), 1) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(2), 2) == nullptr);
  // [a, P, b]: the named prefix [a], and nothing that crosses P.
  CHECK(NightPrefillRow(rows, CtorWord(3), 1) == &rows[2]);
  CHECK(NightPrefillRow(rows, CtorWord(3), 2) == nullptr);
  CHECK(NightPrefillRow(rows, CtorWord(3), 3) == nullptr);
}
void stamp_allowed_named_rows() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  // A named row is not this predicate's to refuse, whatever the word:
  // keyless, another row's key, stamped.
  for (uint32_t w : {CtorWord(0), CtorWord(1), CtorWord(2), uint32_t(2)}) {
    CHECK(NightRowStampAllowed(rows, 0, w));
    CHECK(NightRowStampAllowed(rows, 3, w));
    // An id with no installed row is not this function's to refuse.
    CHECK(NightRowStampAllowed(rows, 4, w));
    CHECK(NightRowStampAllowed({}, 0, w));
  }
}
void stamp_opaque_row_own_key_only() {
  const std::vector<std::vector<uint32_t>> rows = Installed();
  const uint32_t kSlots = 0x0002'0000, kRanges = 0x4000'0000;
  // D9. Rows 1 ([P, a]) and 2 ([a, P, b]): an opaque entry first or not.
  // The word constructing with the row's own early key, whatever its
  // validity bits and its set of fields.
  CHECK(NightRowStampAllowed(rows, 1, CtorWord(2)));
  CHECK(NightRowStampAllowed(rows, 1, CtorWord(2) | kSlots | kRanges | 3));
  CHECK(NightRowStampAllowed(rows, 2, CtorWord(3)));
  // Keyless.
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(0)));
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(0) | kSlots));
  // Another row's key: a prefix's ([a, b] is not one, [a] would be; the
  // predicate does not look), and the neighbour's.
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(1)));
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(3)));
  CHECK(!NightRowStampAllowed(rows, 2, CtorWord(2)));
  // A stamped word: of a prefix row, of the row itself, and one whose
  // key-field bits spell the own key without the sentinel.
  CHECK(!NightRowStampAllowed(rows, 2, 1 | kSlots));
  CHECK(!NightRowStampAllowed(rows, 1, 2 | kSlots));
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(2) & 0x7FFF'FFFF));
  // The key is twelve bits: RANGES (bit 30) above it is not part of it.
  CHECK(!NightRowStampAllowed(rows, 1, CtorWord(0) | kRanges));
}
void stamp_opaque_row_unrepresentable_key() {
  // A row whose id has no early key (D10: id + 1 does not fit twelve bits):
  // no word may take it, and a key equal to id + 1 modulo the field does not.
  std::vector<std::vector<uint32_t>> rows(0x1002, std::vector<uint32_t>{0});
  rows[0x0FFF] = {kLayoutOpaque | 0, 0};
  rows[0x1001] = {kLayoutOpaque | 0, 0};
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, CtorWord(0)));
  CHECK(!NightRowStampAllowed(rows, 0x0FFF, CtorWord(0xFFF)));
  CHECK(!NightRowStampAllowed(rows, 0x1001, CtorWord(2)));
  // The named row beside them is not refused.
  CHECK(NightRowStampAllowed(rows, 0x1000, CtorWord(0)));
}

const uint32_t kWireNamedRows[] = {
#include "tests/fixtures/layout-wire/named-rows.inc"
};
template <size_t N>
Bytes Words(const uint32_t (&w)[N]) {
  Bytes t;
  for (uint32_t v : w) {
    t.u32(v);
  }
  return t;
}
void wire_named_rows_accepted() {
  Bytes t = Words(kWireNamedRows);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 8, &b, 6));
  CHECK(b.rowCount() == 8);
}

const uint32_t kWirePrivateRows[] = {
#include "tests/fixtures/layout-wire/private-rows.inc"
};
void wire_private_rows_accepted() {
  Bytes t = Words(kWirePrivateRows);
  NightLayoutBlock b;
  EXPECT_ACCEPTED(Parse(t, 4, &b, 3));
  CHECK(b.rowCount() == 4);
}
void wire_private_rows_collapsed_rejected() {
  // The same table with Q written as P (one value for every private name):
  // [P] is then a prefix of [P,b,c], and its bound is wrong.
  Bytes t;
  for (uint32_t v : kWirePrivateRows) {
    t.u32(v == kQ ? kP : v);
  }
  NightLayoutBlock b;
  EXPECT_REASON(Parse(t, 4, &b, 3), "wrong bound");
}

// LayoutKey::LIMIT - 1 rows of mixed lengths, 1,000 of them identical: the
// bound recomputation stays near R log R row comparisons (a quadratic scan
// needs about R^2 / 2, five hundred million).
void parse_work_bound() {
  constexpr uint32_t R = 0x7FFE;
  Table tab;
  for (uint32_t i = 0; i < 1000; i++) {
    tab.rows.push_back(Row{{1, 2, 3}, 40});
  }
  // Pairs [k] and [k, k+1], emitted extensions first and keys descending,
  // so table order is far from sorted order.
  uint32_t pairs = (R - 1000) / 2;
  for (uint32_t j = pairs; j-- > 0;) {
    uint32_t k = 10 + 2 * j;
    tab.rows.push_back(Row{{k, k + 1}, 32});
  }
  for (uint32_t j = 0; j < pairs; j++) {
    uint32_t k = 10 + 2 * j;
    tab.rows.push_back(Row{{k}, 32});
  }
  CHECK(tab.rows.size() == R);
  Bytes t = tab.bytes(false);
  NightLayoutBlock b;
  uint64_t compares = 0;
  const char* why = NightParseLayoutTable({t.base(), t.len()}, Cells(R), kAtoms,
                                          &b, [&] { compares++; });
  EXPECT_ACCEPTED(why);
  if (compares > uint64_t(64) * R) {
    printf("FAIL %s: %llu row comparisons for %u rows (limit %llu)\n",
           gCaseName, (unsigned long long)compares, R,
           (unsigned long long)(uint64_t(64) * R));
    gCaseFailed = true;
  }
}

// --- NightCheckWrites and NightAcceptLayout --------------------------------------

// Input tables placed in the test's own memory, 8-aligned, in placement order.
struct Arena {
  alignas(8) uint8_t buf[2048];
  uint32_t used = 0;
  NightRange put(const Bytes& t) {
    used = (used + 7) & ~7u;
    if (used + t.len() > sizeof(buf)) {
      printf("arena overflow\n");
      abort();
    }
    memcpy(buf + used, t.b.data(), t.len());
    NightRange r{Addr(buf + used), t.len()};
    used += t.len();
    return r;
  }
};

Bytes GoodAtoms() {
  Bytes t;
  t.u32(3).atom("a").atom("b").atom("c");
  return t;
}
// Rows [0, 1] and [2]: 2 rows, 16 bytes of cells.
Bytes GoodLayout() { return Table{{{{0, 1}}, {{2}}}}.bytes(); }
// A real two-binding global-binding table: count, then per binding the name
// (u32 length, u16 chars) and a u32 prediction.
Bytes TwoBindings() {
  Bytes t;
  t.u32(2).atom("alpha").u32(0).atom("beta").u32(0);
  return t;
}

uint32_t AlignUp8(uint32_t a) { return (a + 7) & ~7u; }

// One NightEnvDesc over an arena. The table placed last is the layout, or
// the atoms with atomsLast, so a memBytes at its end covers every input.
struct Fixture {
  Arena a;
  NightEnvDesc env;
  NightRange atoms, gbind, layout, cells;
  explicit Fixture(bool atomsLast = false, Bytes layoutBytes = GoodLayout(),
                   Bytes atomBytes = GoodAtoms()) {
    gbind = a.put(TwoBindings());
    Bytes fuse;
    fuse.u32(0).u32(0);
    Bytes regex;
    regex.u32(0).u32(0);
    NightRange f = a.put(fuse);
    NightRange r = a.put(regex);
    Bytes cellBytes;
    cellBytes.u32(0).u32(0).u32(0).u32(0);
    cells = a.put(cellBytes);
    if (atomsLast) {
      layout = a.put(layoutBytes);
      atoms = a.put(atomBytes);
    } else {
      atoms = a.put(atomBytes);
      layout = a.put(layoutBytes);
    }
    env.atomPtr = atoms.base;
    env.atomLen = atoms.len;
    env.gbindPtr = gbind.base;
    env.gbindLen = gbind.len;
    env.layoutPtr = layout.base;
    env.layoutLen = layout.len;
    env.fusePtr = f.base;
    env.fuseLen = f.len;
    env.regexPtr = r.base;
    env.regexLen = r.len;
    env.layoutCellsPtr = cells.base;
    env.layoutCellsLen = cells.len;
  }
  const char* accept(NightLayoutBlock* out, uint64_t mem = k4GiB,
                     NightRange extraProtected = {}, NightRange extraWrite = {}) {
    return NightAcceptLayout(env, mem, extraProtected, extraWrite, out);
  }
};

// After a failed call the block is neither accepted nor holding words.
void ExpectRejectedBlock(const NightLayoutBlock& b, const char* got,
                         const char* want, int line) {
  if (b.accepted()) {
    if (!gCaseFailed) {
      printf("FAIL %s: block still accepted after a failed call (line %d)\n",
             gCaseName, line);
    }
    gCaseFailed = true;
    return;
  }
  ExpectReason(got, want, line);
  CHECK(b.range().len == 0);
}
#define EXPECT_REJECTED_BLOCK(b, got, want) \
  ExpectRejectedBlock((b), (got), (want), __LINE__)

void accept_layout_input_range() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b, f.layout.end() - 1), "layout input out of range");
  EXPECT_ACCEPTED(f.accept(&b, f.layout.end()));
}
void accept_atom_input_range() {
  Fixture f(true);
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b, f.atoms.end() - 1), "atom input out of range");
  EXPECT_ACCEPTED(f.accept(&b, f.atoms.end()));
}
void accept_order_layout_range_before_parse() {
  Bytes layout = GoodLayout();
  layout.u32(0);  // trailing bytes
  Fixture f(false, layout);
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b, f.layout.end() - 1), "layout input out of range");
}
void accept_order_atom_range_before_parse() {
  Bytes layout = GoodLayout();
  layout.u32(0);  // trailing bytes
  Fixture f(true, layout);
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b, f.atoms.end() - 1), "atom input out of range");
}
void accept_atom_after_oversized_rejected() {
  // The header counts 3 atoms; the second's length is 0x8000'0001, so only
  // atom 0 decodes, and the row naming atom 1 is out of range.
  Bytes atoms;
  atoms.u32(3).atom("a").u32(0x8000'0001).u32(0).u32(0);
  Fixture f(false, Table{{{{1}}}}.bytes(), atoms);
  f.env.layoutCellsLen = 8;
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b), "atom id out of range");
}

void writes_wrap() {
  NightEnvDesc env;
  CHECK(NightCheckWrites(env, {}, {0xFFFF'FFF0, 16}, {}, {}, {}) == nullptr);
  EXPECT_REASON(NightCheckWrites(env, {}, {0xFFFF'FFF8, 16}, {}, {}, {}),
                "cells range wraps");
  CHECK(NightCheckWrites(env, {}, {}, {0xFFFF'FFF0, 16}, {}, {}) == nullptr);
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {0xFFFF'FFF8, 16}, {}, {}),
                "string-literal range wraps");
}
void writes_each_table() {
  uint32_t NightEnvDesc::* ptrs[] = {
      &NightEnvDesc::atomPtr, &NightEnvDesc::gbindPtr, &NightEnvDesc::layoutPtr,
      &NightEnvDesc::fusePtr, &NightEnvDesc::regexPtr};
  uint32_t NightEnvDesc::* lens[] = {
      &NightEnvDesc::atomLen, &NightEnvDesc::gbindLen, &NightEnvDesc::layoutLen,
      &NightEnvDesc::fuseLen, &NightEnvDesc::regexLen};
  for (int i = 0; i < 5; i++) {
    NightEnvDesc env;
    env.*ptrs[i] = 0x1000;
    env.*lens[i] = 0x100;
    // Sharing one byte, the table's last.
    EXPECT_REASON(NightCheckWrites(env, {}, {0x10FF, 8}, {}, {}, {}),
                  "cells overlap an input table");
    EXPECT_REASON(NightCheckWrites(env, {}, {}, {0x10FF, 8}, {}, {}),
                  "string-literal destination overlaps an input table");
    CHECK(NightCheckWrites(env, {}, {0x1100, 8}, {0x0FF8, 8}, {}, {}) == nullptr);
  }
}
// The isolated proof of the gbind protection: only gbind is set, no
// descriptor or block range is passed, and the cells lie inside the binding
// data past the count word.
void writes_gbind_isolated() {
  Arena a;
  NightRange g = a.put(TwoBindings());
  NightEnvDesc env;
  env.gbindPtr = g.base;
  env.gbindLen = g.len;
  NightRange cells{AlignUp8(g.base + 4), 8};
  CHECK(cells.end() <= g.end());
  EXPECT_REASON(NightCheckWrites(env, {}, cells, {}, {}, {}),
                "cells overlap an input table");
}
void writes_descriptor() {
  NightEnvDesc env;
  env.atomPtr = 0x8000;
  env.atomLen = 0x10;
  NightRange desc{0x2000, 0x100};
  EXPECT_REASON(NightCheckWrites(env, desc, {0x2010, 8}, {}, {}, {}),
                "cells overlap the descriptor");
  EXPECT_REASON(NightCheckWrites(env, desc, {}, {0x2010, 8}, {}, {}),
                "string-literal destination overlaps the descriptor");
}
void writes_block_cells() {
  NightEnvDesc env;
  NightRange block{0x3000, 0x40};
  const char* want = "cells overlap the layout block";
  EXPECT_REASON(NightCheckWrites(env, {}, {0x3010, 8}, {}, block, {}), want);
  EXPECT_REASON(NightCheckWrites(env, {}, {0x2FF9, 8}, {}, block, {}), want);
  EXPECT_REASON(NightCheckWrites(env, {}, {0x303F, 8}, {}, block, {}), want);
  CHECK(NightCheckWrites(env, {}, {0x2FF8, 8}, {}, block, {}) == nullptr);
  CHECK(NightCheckWrites(env, {}, {0x3040, 8}, {}, block, {}) == nullptr);
}
void writes_block_extra() {
  NightEnvDesc env;
  NightRange block{0x3000, 0x40};
  const char* want = "string-literal destination overlaps the layout block";
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {0x3010, 8}, block, {}), want);
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {0x2FF9, 8}, block, {}), want);
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {0x303F, 8}, block, {}), want);
  CHECK(NightCheckWrites(env, {}, {}, {0x2FF8, 8}, block, {}) == nullptr);
  CHECK(NightCheckWrites(env, {}, {}, {0x3040, 8}, block, {}) == nullptr);
}
// The block's atom copy is protected like its layout words.
void writes_block_atoms() {
  NightEnvDesc env;
  NightRange atoms{0x3000, 0x40};
  EXPECT_REASON(NightCheckWrites(env, {}, {0x303F, 8}, {}, {}, atoms),
                "cells overlap the layout block");
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {0x2FF9, 8}, {}, atoms),
                "string-literal destination overlaps the layout block");
  CHECK(NightCheckWrites(env, {}, {0x2FF8, 8}, {0x3040, 8}, {}, atoms) ==
        nullptr);
}
void writes_order_cells_first() {
  NightEnvDesc env;
  env.fusePtr = 0x1000;
  env.fuseLen = 0x10;
  NightRange block{0x3000, 0x40};
  EXPECT_REASON(NightCheckWrites(env, {}, {0x1008, 8}, {0xFFFF'FFF8, 16}, block, {}),
                "cells overlap an input table");
  EXPECT_REASON(NightCheckWrites(env, {}, {0xFFFF'FFF8, 16}, {0x3000, 8}, block, {}),
                "cells range wraps");
}
void writes_empty_ranges_never_reject() {
  NightEnvDesc env;
  env.regexPtr = 0x1004;  // a zero-length table inside the cells
  NightRange block{0x3000, 0x40};
  CHECK(NightCheckWrites(env, {}, {0x1000, 16}, {}, block, {}) == nullptr);
  CHECK(NightCheckWrites(env, {0x3000, 0x40}, {0x3010, 0}, {0x3010, 0}, block, {}) ==
        nullptr);
  CHECK(NightCheckWrites(env, {}, {0xFFFF'FFFF, 0}, {0xFFFF'FFFF, 0}, block, {}) ==
        nullptr);
  // The two writes are not compared with each other.
  CHECK(NightCheckWrites(env, {}, {0x5000, 16}, {0x5008, 8}, block, {}) == nullptr);
}
void writes_live_block() {
  Bytes t = GoodLayout();
  NightLayoutBlock b;
  EXPECT_ACCEPTED(
      NightParseLayoutTable({t.base(), t.len()}, {kCells, 16}, kAtoms, &b));
  NightRange r = b.range();
  CHECK(r.len == t.len() && r.base >= 8);
  NightEnvDesc env;
  EXPECT_REASON(NightCheckWrites(env, {}, {r.base, 8}, {}, r, {}),
                "cells overlap the layout block");
  EXPECT_REASON(NightCheckWrites(env, {}, {}, {r.base + r.len - 1, 8}, r, {}),
                "string-literal destination overlaps the layout block");
  CHECK(NightCheckWrites(env, {}, {r.base - 8, 8}, {r.base + r.len, 8}, r, {}) ==
        nullptr);
}

void accept_cells_on_gbind_rejected() {
  Fixture f;
  f.env.layoutCellsPtr = AlignUp8(f.gbind.base + 4);
  CHECK(f.env.layoutCellsPtr + f.env.layoutCellsLen <= f.gbind.end());
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b), "cells overlap an input table");
}
void accept_cells_on_layout_rejected() {
  Fixture f;
  f.env.layoutCellsPtr = AlignUp8(f.layout.base);
  CHECK(f.env.layoutCellsPtr + f.env.layoutCellsLen <= f.layout.end());
  NightLayoutBlock b;
  EXPECT_REASON(f.accept(&b), "cells overlap an input table");
}
void accept_null_cells_with_rows() {
  // Install writes no cell then, so there is no write range to check.
  Fixture f;
  f.env.layoutCellsPtr = 0;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  CHECK(b.accepted());
}

void accept_marks_block_accepted() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  CHECK(b.accepted());
  CHECK(b.rowCount() == 2);
  CHECK(b.range().len == f.layout.len);
  CHECK(b.atomCount() == 3);  // install builds and checks this many atoms
}
// The block owns a copy of the atom table taken at acceptance; install reads
// that copy, so input bytes changed afterwards (heap reuse on the snapshot
// path) do not reach it.
void accept_owns_atom_copy() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  Bytes want = GoodAtoms();
  NightRange a = b.atoms();
  CHECK(a.len == want.len());
  CHECK(a.base != 0);
  CHECK(!NightRangesOverlap(a, f.atoms));
  if (gCaseFailed) {
    return;
  }
  memset(LinMem<void>(f.atoms.base), 0xEE, f.atoms.len);
  CHECK(memcmp(LinMem<const uint8_t>(a.base), want.b.data(), want.len()) == 0);
  CHECK(NightCountAtoms(a.base, a.len) == b.atomCount());
}
void accept_reuse_parser_failure() {
  Fixture good;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(good.accept(&b));
  Bytes layout = GoodLayout();
  layout.u32(0);
  Fixture bad(false, layout);
  EXPECT_REJECTED_BLOCK(b, bad.accept(&b), "trailing bytes");
}
void accept_reuse_first_check_failure() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  EXPECT_REJECTED_BLOCK(b, f.accept(&b, f.layout.end() - 1),
                        "layout input out of range");
}
void accept_reuse_last_check_failure() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  f.env.layoutCellsPtr = AlignUp8(f.layout.base);
  EXPECT_REJECTED_BLOCK(b, f.accept(&b), "cells overlap an input table");
}
void block_move_construct() {
  Fixture f;
  NightLayoutBlock b;
  EXPECT_ACCEPTED(f.accept(&b));
  NightRange r = b.range();
  NightRange a = b.atoms();
  CHECK(a.base != 0 && a.len != 0);
  NightLayoutBlock c(std::move(b));
  CHECK(c.accepted());
  CHECK(c.range().base == r.base && c.range().len == r.len);
  CHECK(c.atoms().base == a.base && c.atoms().len == a.len);
  CHECK(c.atomCount() == 3);
  CHECK(!b.accepted());
  CHECK(b.range().base == 0 && b.range().len == 0);
  CHECK(b.atoms().base == 0 && b.atoms().len == 0);
  CHECK(b.atomCount() == 0);
}
// The target's old block is freed by the move assignment; a test cannot see
// that (checked by reading operator=).
void block_move_assign() {
  Fixture f;
  NightLayoutBlock b;
  NightLayoutBlock t;
  EXPECT_ACCEPTED(f.accept(&b));
  EXPECT_ACCEPTED(f.accept(&t));
  NightRange r = b.range();
  NightRange a = b.atoms();
  CHECK(a.base != 0 && a.len != 0);
  CHECK(t.range().base != r.base);
  CHECK(t.atoms().base != a.base);
  t = std::move(b);
  CHECK(t.accepted());
  CHECK(t.range().base == r.base && t.range().len == r.len);
  CHECK(t.atoms().base == a.base && t.atoms().len == a.len);
  CHECK(t.atomCount() == 3);
  CHECK(!b.accepted());
  CHECK(b.range().len == 0);
  CHECK(b.atoms().base == 0 && b.atoms().len == 0);
  CHECK(b.atomCount() == 0);
}

// --- NightInprocPrepare ------------------------------------------------------------

constexpr uint32_t kHeaderBytes = 4 * NightEnvDescHeaderWords;
constexpr uint32_t kRegionBytes =
    4 * (NightEnvDescHeaderWords + NightEnvRegionCount);

Bytes Fill(uint8_t v, size_t n) {
  Bytes t;
  t.b.assign(n, v);
  return t;
}

// An in-process env_desc as wasm/inprocess.rs builds it: the header, one
// word per region (Table words are byte offsets into this buffer), then the
// tables packed bytewise. The cells and the string-literal destination are
// separate, 8-aligned, in the test's memory.
struct Desc {
  enum { Atoms, Gbind, Layout, Fuse, Regex, Strlit, Parts };
  std::vector<uint8_t> b;
  uint32_t off[Parts] = {};
  uint32_t len[Parts] = {};
  alignas(8) uint8_t cells[16] = {};
  alignas(8) uint8_t dest[16] = {};  // 8 used; the rest catches a long copy
  explicit Desc(Bytes layout = GoodLayout()) {
    b.reserve(4096);  // the address stays put
    b.resize(kRegionBytes);
    const Bytes parts[Parts] = {GoodAtoms(), TwoBindings(), layout,
                                Fill(0, 8),  Fill(0, 8),    Fill(0xA5, 8)};
    for (int i = 0; i < Parts; i++) {
      off[i] = uint32_t(b.size());
      len[i] = parts[i].len();
      b.insert(b.end(), parts[i].b.begin(), parts[i].b.end());
    }
    set(0, NightAotAbiVersion);
    set(1, NightEnvRegionCount);
    set(2, off[Strlit]);
    set(3, len[Strlit]);
    set(4, Addr(dest));
    region(NightEnvRegion::atomPtr, off[Atoms]);
    region(NightEnvRegion::atomLen, len[Atoms]);
    region(NightEnvRegion::gbindPtr, off[Gbind]);
    region(NightEnvRegion::gbindLen, len[Gbind]);
    region(NightEnvRegion::layoutPtr, off[Layout]);
    region(NightEnvRegion::layoutLen, len[Layout]);
    region(NightEnvRegion::fusePtr, off[Fuse]);
    region(NightEnvRegion::fuseLen, len[Fuse]);
    region(NightEnvRegion::regexPtr, off[Regex]);
    region(NightEnvRegion::regexLen, len[Regex]);
    region(NightEnvRegion::layoutCellsPtr, Addr(cells));
    region(NightEnvRegion::layoutCellsLen, sizeof(cells));
  }
  Desc(const Desc&) = delete;
  void set(uint32_t word, uint32_t v) { memcpy(b.data() + 4 * word, &v, 4); }
  void region(NightEnvRegion r, uint32_t v) {
    set(NightEnvDescHeaderWords + uint32_t(r), v);
  }
  uint32_t base() const { return Addr(b.data()); }
  uint32_t size() const { return uint32_t(b.size()); }
  const char* prepare(NightEnvDesc* env, NightLayoutBlock* t) {
    return NightInprocPrepare(b.data(), size(), k4GiB, env, t);
  }
  // Appends `n` backing bytes (0x5A) that the declared length leaves out,
  // so a copy that reads past the descriptor changes the destination.
  uint32_t addBacking(uint32_t n) {
    uint32_t declared = size();
    b.insert(b.end(), n, 0x5A);
    return declared;
  }
};

bool AllBytes(const uint8_t* p, size_t n, uint8_t v) {
  for (size_t i = 0; i < n; i++) {
    if (p[i] != v) {
      return false;
    }
  }
  return true;
}

void inproc_good_block_accepted() {
  Desc d;
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_ACCEPTED(d.prepare(&env, &t));
  CHECK(env.atomPtr == d.base() + d.off[Desc::Atoms]);
  CHECK(env.layoutPtr == d.base() + d.off[Desc::Layout]);
  CHECK(env.layoutLen == d.len[Desc::Layout]);
  CHECK(env.layoutCellsPtr == Addr(d.cells));
  CHECK(env.layoutCellsLen == 16);
  CHECK(AllBytes(d.dest, 8, 0xA5));
  CHECK(t.accepted());
  CHECK(t.rowCount() == 2);
}
void inproc_malformed_table() {
  Bytes layout = GoodLayout();
  layout.b.resize(layout.b.size() - 4);
  Desc d(layout);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "partial row");
  CHECK(AllBytes(d.dest, 8, 0));
}
void inproc_strlit_on_table() {
  // The destination is the layout table's row-count word; the copy would
  // change it (the payload is 0xA5 bytes).
  Desc d;
  d.set(4, d.base() + d.off[Desc::Layout] + 4);
  std::vector<uint8_t> before = d.b;
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t),
                "string-literal destination overlaps an input table");
  CHECK(d.b == before);
}
void inproc_strlit_on_descriptor() {
  // The destination is the descriptor's layoutCellsPtr word; the whole span
  // ends before the first table byte, so the descriptor reason is the one.
  Desc d;
  uint32_t at = 4 * (NightEnvDescHeaderWords +
                     uint32_t(NightEnvRegion::layoutCellsPtr));
  CHECK(at + d.len[Desc::Strlit] <= kRegionBytes);
  d.set(4, d.base() + at);
  std::vector<uint8_t> before = d.b;
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t),
                "string-literal destination overlaps the descriptor");
  if (d.b != before) {
    if (!gCaseFailed) {
      printf("FAIL %s: descriptor bytes changed\n", gCaseName);
    }
    gCaseFailed = true;
  }
}
void inproc_cells_on_gbind() {
  Desc d;
  uint32_t a = AlignUp8(d.base() + d.off[Desc::Gbind] + 4);
  CHECK(a + 16 <= d.base() + d.off[Desc::Gbind] + d.len[Desc::Gbind]);
  d.region(NightEnvRegion::layoutCellsPtr, a);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "cells overlap an input table");
}
void inproc_cells_on_region_words() {
  Desc d;
  uint32_t a = AlignUp8(d.base() + kHeaderBytes);
  CHECK(a + 16 <= d.base() + kRegionBytes);
  d.region(NightEnvRegion::layoutCellsPtr, a);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "cells overlap the descriptor");
}
void inproc_layout_offset_wraps() {
  // descBase + off wraps to the address of a valid table outside the
  // descriptor: only a check on the raw word sees it.
  Bytes elsewhere = GoodLayout();
  Desc d;
  d.region(NightEnvRegion::layoutPtr, elsewhere.base() - d.base());
  CHECK(d.base() + (elsewhere.base() - d.base()) == elsewhere.base());
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "layout table outside the descriptor");
}
void inproc_layout_len_past_desc() {
  Desc d;
  d.region(NightEnvRegion::layoutLen, d.size() - d.off[Desc::Layout] + 1);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "layout table outside the descriptor");
}
void inproc_atom_offset_past_desc() {
  Desc d;
  d.region(NightEnvRegion::atomPtr, d.size() + 1);
  d.region(NightEnvRegion::atomLen, 0);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "atom table outside the descriptor");
}
void inproc_atom_len_past_desc() {
  Desc d;
  d.region(NightEnvRegion::atomLen, d.size() - d.off[Desc::Atoms] + 1);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REASON(d.prepare(&env, &t), "atom table outside the descriptor");
}
// The string-literal source must lie inside the declared descriptor; the
// layout and the destination are good. A rejection leaves no accepted block.
void inproc_strlit_offset_past_desc() {
  Desc d;
  uint32_t declared = d.addBacking(8);
  d.set(2, declared + 1);
  d.set(3, 4);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REJECTED_BLOCK(
      t, NightInprocPrepare(d.b.data(), declared, k4GiB, &env, &t),
      "environment descriptor string table truncated");
  CHECK(AllBytes(d.dest, sizeof(d.dest), 0));
}
void inproc_strlit_len_past_desc() {
  Desc d;
  uint32_t declared = d.addBacking(8);
  CHECK(d.off[Desc::Strlit] + d.len[Desc::Strlit] == declared);
  d.set(3, d.len[Desc::Strlit] + 1);
  NightEnvDesc env;
  NightLayoutBlock t;
  EXPECT_REJECTED_BLOCK(
      t, NightInprocPrepare(d.b.data(), declared, k4GiB, &env, &t),
      "environment descriptor string table truncated");
  CHECK(AllBytes(d.dest, sizeof(d.dest), 0));
}
void inproc_strlit_empty_is_no_write() {
  {
    Desc d;
    d.set(3, 0);
    d.set(4, d.base() + kHeaderBytes);  // inside the descriptor
    std::vector<uint8_t> before = d.b;
    NightEnvDesc env;
    NightLayoutBlock t;
    EXPECT_ACCEPTED(d.prepare(&env, &t));
    CHECK(d.b == before);
  }
  {
    Desc d;
    d.set(4, 0);
    NightEnvDesc env;
    NightLayoutBlock t;
    EXPECT_ACCEPTED(d.prepare(&env, &t));
    CHECK(AllBytes(d.dest, 8, 0));
  }
}
void inproc_header_regressions() {
  NightEnvDesc env;
  NightLayoutBlock t;
  {
    Desc d;
    EXPECT_REASON(
        NightInprocPrepare(d.b.data(), kHeaderBytes - 1, k4GiB, &env, &t),
        "environment descriptor too short");
  }
  {
    Desc d;
    d.set(0, NightAotAbiVersion - 1);
    EXPECT_REASON(d.prepare(&env, &t), "environment descriptor ABI mismatch");
  }
  {
    Desc d;
    d.set(1, NightEnvRegionCount + 1);
    EXPECT_REASON(d.prepare(&env, &t), "environment descriptor ABI mismatch");
  }
  {
    Desc d;
    EXPECT_REASON(
        NightInprocPrepare(d.b.data(), kRegionBytes - 4, k4GiB, &env, &t),
        "environment descriptor truncated");
  }
}
// A block accepted by one call is not left accepted by a later call that
// fails, at whichever check it fails: the first (descriptor too short), a
// raw-range one, or the last (string table truncated).
void inproc_reuse_failure_clears_block() {
  NightEnvDesc env;
  NightLayoutBlock t;
  {
    Desc d;
    EXPECT_ACCEPTED(d.prepare(&env, &t));
    CHECK(t.accepted());
    EXPECT_REJECTED_BLOCK(
        t, NightInprocPrepare(d.b.data(), kHeaderBytes - 1, k4GiB, &env, &t),
        "environment descriptor too short");
  }
  {
    Desc d;
    EXPECT_ACCEPTED(d.prepare(&env, &t));
    d.region(NightEnvRegion::atomLen, d.size() - d.off[Desc::Atoms] + 1);
    EXPECT_REJECTED_BLOCK(t, d.prepare(&env, &t),
                          "atom table outside the descriptor");
  }
  {
    Desc d;
    EXPECT_ACCEPTED(d.prepare(&env, &t));
    d.set(3, d.len[Desc::Strlit] + 1);
    EXPECT_REJECTED_BLOCK(t, d.prepare(&env, &t),
                          "environment descriptor string table truncated");
  }
}

// The fill rule of a site row (runtime/NightSiteRows.h): true only when no
// collection was in progress before, the generation did not move, and none is
// in progress after. 16 rows; two are true.
void site_row_fill_truth_table() {
  const uint32_t gens[4][2] = {{0, 0}, {7, 7}, {7, 8}, {8, 7}};
  int allowed = 0;
  for (int busyBefore = 0; busyBefore < 2; busyBefore++) {
    for (int busyAfter = 0; busyAfter < 2; busyAfter++) {
      for (const uint32_t* g : gens) {
        bool want = !busyBefore && !busyAfter && g[0] == g[1];
        bool got = NightSiteRowFillAllowed(busyBefore != 0, g[0], g[1],
                                           busyAfter != 0);
        if (got != want) {
          printf("  fill(busyBefore=%d, gen %u -> %u, busyAfter=%d) = %d\n",
                 busyBefore, g[0], g[1], busyAfter, int(got));
        }
        CHECK(got == want);
        allowed += got ? 1 : 0;
      }
    }
  }
  CHECK(allowed == 2);
  CHECK(NightSiteRowFillAllowed(false, 0, 0, false));
  CHECK(NightSiteRowFillAllowed(false, 7, 7, false));
}

// Whether a private-define row already holds a define (runtime/
// NightSiteRows.h): only when the row's old shape and its key are both this
// define's. An empty row (old shape 0) holds none. 2 x 9 rows; one of each
// nine is true.
void private_define_row_holds_truth_table() {
  const uint32_t shapes[3] = {0, 0x1000, 0x2000};
  const uint32_t keys[3] = {0, 0x3000, 0x4000};
  for (int o = 1; o < 3; o++) {
    // The define: an object of shapes[o] and the key keys[o].
    int held = 0;
    for (uint32_t rowShape : shapes) {
      for (uint32_t rowKey : keys) {
        bool want = rowShape == shapes[o] && rowKey == keys[o];
        bool got =
            NightPrivateDefineRowHolds(rowShape, rowKey, shapes[o], keys[o]);
        if (got != want) {
          printf("  holds(row %x/%x, define %x/%x) = %d\n", rowShape, rowKey,
                 shapes[o], keys[o], int(got));
        }
        CHECK(got == want);
        held += got ? 1 : 0;
      }
    }
    CHECK(held == 1);
  }
  // The same key under another shape, and the same shape with another key.
  CHECK(!NightPrivateDefineRowHolds(0x1000, 0x3000, 0x2000, 0x3000));
  CHECK(!NightPrivateDefineRowHolds(0x1000, 0x3000, 0x1000, 0x4000));
  CHECK(NightPrivateDefineRowHolds(0x1000, 0x3000, 0x1000, 0x3000));
}

// The host-constant block (runtime/NightRegionShape.h) reserves two words
// between its named words and the builtin cells, for the private-element
// hook: every word that was there before them ends at or before +64, the
// cells start at +72 (8-byte cells: a multiple of 8), and the first block
// behind the cells is where the cells end, as a literal (a base derived
// from another constant fails here).
void host_block_reserves_two_words_before_the_cells() {
  const struct {
    const char* name;
    uint32_t off;
    uint32_t bytes;
  } words[] = {
      {"gen", Night_hostGenOff, 4},
      {"the two function classes", Night_hostFnClassOff, 8},
      {"static strings", Night_hostStaticStringsOff, 4},
      {"atom table", Night_hostAtomTableOff, 4},
      {"nursery position", Night_hostNurseryPosOff, 4},
      {"nursery end", Night_hostNurseryEndOff, 4},
      {"charCodeAt", Night_hostStrCharCodeAtOff, 8},
      {"charAt", Night_hostStrCharAtOff, 8},
      {"fromCharCode", Night_hostStrFromCharCodeOff, 8},
      {"char-ops fuse", Night_hostStrCharOpsFuseOff, 4},
      {"array class", Night_hostArrayClassOff, 4},
  };
  for (const auto& w : words) {
    if (w.off + w.bytes > 64) {
      printf("  %s ends at %u\n", w.name, w.off + w.bytes);
    }
    CHECK(w.off + w.bytes <= 64);
  }
  if (Night_hostBuiltinCellsOff != 72) {
    printf("  the builtin cells start at %u\n", Night_hostBuiltinCellsOff);
  }
  CHECK(Night_hostBuiltinCellsOff == 72);
  CHECK(Night_hostBuiltinCellsOff % 8 == 0);
  CHECK(Night_builtinCellBytes == 8 && Night_builtinCellCount == 30);
  CHECK(NightTaClassBase(0) == 72 + 8 * 30);
}

struct Case {
  const char* name;
  void (*fn)();
};

#define CASE(f) {#f, f}
const Case kCases[] = {
    CASE(range_end_at_4GiB_rejected),
    CASE(range_below_4GiB_accepted),
    CASE(range_len_over_ptrdiff_rejected),
    CASE(range_len_ptrdiff_max_accepted),
    CASE(range_end_at_memory_accepted),
    CASE(range_past_memory_rejected),
    CASE(range_empty_accepted),
    CASE(pages_65536_is_4GiB),
    CASE(pages_one),
    CASE(overlap_adjacent),
    CASE(overlap_one_byte),
    CASE(overlap_containment),
    CASE(overlap_empty_inside),
    CASE(overlap_end_at_4GiB_vs_zero),
    CASE(prefix_equal_rows),
    CASE(prefix_empty_row),
    CASE(prefix_shorter),
    CASE(prefix_same_length_differs),
    CASE(prefix_shorter_differs),
    CASE(prefix_longer_a),
    CASE(atoms_three_good),
    CASE(atoms_third_cut),
    CASE(atoms_short_header),
    CASE(atoms_oversized_length),
    CASE(parse_accepts_empty_table),
    CASE(parse_accepts_clump),
    CASE(parse_accepts_identical_rows),
    CASE(parse_accepts_16_fields),
    CASE(parse_accepts_more_rows_than_early_keys),
    CASE(parse_accepts_odd_address),
    CASE(parse_input_in_reused_heap),
    CASE(parse_rejects_no_header),
    CASE(parse_rejects_partial_before_nfields),
    CASE(parse_rejects_partial_in_fields),
    CASE(parse_rejects_partial_before_bound),
    CASE(parse_rejects_partial_in_claims),
    CASE(parse_rejects_trailing_bytes),
    CASE(parse_rejects_17_fields_backed),
    CASE(parse_rejects_17_fields_no_payload),
    CASE(parse_rejects_huge_nfields),
    CASE(parse_rejects_atom_id_at_count),
    CASE(parse_rejects_row_count_limit),
    CASE(parse_rejects_cells_len_mismatch),
    CASE(parse_rejects_cells_unaligned),
    CASE(parse_rejects_bound_too_small),
    CASE(parse_rejects_bound_too_large),
    CASE(parse_rejects_bound_ignores_far_extension),
    CASE(parse_rejects_order_row_before_trailing),
    CASE(parse_rejects_order_atom_before_cells),
    CASE(opaque_entry_predicates),
    CASE(parse_accepts_opaque_rows),
    CASE(parse_rejects_opaque_gap),
    CASE(parse_rejects_opaque_huge),
    CASE(parse_rejects_opaque_twice_in_row),
    CASE(parse_rejects_opaque_claim),
    CASE(parse_opaque_is_not_an_atom_id),
    CASE(prefill_row_named_requests),
    CASE(prefill_row_refuses_opaque),
    CASE(stamp_allowed_named_rows),
    CASE(stamp_opaque_row_own_key_only),
    CASE(stamp_opaque_row_unrepresentable_key),
    CASE(wire_named_rows_accepted),
    CASE(wire_private_rows_accepted),
    CASE(wire_private_rows_collapsed_rejected),
    CASE(parse_work_bound),
    CASE(accept_layout_input_range),
    CASE(accept_atom_input_range),
    CASE(accept_order_layout_range_before_parse),
    CASE(accept_order_atom_range_before_parse),
    CASE(accept_atom_after_oversized_rejected),
    CASE(writes_wrap),
    CASE(writes_each_table),
    CASE(writes_gbind_isolated),
    CASE(writes_descriptor),
    CASE(writes_block_cells),
    CASE(writes_block_extra),
    CASE(writes_block_atoms),
    CASE(writes_order_cells_first),
    CASE(writes_empty_ranges_never_reject),
    CASE(writes_live_block),
    CASE(accept_cells_on_gbind_rejected),
    CASE(accept_cells_on_layout_rejected),
    CASE(accept_null_cells_with_rows),
    CASE(accept_marks_block_accepted),
    CASE(accept_owns_atom_copy),
    CASE(accept_reuse_parser_failure),
    CASE(accept_reuse_first_check_failure),
    CASE(accept_reuse_last_check_failure),
    CASE(block_move_construct),
    CASE(block_move_assign),
    CASE(inproc_good_block_accepted),
    CASE(inproc_malformed_table),
    CASE(inproc_strlit_on_table),
    CASE(inproc_strlit_on_descriptor),
    CASE(inproc_cells_on_gbind),
    CASE(inproc_cells_on_region_words),
    CASE(inproc_layout_offset_wraps),
    CASE(inproc_layout_len_past_desc),
    CASE(inproc_atom_offset_past_desc),
    CASE(inproc_atom_len_past_desc),
    CASE(inproc_strlit_offset_past_desc),
    CASE(inproc_strlit_len_past_desc),
    CASE(inproc_strlit_empty_is_no_write),
    CASE(inproc_header_regressions),
    CASE(inproc_reuse_failure_clears_block),
    CASE(site_row_fill_truth_table),
    CASE(private_define_row_holds_truth_table),
    CASE(host_block_reserves_two_words_before_the_cells),
};
#undef CASE

}  // namespace

int main(int argc, char** argv) {
  const char* only = argc > 1 ? argv[1] : nullptr;
  int passed = 0;
  int failed = 0;
  for (const Case& c : kCases) {
    if (only && strcmp(only, c.name) != 0) {
      continue;
    }
    gCaseName = c.name;
    gCaseFailed = false;
    c.fn();
    if (gCaseFailed) {
      failed++;
    } else {
      passed++;
    }
  }
  if (only && passed + failed == 0) {
    printf("no case named %s\n", only);
    return 2;
  }
  printf("layout-table tests: %d passed, %d failed\n", passed, failed);
  return failed ? 1 : 0;
}
