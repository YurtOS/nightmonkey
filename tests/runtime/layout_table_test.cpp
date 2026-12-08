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
