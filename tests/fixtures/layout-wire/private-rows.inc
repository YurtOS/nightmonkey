// A layout table with opaque entries: [P], [P, a], [Q, b, c], [a, Q], P and
// Q two private names (0x80000000 | k, k dense in first-use order). Written
// by hand from the wire definition (runtime/NightLayoutTable.h); accepted by
// the runtime's parser (wire_private_rows_accepted,
// tests/runtime/layout_table_test.cpp) and required of the compiler's
// serializer (private_ids_on_the_wire, compiler/src/wasm/translate.rs).
0x102, 4,
0x1, 0x80000000, 0x20, 0x0,
0x2, 0x80000000, 0x0, 0x20, 0x0, 0x0,
0x3, 0x80000001, 0x1, 0x2, 0x28, 0x0, 0x0, 0x0,
0x2, 0x0, 0x80000001, 0x20, 0x0, 0x0,
