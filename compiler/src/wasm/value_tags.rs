//! The nunbox32 value tags of the engine version this build is for.

pub(crate) const TAG_CLEAR: u32 = 0xFFFF_FF80;
// 147 and 159 number the immediates INT32, BOOLEAN, UNDEFINED, NULL, MAGIC
// consecutively from 1. 160 gives every non-GC, non-double type an even
// code (js/public/Value.h, point 7 of the encoding's rules) and so orders
// them INT32, NULL, UNDEFINED, BOOLEAN, MAGIC with the odd codes unused;
// nothing may assume the tags are consecutive (`TAG_IMMEDIATE_SPAN`).
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_INT32: u64 = 0xFFFF_FF81;
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_BOOLEAN: u64 = 0xFFFF_FF82;
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_UNDEFINED: u64 = 0xFFFF_FF83;
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_NULL: u64 = 0xFFFF_FF84;
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_MAGIC: u64 = 0xFFFF_FF85;
#[cfg(feature = "ff160")]
pub(crate) const TAG_INT32: u64 = 0xFFFF_FF82;
#[cfg(feature = "ff160")]
pub(crate) const TAG_BOOLEAN: u64 = 0xFFFF_FF88;
#[cfg(feature = "ff160")]
pub(crate) const TAG_UNDEFINED: u64 = 0xFFFF_FF86;
#[cfg(feature = "ff160")]
pub(crate) const TAG_NULL: u64 = 0xFFFF_FF84;
#[cfg(feature = "ff160")]
pub(crate) const TAG_MAGIC: u64 = 0xFFFF_FF8A;
// 159 renumbered the GC-thing types (JSVAL_TYPE_PRIVATE_GCTHING 0x07,
// SYMBOL 0x08, STRING 0x0e; 147: STRING 0x06, SYMBOL 0x07, PRIVATE_GCTHING
// 0x08), so a string's tag is no longer the lowest GC-thing tag:
// `VAL_GCTHING_TAG_MIN` is the boundary, never `TAG_STRING`.
// runtime/NightEngineVersion.h static_asserts each against the engine.
#[cfg(feature = "ff147")]
pub(crate) const TAG_STRING: u64 = 0xFFFF_FF86;
#[cfg(feature = "ff147")]
pub(crate) const TAG_SYMBOL: u64 = 0xFFFF_FF87;
#[cfg(feature = "ff159")]
pub(crate) const TAG_STRING: u64 = 0xFFFF_FF8E;
#[cfg(all(feature = "ff159", not(feature = "ff160")))]
pub(crate) const TAG_SYMBOL: u64 = 0xFFFF_FF88;
#[cfg(feature = "ff160")]
pub(crate) const TAG_SYMBOL: u64 = 0xFFFF_FF8F;
#[cfg(not(feature = "ff160"))]
pub(crate) const TAG_BIGINT_HI: u32 = 0xFFFF_FF89;
#[cfg(feature = "ff160")]
pub(crate) const TAG_BIGINT_HI: u32 = 0xFFFF_FF8D;
// `JSVAL_TAG_OBJECT` (= `JSVAL_TAG_CLEAR | JSVAL_TYPE_OBJECT` = 0xFFFFFF80|0x0c),
// Value.h:200-212. On NUNBOX32 the low 32 bits of a boxed object Value are the
// `JSObject*` directly (Value::toObjectOrNull, Value.h:945), so the object
// pointer is `i32.wrap_i64(value)`.
pub(crate) const TAG_OBJECT: u64 = 0xFFFF_FF8C;
/// Tag values at or above this are GC things (the tag half of a nunbox32
/// `JS::Value`, compared as a u32). Below it are the immediates. The
/// engine's `ValueLowerInclGCThingTag`: `JSVAL_TAG_STRING` in 147,
/// `JSVAL_TAG_PRIVATE_GCTHING` in 159.
#[cfg(feature = "ff147")]
pub(crate) const VAL_GCTHING_TAG_MIN: u32 = 0xFFFF_FF86;
#[cfg(all(feature = "ff159", not(feature = "ff160")))]
pub(crate) const VAL_GCTHING_TAG_MIN: u32 = 0xFFFF_FF87;
// 160 (JSVAL_TAG_PRIVATE_GCTHING, 0x0b).
#[cfg(feature = "ff160")]
pub(crate) const VAL_GCTHING_TAG_MIN: u32 = 0xFFFF_FF8B;
