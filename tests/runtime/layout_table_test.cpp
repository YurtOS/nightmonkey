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
#include <string.h>

#include <algorithm>
#include <string>
#include <vector>

#include "runtime/NightLayoutTable.h"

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
        t.u32(uint32_t(0x10 + i));  // claims: arbitrary, not checked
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
void CheckBlockMatches(const NightLayoutBlock& b, const Bytes& t,
                       const Table& tab) {
  CHECK(b.range().len == t.len());
  CHECK(b.range().base != 0);
  if (b.range().len == t.len() && b.range().base) {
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
      CHECK(got.claims[i] == 0x10 + i);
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
    CASE(parse_work_bound),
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
