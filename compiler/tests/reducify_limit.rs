//! The vendored waffle's bound on the Reducifier's code duplication
//! (third_party/waffle/NIGHTMONKEY.md, #56): `FunctionBody::reducifies_within`
//! and the backstop `Module::to_wasm_bytes` applies.

use waffle::{BlockTarget, FuncDecl, FunctionBody, Module, SignatureData, Terminator, Type};

fn br(block: waffle::Block) -> Terminator {
    Terminator::Br {
        target: BlockTarget {
            block,
            args: vec![],
        },
    }
}

fn cond(cond: waffle::Value, t: waffle::Block, f: waffle::Block) -> Terminator {
    Terminator::CondBr {
        cond,
        if_true: BlockTarget {
            block: t,
            args: vec![],
        },
        if_false: BlockTarget {
            block: f,
            args: vec![],
        },
    }
}

/// `depth` nested loops, each header `h[i]` entering the next and each
/// latch `x[i]` branching back to its header or out to the enclosing
/// latch, plus an edge from the entry straight to the innermost header:
/// a side entry into every loop around it. Reducifying it clones a chain
/// of blocks for that entry.
fn side_entered_nest(m: &mut Module, depth: usize) -> FunctionBody {
    let sig = m.signatures.push(SignatureData {
        params: vec![Type::I32],
        returns: vec![],
    });
    let mut body = FunctionBody::new(m, sig);
    let p = body.blocks[body.entry].params[0].1;
    let h: Vec<_> = (0..depth).map(|_| body.add_block()).collect();
    let x: Vec<_> = (0..depth).map(|_| body.add_block()).collect();
    let ret = body.add_block();
    body.set_terminator(body.entry, cond(p, h[0], h[depth - 1]));
    for i in 0..depth {
        let inner = if i + 1 < depth { h[i + 1] } else { x[i] };
        body.set_terminator(h[i], cond(p, inner, x[i]));
        let out = if i > 0 { x[i - 1] } else { ret };
        body.set_terminator(x[i], cond(p, h[i], out));
    }
    body.set_terminator(ret, Terminator::Return { values: vec![] });
    body.recompute_edges();
    body.validate().unwrap();
    body
}

#[test]
fn reducifies_within_counts_the_duplicated_blocks() {
    // Each latch, entered from the side, is cloned once per context:
    // the nest of depth d reducifies into exactly (d + 1)^2 blocks.
    for depth in [2, 8, 16] {
        let mut m = Module::empty();
        let body = side_entered_nest(&mut m, depth);
        assert!(body.verify_reducible().is_err());
        let blocks = (depth + 1) * (depth + 1);
        assert!(body.reducifies_within(blocks).unwrap(), "depth {depth}");
        assert!(
            !body.reducifies_within(blocks - 1).unwrap(),
            "depth {depth}"
        );
    }
}

#[test]
fn a_reducible_body_is_within_any_limit() {
    let mut m = Module::empty();
    let sig = m.signatures.push(SignatureData {
        params: vec![Type::I32],
        returns: vec![],
    });
    let mut body = FunctionBody::new(&m, sig);
    let exit = body.add_block();
    body.set_terminator(body.entry, br(exit));
    body.set_terminator(exit, Terminator::Return { values: vec![] });
    body.recompute_edges();
    assert!(body.verify_reducible().is_ok());
    assert!(body.reducifies_within(0).unwrap());
}

/// Serializing a module whose body would duplicate past the backstop fails
/// (and a caller can stay interpreted) instead of exhausting memory.
#[test]
fn the_backend_refuses_duplication_past_the_backstop() {
    for (depth, ok) in [(8, true), (128, false)] {
        let mut m = Module::empty();
        let body = side_entered_nest(&mut m, depth);
        // 128: 258 blocks would become 129^2 = 16,641, past 16 * 258 + 4096.
        let sig = m.signatures.iter().next().unwrap();
        m.funcs.push(FuncDecl::Body(sig, "nest".to_string(), body));
        let r = m.to_wasm_bytes();
        assert_eq!(r.is_ok(), ok, "depth {depth}: {:?}", r.err());
    }
}
