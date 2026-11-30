//! A deliberate AOT divergence, for proving that the differential runner
//! (`scripts/aot-differential.py`) catches one.
//!
//! With the `inject-divergence` cargo feature (off by default: a normal build
//! cannot inject anything) and `NIGHT_INJECT_DIVERGENCE=flip-sign-1234.5` in
//! the environment, the runner rewrites every `f64.const 1234.5` in the
//! compiled function bodies the guest hands to `wasm_add_funcs` into
//! `f64.const -1234.5`: a wrong constant in AOT-compiled code only, which the
//! interpreter never sees. `x * 1234.5` with `x = 0` then yields `-0` instead
//! of `0`, which `print` shows as `0` in both lanes; only the differential
//! runner's bit-exact number records tell them apart
//! (`tests/differential/selftest/inject-flip-sign.js`).
//!
//! The rewrite is silent on stderr (any extra output would itself be a
//! difference); `NIGHT_INJECT_DIVERGENCE_LOG=<file>` appends one line per
//! batch with the number of constants rewritten, so the self-test can check
//! that the injection fired.

use anyhow::{Context, Result};

/// The constant the injection looks for, and the one it writes instead.
pub const FROM: f64 = 1234.5;
pub const TO: f64 = -1234.5;

/// Rewrites, in place, every `f64.const` whose value has the bits of `from`
/// into `to` in one function body (`vec(locals) ++ expr`, as a code-section
/// entry without its size prefix). Walks the operators, so only real
/// `f64.const` immediates are touched. Returns how many it rewrote.
pub fn rewrite_f64_const(body: &mut [u8], from: f64, to: f64) -> Result<usize> {
    let mut at = Vec::new();
    {
        let reader = wasmparser::BinaryReader::new(body, 0);
        let func = wasmparser::FunctionBody::new(reader);
        let mut ops = func
            .get_operators_reader()
            .context("reading the body's locals")?;
        while !ops.eof() {
            let (op, offset) = ops.read_with_offset().context("reading an operator")?;
            if let wasmparser::Operator::F64Const { value } = op {
                if value.bits() == from.to_bits() {
                    // 0x44, then the 8 little-endian bytes of the value.
                    at.push(offset + 1);
                }
            }
        }
    }
    for &i in &at {
        body[i..i + 8].copy_from_slice(&to.to_bits().to_le_bytes());
    }
    Ok(at.len())
}

/// The runner's hook: applies the injection named by `NIGHT_INJECT_DIVERGENCE`
/// to one batch of function bodies. Unset, it does nothing.
#[cfg(feature = "inject-divergence")]
pub fn apply<'a>(bodies: impl Iterator<Item = &'a mut Vec<u8>>) -> Result<()> {
    let Ok(mode) = std::env::var("NIGHT_INJECT_DIVERGENCE") else {
        return Ok(());
    };
    if mode != "flip-sign-1234.5" {
        anyhow::bail!("unknown NIGHT_INJECT_DIVERGENCE mode: {mode}");
    }
    let mut n = 0;
    for body in bodies {
        n += rewrite_f64_const(body, FROM, TO)?;
    }
    if let Some(log) = std::env::var_os("NIGHT_INJECT_DIVERGENCE_LOG") {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .context("opening NIGHT_INJECT_DIVERGENCE_LOG")?;
        writeln!(f, "rewrote {n}").context("writing NIGHT_INJECT_DIVERGENCE_LOG")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body with no locals: `f64.const a; f64.const b; f64.mul; drop; end`.
    fn body(a: f64, b: f64) -> Vec<u8> {
        let mut v = vec![0x00, 0x44];
        v.extend_from_slice(&a.to_bits().to_le_bytes());
        v.push(0x44);
        v.extend_from_slice(&b.to_bits().to_le_bytes());
        v.extend_from_slice(&[0xa2, 0x1a, 0x0b]);
        v
    }

    #[test]
    fn rewrites_only_the_matching_constant() {
        let mut b = body(FROM, 2.0);
        assert_eq!(rewrite_f64_const(&mut b, FROM, TO).unwrap(), 1);
        assert_eq!(b, body(TO, 2.0));
    }

    #[test]
    fn leaves_other_constants_alone() {
        let mut b = body(1234.25, -0.0);
        let before = b.clone();
        assert_eq!(rewrite_f64_const(&mut b, FROM, TO).unwrap(), 0);
        assert_eq!(b, before);
    }

    #[test]
    fn ignores_the_bytes_outside_an_f64_const() {
        // `i64.const` with an immediate byte 0xc4 (0x44 plus the LEB
        // continuation bit): the walk reads it as an immediate, not an opcode.
        let mut b = vec![0x00, 0x42, 0xc4, 0x00, 0x1a, 0x0b];
        let before = b.clone();
        assert_eq!(rewrite_f64_const(&mut b, FROM, TO).unwrap(), 0);
        assert_eq!(b, before);
    }
}
