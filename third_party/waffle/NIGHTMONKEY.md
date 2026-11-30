# waffle 0.3.3, vendored

Unmodified copy of crates.io `waffle` 0.3.3 (https://github.com/bytecodealliance/waffle,
Apache-2.0 WITH LLVM-exception) except:

- `src/cfg/domtree.rs`: the Cooper-Harvey-Kennedy iterative dominator pass is
  replaced by Lengauer-Tarjan semidominators plus the Semi-NCA idom step.
  CHK is quadratic when one block has tens of thousands of predecessors (a
  `try` around ~17,500 calls: every call can throw into the one catch block;
  non262/regress/regress-155081.js took 164 s in this pass, issue #29). The
  result is the same dominator tree. The semidominator step is O(m log n); the Semi-NCA step is quadratic in the worst case (a long chain followed by many blocks also reachable from a block the DFS visits last: ~0.7 s at 35k blocks, ~7 s at 100k, and the replaced pass is quadratic there too), but linear on the shape above. `compiler/tests/domtree_diff.rs` checks it
  against a copy of the old pass.
- `src/cfg/mod.rs`: the one caller passes successors instead of the postorder.
- `src/backend/reducify.rs`, `src/backend/mod.rs`, `src/ir/func.rs`: the
  Reducifier's code duplication is bounded (issue #56). `Reducifier::
  with_block_limit` makes `run` fail, after cloning at most that many
  blocks, once the elaborated body would exceed the limit; the backend
  applies `max_reducified_blocks` (16x the body's blocks plus 4,096), so
  `Module::to_wasm_bytes` returns an error instead of exhausting memory;
  `FunctionBody::reducifies_within` lets a caller test a (validated) body
  first (an invalid irreducible body is an error). The limit counts blocks;
  the copy of the body, the max-SSA cut and the values in cloned blocks are
  not bounded by it. The backstop applies to every body, so a regex matcher
  (which reducifies in every pipeline, with no pre-check) past it fails the
  whole module: the in-process batch stays interpreted, the snapshot build
  fails. An
  onramp into an inner loop of a ~2,400-block MIR body made it grow 33x,
  and a larger one exhausted the in-process compiler's memory.
  `compiler/tests/reducify_limit.rs` covers it.
- `Cargo.toml`: the `roundtrip` integration test and dev-dependencies are
  dropped (tests/ is not vendored).

Used through `[patch.crates-io]` in the workspace `Cargo.toml`. Upstream has
had no release since 0.3.3 and `domtree.rs` has not changed since 2022.
