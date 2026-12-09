# PR K: representable early keys (D10) — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-k` (branch `pr-k`).

Revision 4 (after plan review rounds 1 to 3, all three reviewers approving at round 3; see
the review log at the end).

**Goal:** One function, `early_key(layout_id) -> Option<u32>`, is the only conversion from a
layout id to its 12-bit early key. It fails for an id whose key (`id + 1`) is above
`EARLY_KEY_MAX = 0x0FFF`. Every place that turns an id into a key, a hint, a `guard.ctor`, a
constructing type or a keyed stamp arm goes through it; for an unrepresentable id none of
those is produced. This applies to each prefix key in the inline restamp loop as well as to
the target. No change of emitted code for a module whose ids are all below `0x0FFF`: the
intended change starts at layout id 4,095, whose early key would be 4,096.

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md`: the D10 row
of section 2 (`:66`); "D10: representable early keys (step K, its own PR)" in 6.3a
(`:657-683`) with its aliasing table (`:666-673`) and the writer table (`:598-610`); the owner
line of section 7 (`:758-759`); the D10 tests of section 8 (`:978-1006`, `:1117`); the K row
of section 9 (`:1235`: 2 tasks, 40-60 production lines). Issue: YurtOS/nightmonkey#53.
Stack: 2/5 (H, K, T, 1a, 1b). K does not depend on H's content; H is merged (#84).

**Base:** `origin/yurt` at `bf5cae7`. Every `file:line` below was read in that tree.

**Tech stack:** Rust only (`compiler/`, a few lines in `nightmonkey/`). No C++, no ABI
change, no wire change, no new file other than this plan.

## Scope

1. `early_key` in `compiler/src/wasm/mir/stamp.rs`, beside `early_stamp_word`.
2. Its use at the five sites the spec names, and at the two further places found in the code
   that hold a copy of the rule (seven in all; resolved in review round 1: all seven delegate).
3. Rust lowering and builder tests that assert on emitted constants.

## Non-goals (do not plan or build any of this here)

- Anything about private names, opaque rows, D9 (`own_key_only`, removing the keyless arm of
  an opaque-bearing row), `NightRowStampAllowed`: PR 1a/1b. K keeps the keyless arm of the
  inline stamp and the `key == 0` term of the inline restamp exactly as they are.
- Test infrastructure of PR T: the MIR dump of `restamp` table entries, shell probes, census.
- Any C++ change. The helpers compare unshifted ids and are not affected (spec `:675`).
- Raising the key width, changing key assignment order (`likelier/emit.rs:417-424`), or
  removing the ctor-nslots region (spec delta 6).
- A JavaScript test or fixture of the wrap in the repository (spec `:1006`, `:1117`). The
  generated program of "Verification" is uncommitted one-off evidence for the host tool.
- A verifier rule for `guard.ctor` keys; the lowering refuses (Task 2, design note).

## Global constraints

- Red test first, in its own commit, shown failing for the stated reason; then the fix.
- **The `guard.ctor` refusal (site 3) never lands, and is never verified, without the builder
  fixes (sites 5 and 6).** They are one commit (Task 2.2). A tree with the refusal and an
  unchecked hint would turn every standalone constructor with an unrepresentable id into a
  `BUG:` decline. This is about the unmutated candidate only: mutant M12 deliberately
  restores the hint on top of the refusal, and its failing run is evidence, not a tree to
  ship or to verify as K.
- **Scratch edits never reach a commit.** Mutants and the `K-ENTRY` print are applied to the
  working tree, built, and reverted with `git checkout -- <file>`; `git diff --quiet; echo
  "exit $?"` must print 0 after each scratch build and again before every commit. Task 2
  edits `nightmonkey/src/main.rs` for real, so check its staged diff line by line there.
- No amend, no force-push, no `--no-verify`. Do not push until the review loop says so
  (org.md "Review before you push"). Before opening the PR, search open and closed issues and
  PRs again (`gh api 'repos/YurtOS/nightmonkey/pulls?state=all&per_page=100'`; `gh` porcelain
  is blocked in this environment); none touched these files when this plan was written.
- A zero-test run is not a pass: every command below names the totals to read.
- Growth past about 2x of the estimate (40-60 production lines) is a design signal: tell the
  user before continuing (org.md "Proportion").
- Commit trailer: the attribution lines the session specifies.

## The function

```rust
/// The early key of layout `layout_id`: what a class word carries in its
/// 12-bit key field (`EARLY_KEY_SHIFT`, `EARLY_KEY_MAX`) while an object is
/// under construction for that layout. `None` for an id whose key does not
/// fit the field. The only conversion from a layout id to an early key: a
/// caller that gets `None` produces no keyed word, no keyed stamp arm, no
/// `guard.ctor`, no hint and no constructing type for the id (D10).
pub fn early_key(layout_id: u32) -> Option<u32> {
    (layout_id < EARLY_KEY_MAX).then(|| layout_id + 1)
}
```

Total over `u32`: the comparison comes before the addition, so `u32::MAX` gives `None` and
nothing can overflow (ids are at most `LayoutKey::LIMIT - 1 = 0x7FFE` in practice,
`compiler/src/ids.rs:132`, but `LayoutKey::new` does not enforce it and the function is
`pub`). It returns the unshifted key (`1..=0x0FFF`); a site that needs the field value writes
`k << EARLY_KEY_SHIFT`.

## Sites (all found at `bf5cae7`; command and classification)

Commands used, from the worktree root:

```sh
grep -rn 'EARLY_KEY\|early_stamp_word\|<< 18\|>> 18\|0x0FFF\|0xFFF\b' --include='*.rs' compiler/src nightmonkey/src snapshot/src guest wasm-jit-runner
grep -rn 'layout_id + 1\|GuardCtor\|ctor_hint\|Ty::Ctor(\|ctor_of_word' --include='*.rs' compiler/src nightmonkey/src
grep -rn 'EarlyKey\|>> 18\|<< 18\|0x0FFF\|0x3FFC0000' runtime shell
```

Re-run them before Task 1 and before the PR is opened, and **classify every hit**: a
conversion site, a derived producer, a decode, an identity use, or neither (a declaration
such as `EARLY_KEY_MAX` itself at `mir/abi.rs:94`, an import, a mask, a comment). A missed
site is a hit that converts a layout id to an early key, or produces a hint, a `guard.ctor`
or a constructing type, and is in none of the four tables below; a hit of another class is
not. Comments are not sites: at `bf5cae7` the
`layout_id + 1` pattern also matches the comments at `compiler/src/wasm/mod.rs:1264` and
`compiler/src/wasm/translate.rs:1451`, and `EARLY_KEY` matches the comment at
`compiler/src/likelier/emit.rs:419`.

**Seven places convert an id to a key, not five.** The spec's five are right; two more hold
their own copy of the rule and are correct today (spec delta 1). All seven delegate.

| # | Site | Today | Change |
|---|---|---|---|
| 1 | allocation word: `early_stamp_word`, `mir/stamp.rs:22-31`, called from `construct_alloc_word` `:54-59` with `si.layout_id + 1` | checks the range itself (`:26-30`) | takes `layout_id`; the key comes from `early_key`; `None` gives the keyless word, as today |
| 2 | inline first stamp: `ctor_stamp_inline`, `mir/lower/stamps.rs:10-93`; the constant at `:29` (`(layout + 1) << EARLY_KEY_SHIFT`), the arms at `:30-37`. Reached from `ctor.stamp` (`exact = false`) and `ctor.publish` (`exact = true`), `mir/lower/inst_calls.rs:206-211` | shifts unchecked | `early_key(layout)`. `None` and `exact`: return before emitting anything. `None` and not `exact`: the keyless arm only (`key == 0`). `Some`: as today, same operators in the same order |
| 3 | `guard.ctor`: `mir/lower/inst_construct.rs:199-226`; the constant at `:210-215` | shifts unchecked | `early_key(key.get())`, else `Err("BUG: guard.ctor of a layout with no early key")` before any operator is emitted |
| 4 | inline restamp: `restamp`, `mir/lower/stamps.rs:457-534`; the loop at `:484-488` over the target (`layout + 1`) and the nonzero prefixes (already `id + 1`) | shifts each unchecked | every key in the loop comes from `early_key` (target: `early_key(layout)`; prefix `p`: `early_key(p - 1)`); a `None` is dropped from the comparison. The `key == 0` term (`:483`), the `already` test (`:471-472`), the stored identity (`:514`) and the helper's arguments (`:525-529`) are unchanged: they are unshifted ids |
| 5 | standalone constructor hint: `guard_this_layout`, `mir/build/guards.rs:169-187`; the insert at `:184` | no range test | the hint is given only if `early_key(key).is_some()` (tested before `ctor_layout`) |
| 6 | inlined `new`: `ctor_of_word`, `mir/build/ctors.rs:190-206`; `:194` masks with the literal `0xFFF`, `:201` compares `early != key + 1` | correct: it reads the allocation word, which site 1 checks, and a 12-bit field can never equal an unrepresentable `key + 1` | `& EARLY_KEY_MAX` and `early_key(key) != Some(early)`. Same result for every input (proof in Task 2) |
| 7 | snapshot tool, ctor-nslots key half: `nightmonkey/src/main.rs:682-693` | its own copy of the range test (`:689-693`) | `.map_or(0, \|si\| night_compiler::wasm::stamp::early_key(si.layout_id).unwrap_or(0))`; needs `pub use super::mir::stamp::early_key;` in `pub mod stamp` (`compiler/src/wasm/mod.rs:32-43`, beside `SLOTS`). `pub use mir::abi::EARLY_KEY_MAX;` at `:26` then has no user outside the crate and becomes a private `use` (`:1275-1280` still need the name). Same value for every input |

**Derived producers (no conversion of their own; they carry a key that came through 5 or 6).**

| Producer | Where the key comes from |
|---|---|
| `Ty::Ctor` at a callee's entry, `mir/build/entry.rs:352-353` (`this_ctor`) | the caller's `Ty::Ctor` (`mir/build/op_calls.rs:122-127`) or `ctor_of_word` (`mir/build/calls/inline.rs:280-283`) |
| `new_this.init` and its `Ty::Ctor`, `mir/build/calls/inline.rs:216-236` | `ctor_prefill` (`mir/build/ctors.rs:458-469`), which starts with `ctor_of_word` |
| `guard.ctor` built at `mir/build/calls/inline.rs:291-296` | `ctor_of_word` at `:280` |
| `guard.ctor` built at `mir/build/ctors.rs:282-288` (`ctor_set`) and `:439-445` (`ctor_reguard`) | `ctor_hint` or a `Ty::Ctor` slot |
| `guard.ctor` built at `mir/build/guards.rs:651-655` | a `Ty::Ctor` in a block signature |
| `ctor_hint` inserts: `mir/build/exits.rs:15-17`, `mir/build/ctors.rs:371-375` (`ctor_pass`), `:414-418` (`ctor_after`, from a callee's `this_out`, itself a `Ty::Ctor`, `:394-396`) | an existing `Ty::Ctor` |
| `init_field`, `publish_layout` (`mir/lower/props.rs:652-664`, `mir/lower/inst_construct.rs:228-250`) | a `constructing(n)` type, which only `guard.ctor`, `new_this.init` and `new_object` give (`mir/ops/signature.rs:418-431`, `:1023-1032`, `:1210-1225`); `new_object` is built nowhere (`grep -rn 'Opcode::NewObject' compiler/src`: two match arms, no constructor) |

So the builder has exactly two roots of a hint or a constructing type, sites 5 and 6, and
every `guard.ctor` the builder emits carries a key that passed one of them. Site 3 is the
backstop for a `guard.ctor` that did not come from the builder (MIR text, a future producer).

**Not conversions: a word is decoded and compared in unshifted id space (unchanged).** A
decoded key is at most `0x0FFF` and is compared with an identity `id + 1`, so it cannot alias:
`mir/lower/stamps.rs:186-192` and `:263-269` (`keep_types`, `vouch_types`),
`mir/lower/props.rs:588-596`, `baseline/codegen/stamps.rs:28-34`, the mask constant of
`guard.ctor` (`inst_construct.rs:209`), `runtime/NightRuntime.cpp:2311`, `:2426`, `:5649`,
`:5689`; `NightRuntime.cpp:3583` and `:3595` compare a word's key field with the same word's
earlier value.

**Not conversions: `id + 1` used as a stamped identity, never shifted into the key field
(unchanged).** These are hits of the `layout_id + 1` grep and of a search for `+ 1)` near a
layout id; none builds an early key: the class list of `mir/build/props.rs:166`; the store
mask of `mir/build/ctors.rs:321`; the literal stamp of `mir/build/op_objects.rs:33`; the
stored identity of the inline stamp and restamp, `mir/lower/stamps.rs:79` and `:471`;
`publish_layout`'s, `mir/lower/inst_construct.rs:247`; the snapshot-object stamp of
`nightmonkey/src/main.rs:576`; `restamp_args` (`mir/stamp.rs:170-187`) and the baseline
stamps (`baseline/codegen.rs:229-245`), which pass unshifted ids to the C++ helpers. (The
`+ 1` at `mir/stamp.rs:56` is site 1's argument and goes away with it.) The warning at
`compiler/src/wasm/mod.rs:1275-1282` only reports the count.

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Entry paths that delegate |
|---|---|---|
| "The early key of a layout id, and whether it has one" | `early_key`, `compiler/src/wasm/mir/stamp.rs` (new) | allocation word, both tiers (`typed_alloc_word` -> `construct_alloc_word` -> `early_stamp_word`; MIR `new`, baseline `codegen/op_control.rs:85`); `ctor.stamp` and `ctor.publish` (-> `ctor_stamp_inline`); `restamp`, target and each prefix (deleg, arg and local restamps all reach `Lower::restamp` through `Opcode::Restamp`, `mir/lower/inst_control.rs:40`); `guard.ctor` lowering; the standalone hint; `ctor_of_word` (inlined `new`, `new_this.init`); the snapshot tool's ctor-nslots key |
| "No constructing type without a representable key" | the two builder roots, `guard_this_layout` and `ctor_of_word`, both through `early_key`; `guard.ctor` lowering refuses anything else | every derived producer in the table above |
| The key field's position and width | `EARLY_KEY_SHIFT`, `EARLY_KEY_MAX`, `mir/abi.rs:93-94` (existing) | `early_key` (width); sites 1-4 (shift) |

A narrow rule for the PR description (it is about the key field only, not about every
`id + 1`): after K, `grep -rn '<< EARLY_KEY_SHIFT' compiler/src` shows a shift only of a value
bound from `early_key` (sites 1-4) or of `EARLY_KEY_MAX` (masks); `grep -rn '0xFFF\b'
compiler/src/wasm/mir` is empty; and `grep -rn 'EARLY_KEY_MAX' nightmonkey/src` is empty.

## File structure

- `compiler/src/wasm/mir/stamp.rs`: `early_key`; `early_stamp_word` uses it; a `#[cfg(test)]`
  module with the boundary test.
- `compiler/src/wasm/mir/lower.rs`: `use crate::wasm::mir::stamp::early_key;` (the `lower/*.rs`
  files see it through `use super::*`).
- `compiler/src/wasm/mir/lower/stamps.rs`, `lower/inst_construct.rs`: sites 2, 4, 3.
- `compiler/src/wasm/mir/build/guards.rs`, `build/ctors.rs`: sites 5, 6 (full path
  `crate::wasm::mir::stamp::early_key`, as `ctors.rs:21` does for `typed_keep_bits`).
- `compiler/src/wasm/mod.rs`: the re-export in `pub mod stamp`. `nightmonkey/src/main.rs`:
  site 7.
- `compiler/src/wasm/translate.rs`, `mod tests` (`:2913`): the lowering and builder tests,
  next to the harness they need (`module_with_helpers` `:3067`, `empty_ctx` `:2924`, `script`
  `:4263`, `lower_mir_text_atoms` `:5143`). No new test file.

## Test helpers (Task 1, red commit; test-only, in `translate.rs` `mod tests`)

The lowering and builder calls below were compiled and run as an uncommitted prototype at
`bf5cae7`; the red values are that prototype's numbers, or, where marked "computed", follow
from the unchecked shift in 32 bits.

```rust
/// Lower `mm.funcs[0]` into `m` (shared across calls: a fresh module costs
/// about 1 ms, a lowering 0.15 ms).
fn lower_mir_into(
    m: &mut Module<'static>,
    helpers: Helpers,
    mm: &crate::mir::Module,
) -> Result<waffle::FunctionBody, String> {
    use crate::wasm::baseline::layout::FrameLayout;
    let f = &mm.funcs[0];
    let layout = FrameLayout::full(f.frame.formals, f.frame.locals);
    let mut atoms = AtomTable::new(Names::default());
    crate::wasm::mir::lower::lower(
        m, helpers, mm, &mut atoms, f, layout,
        Default::default(), Default::default(), Default::default(), Default::default(),
    )
    .map(|l| l.body)
}

fn i32_const(body: &waffle::FunctionBody, v: Value) -> Option<u32> {
    match &body.values[body.resolve_alias(v)] {
        waffle::ValueDef::Operator(Operator::I32Const { value }, ..) => Some(*value),
        _ => None,
    }
}

/// `c` of every `i32.eq(i32.and(_, mask), c)` in a body, sorted. A
/// comparand that is not a constant is a test failure, not a skip.
fn masked_eq_consts(body: &waffle::FunctionBody, mask: u32) -> Vec<u32> { /* as prototyped */ }

/// How many `i32.store` a body has (the stamp's write of the class word).
fn i32_stores(body: &waffle::FunctionBody) -> usize { /* as prototyped */ }
```

`masked_eq_consts` walks `body.values.entries()`, matches `ValueDef::Operator(Operator::I32Eq,
args, _)`, reads `body.arg_pool[*args]`, requires operand 0 to be an `I32And` whose operand 1
is the constant `mask`, and pushes `i32_const(operand 1).expect("a constant comparand")`.
**Keyed arms** of an inline stamp or restamp are `masked_eq_consts(body, 0x3FFC_0000)` (the
key field, `lower/stamps.rs:27-30`, `:481-486`). The **`guard.ctor` comparand** is
`masked_eq_consts(body, 0xBFFE_FFFF)` (sentinel, key field, SLOTS, the 16 field bits: the
mask of `inst_construct.rs:207-209` without `types`).

**Reporting rule for every test below (round 1, item 4).** A test does not stop at its first
failing sample. It collects one line per failing sample, `<op> k=<hex>: got <hex list>,
want <hex list>` (for `guard.ctor`: `lowered, comparand <hex>`), and ends with
`assert!(failures.is_empty(), "{}", failures.join("\n"))`. So a mutant's run shows what it
emits at the aliasing samples `0x4000` and `0x4001` (and `0x2000`, `0x2001` for
`guard.ctor`), not only that `0x1000` failed.

MIR text used (parses and lowers today), one op per function:

```text
func @s1 (formals=0, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s1)}, v1: val):
  ctor.stamp v1 <id>, 1, 131072        ; or: ctor.publish v1 <id>, 1, 131072 / restamp v1 0
  return v1
}
```

`131072` is `CLASS_WORD_SLOTS`. The parser does not read a restamp table (PR T adds that), so
a restamp test pushes its row onto `mm.restamps` after parsing: `[layout id, 1, 0x20000,
p1, p2, p3, p4]`, prefixes as `id + 1`, `0` for none (`mir/stamp.rs:166-187`). The
`guard.ctor` function (Task 2):

```text
b0(v0: obj{Function(s1)}, v1: val):
  guard.unbox.obj v1 -> ok b1(v2: obj), fail b9
b1(v2: obj):
  guard.ctor v2 L<id>, 0 -> ok b2(v3: obj{L<id> slots constructing(0)}), fail b9
b2(v3: obj{L<id> slots constructing(0)}):
  return v1
b9:
  exit pc=0 this=v1 args=[] locals=[] rval=v1 stack=[]
```

Throughout, `k = id + 1`. **Samples:** `K_OK = 0x0FFF`;
`K_BAD = [0x1000, 0x2000, 0x2001, 0x4000, 0x4001]` (spec `:979-980`).

---

### Task 1: `early_key`; the allocation word, the inline stamp, the inline restamp

**Files:** `compiler/src/wasm/mir/stamp.rs`, `mir/lower.rs`, `mir/lower/stamps.rs`,
`compiler/src/wasm/translate.rs` (tests).

**1.1 Failing tests (commit `test: keyed stamp arms of unrepresentable layout ids (red) (#53)`).**
Four tests in `translate.rs` `mod tests`:

| Test | Asserts | Today |
|---|---|---|
| `early_key_alloc_word` | through `construct_alloc_word(&ctx, Some(sid), site)` with `stamp_ctors_in = {sid: StampCtorIn { layout_id: k - 1, masks: [Claim::NONE], ranges: [None], .. }}`: `K_OK` gives `SENTINEL \| SLOTS \| (0x0FFF << 18)` = `0xBFFE_0000`; each `K_BAD`, and every `k` in `0x1000..=0x7FFF`, gives the keyless `SENTINEL \| SLOTS` = `0x8002_0000` | **passes** (site 1 already checks). A characterization test: it pins site 1 before its range test moves into `early_key`; mutants M1 and M11 show it can fail |
| `early_key_inline_stamp` | `K_OK`: `ctor.stamp` arms `[0, 0x3FFC_0000]`, `ctor.publish` arms `[0x3FFC_0000]`, one store each (positive control). Each `K_BAD`: `ctor.stamp` arms exactly `[0]` with one store (a named row keeps its keyless arm); `ctor.publish` arms `[]` and **no** store (the exact arm is not emitted, and is not replaced by the keyless one) | fails at all five `K_BAD`, both ops |
| `early_key_inline_restamp` | positive control: target `K_OK`, prefix `[2]`: arms `[0, 0x8_0000, 0x3FFC_0000]`. (a) prefix-only: target `k = 5`, prefixes `[0x4001, 3]`: arms exactly `[0, 0xC_0000, 0x14_0000]`, so not key 1's constant `0x4_0000`. (b) each `K_BAD` as the target with prefix `[2]`: arms exactly `[0, 0x8_0000]` (the keyless term and the representable prefix stay; nothing for the target) | fails at (a) and at all five of (b) |
| `early_key_every_k_lowering` | the property, for every `k` in `0x1000..=0x7FFF` (28,672 values), one shared module, **one function per op** so each op is attributable: `ctor.stamp` has arms exactly `[0]` and one store; `ctor.publish` has no arm and no store; `restamp` (target `k`, prefix `[2]`) has arms exactly `[0, 0x8_0000]`. So the input id contributes no keyed arm, and what remains (the keyless arms, the supplied representable prefix) is checked positively, as spec `:983-992` requires. On failure it reports, per op, the number of failing `k`, the first failing `k` with its arms, and the arms at `0x4000`, `0x4001`, `0x6000`, `0x6001`, `0x7FFF` | fails for every `k`, all three ops |

Command and predicted red output:

```sh
cd /home/user/nightmonkey/.worktrees/pr-k
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tee /tmp/k-t1-red.log | tail -60; echo "exit ${PIPESTATUS[0]}"
```

- `early_key_alloc_word ... ok`
- `early_key_inline_stamp ... FAILED`, ten lines (prototype values):

  | `k` | `ctor.stamp` got (want `[0]`) | `ctor.publish` got (want `[]`, 0 stores) |
  |---|---|---|
  | `0x1000` | `[0, 40000000]` | `[40000000]`, 1 store |
  | `0x2000` | `[0, 80000000]` | `[80000000]`, 1 store |
  | `0x2001` | `[0, 80040000]` | `[80040000]`, 1 store |
  | `0x4000` | `[0, 0]` | `[0]`, 1 store: the exact arm matches a keyless word |
  | `0x4001` | `[0, 40000]` | `[40000]`, 1 store: key 1 |

  (The first three can never match under the mask `0x3FFC_0000`; the last two alias.)
- `early_key_inline_restamp ... FAILED`, six lines: (a) got `[0, 40000, c0000, 140000]`
  (prototype; `40000` is key 1, the false arm); (b) `0x1000` `[0, 80000, 40000000]`,
  `0x2000` `[0, 80000, 80000000]`, `0x2001` `[0, 80000, 80040000]`, `0x4000`
  `[0, 0, 80000]` (computed), `0x4001` `[0, 40000, 80000]` (prototype).
- `early_key_every_k_lowering ... FAILED`: `ctor.stamp: 28672 of 28672 fail, first k=0x1000
  got [0, 40000000]`; `ctor.publish: 28672 of 28672`, first `[40000000]`; `restamp: 28672 of
  28672`, first `[0, 80000, 40000000]`; then the five named samples per op.
- `test result: FAILED. 1 passed; 3 failed; 0 ignored; 0 measured; 130 filtered out`; exit 101.

The base has 130 `night-compiler` lib tests, all passing (measured at `bf5cae7`). A red run
with any other split (0 tests, 4 failed, a compile error) is not the predicted red: stop.

**1.2 The change (commit `fix: one early_key for layout ids; no keyed stamp arm for an unrepresentable id (#53)`).**

- `mir/stamp.rs`: add `early_key` above `early_stamp_word` (`:22`). `early_stamp_word` takes
  `layout_id`; its body becomes `CLASS_WORD_SENTINEL | validity | early_key(layout_id).map_or(0, |k| k << EARLY_KEY_SHIFT)`;
  the caller at `:56` passes `si.layout_id`. In its doc comment, the sentence at `:15-17`
  ("so SLOTS must not be seeded") is replaced by what the code does (SLOTS is seeded on the
  keyless word, as `:69-74` explains), and the stale reference to `translate.rs` at `:12` is
  dropped (spec delta 5). Add the unit test below.
- `mir/lower/stamps.rs`, `ctor_stamp_inline`: before `let done = ...` (`:18`),
  `let mine = early_key(layout); if exact && mine.is_none() { return; }`. At `:29-37`: the
  `mine` constant and the `ours` comparison are emitted only for `Some(k)` (`k << EARLY_KEY_SHIFT`),
  in today's position; `owned` is `ours` when exact, `none | ours` when `Some` and not exact,
  `none` alone when `None`. The doc comment (`:6-9`) gains one sentence on the `None` case.
- `mir/lower/stamps.rs`, `restamp` (`:484-488`): the loop iterates
  `once(layout).chain(prefixes.iter().filter(|&&p| p != 0).map(|&p| p - 1)).filter_map(early_key)`
  and shifts each `k`. Comment: an unrepresentable key is dropped, not shifted.
- `mir/lower.rs`: the `use`.

**Unit test added in this commit** (`mir/stamp.rs`, `mod tests`, `early_key_boundaries`):
`early_key(0) == Some(1)`, `early_key(0x0FFE) == Some(0x0FFF)`, `early_key(0x0FFF) == None`,
`early_key(u32::MAX) == None` (no overflow panic in a debug build), `None` for each
`K_BAD - 1` and for every id in `0x0FFF..=0x7FFE`, and `Some(id + 1)` for every id below
`0x0FFF`. It cannot be committed red: the function does not exist before this commit
(spec delta 7). Mutants M1-M3 and M3b show it can fail.

**1.3 Green.**

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tail -12; echo "exit ${PIPESTATUS[0]}"
cargo test -p night-compiler --lib --locked 2>&1 | grep -E '^test result'; echo "exit ${PIPESTATUS[0]}"
```

Read `5 passed; 0 failed` with `130 filtered out`, then `135 passed; 0 failed`. The prototype
lowered 28,672 functions in 4.3 s (debug build, shared module), so the property test should
take about 13 s.

**1.4 Mutants (each applied alone, uncommitted, the filter command re-run, then reverted
with `git checkout -- <file>`; the PR records, per mutant, the failing tests and the lines
they print for the aliasing samples).**

| Mutant | Must go red, and what the report must show |
|---|---|
| M1 `early_key` without the range test (`Some(layout_id + 1)`) | all five. `early_key_alloc_word` fails at `0x1000` (bit 30, RANGES: `c0020000`), `0x2001` and `0x4001` (key 1: `80060000`) **only**: at `0x2000` the shift gives bit 31, which the sentinel already sets, and at `0x4000` it gives 0, so both produce the expected keyless word `80020000` and do not kill. In its every-`k` part 28,669 of 28,672 fail (the survivors are `0x2000`, `0x4000`, `0x6000`). The stamp and restamp lines of 1.1 reappear at all five samples. `early_key_boundaries` fails at its first unrepresentable case, `early_key(0x0FFF)` giving `Some(0x1000)`; that is the failure credited to M1 (the run stops there and prints no overflow panic; M3b covers the overflow path) |
| M2 `<` replaced so `0x0FFF` is lost (`layout_id + 1 < EARLY_KEY_MAX`) | `early_key_boundaries` and every `K_OK` control |
| M3 one too many (`layout_id <= EARLY_KEY_MAX`) | `early_key_boundaries` and every test at `k = 0x1000` only |
| M3b the addition before the comparison (`Some(layout_id + 1).filter(..)`) | `early_key_boundaries` at `u32::MAX` (overflow panic, debug build). The four lowering tests stay green: this is why the case exists |
| M4 site 2 shifts unchecked again (`self.i32c((layout + 1) << EARLY_KEY_SHIFT)`, no early return) | `early_key_inline_stamp`, `early_key_every_k_lowering`. The report shows `0x4000` -> `[0]` on `ctor.publish` (key 0 on the exact arm) and `0x4001` -> `40000` (key 1): the aliasing kills. At `0x1000`, `0x2000`, `0x2001` the test asserts the fix's behaviour and is not claimed as mutant-killing by aliasing (spec `:999-1002`) |
| M5 `ctor.publish` falls back to the keyless arm for `None` (no early return, `owned = none`) | `early_key_inline_stamp`, the property (`ctor.publish`: arms `[0]`, one store, at every `K_BAD`) |
| M6 `ctor.stamp` returns early for `None` whatever `exact` is | `early_key_inline_stamp`, the property (`ctor.stamp`: no arm, no store) |
| M8 site 4 checks the target, shifts prefixes unchecked (the spec's prefix-only mutant, `:1003-1005`) | `early_key_inline_restamp` (a) only: got `[0, 40000, c0000, 140000]`. (b) and the property stay green, which is why (a) exists |
| M9 site 4 checks prefixes, shifts the target unchecked | `early_key_inline_restamp` (b) at all five samples (from `0x1000`: `[0, 80000, 40000000]`), with `0x4001` -> `[0, 40000, 80000]` and `0x4000` -> `[0, 0, 80000]` shown as the aliasing ones; the property's `restamp` line |
| M10 site 4 drops every prefix when the target is `None` | `early_key_inline_restamp` (b), the property (the arm `80000` is missing) |
| M11 site 1 shifts unchecked (`(layout_id + 1) << EARLY_KEY_SHIFT`) | `early_key_alloc_word`, at `0x1000`, `0x2001`, `0x4001` and not at `0x2000`, `0x4000`, as for M1; no other test |

---

### Task 2: the builder roots, the `guard.ctor` refusal, the tool

**Files:** `compiler/src/wasm/mir/build/guards.rs`, `mir/build/ctors.rs`,
`mir/lower/inst_construct.rs`, `compiler/src/wasm/mod.rs`, `nightmonkey/src/main.rs`,
`compiler/src/wasm/translate.rs` (tests).

**2.1 Failing tests (commit `test: no constructing hint or guard.ctor for an unrepresentable layout id (red) (#53)`).**

`early_key_standalone_hint`, through the builder's entry point
`crate::wasm::mir::build::build(&ctx, &names, ScriptId::new(0), &s, false)` (`mir/build.rs:495`):

- script: `function C() { this.a = 1 }` as bytecode
  `FunctionThis; One; StrictSetProp 0; Pop; RetRval`, `gcthings = [SourceObjectId::new(0)]`,
  `Source.objects = [SourceObject::String("a")]` (the shape of
  `property_ic_compiles_and_validates`, `translate.rs:5946-5967`);
- `names.intern_str("a")`; `stamp_ctors_in = {ScriptId(0): StampCtorIn { cell_addr: 0,
  layout_id: k - 1, fields: [a], masks: [Claim::NONE], ranges: [None], prefix_keys: [],
  ext_bound: 0, closable: false }}`, the rest `..empty_ctx(..)`;
- the built function is printed with `print_module` (after `mm.funcs.push(f)`).

Assertions: `K_OK`: the text contains `guard.ctor v`, `init_field` and `constructing(`
(positive control; prototype output: `guard.ctor v8 L4094, 0 -> ok b5(v9: obj{L4094
constructing(0)})`, then `init_field`, then `publish_layout`). Each `K_BAD`, and every `k` in
`0x1000..=0x7FFF`: the text contains none of `guard.ctor`, `init_field`, `constructing(`,
`publish_layout`; it does contain `ctor.stamp v`, the named row's exit stamp
(`mir/build/ctors.rs:9-25`), whose lowering Task 1 covers, and the module has no layout row
for the id. The two assertions about what the fixed builder does emit (no layout row,
`ctor.stamp` present) are predicted from the code and were not prototyped, because they need
the fix; if the fixed builder gives something else there, read why before changing the
assertion.

`early_key_guard_ctor`, through `lower_mir_into`:

- `K_OK`: lowers, and the `guard.ctor` comparand is `[0xBFFE_0000]` (sentinel, key `0x0FFF`,
  SLOTS).
- Each `K_BAD`, and every `k` in `0x1000..=0x7FFF`: `lower` returns `Err`, and the text is
  exactly `BUG: guard.ctor of a layout with no early key`. The `BUG:` marker is asserted
  because the strict lanes depend on it (design note below). If a failed `lower` leaves the
  shared module unusable for the next call, use a fresh module every 1,024 values.

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tee /tmp/k-t2-red.log | tail -40; echo "exit ${PIPESTATUS[0]}"
```

Predicted red:

- `early_key_standalone_hint ... FAILED`: one line per `K_BAD` (`standalone hint k=0x1000:
  guard.ctor, init_field, constructing( emitted`, and the same for the other four;
  prototype: the hint is given for every id tried) and `every k: 28672 of 28672 fail`.
- `early_key_guard_ctor ... FAILED`, five lines (prototype values):
  `k=0x1000 lowered, comparand c0020000` (bit 30: can never pass);
  `k=0x2000 lowered, comparand 80020000` (**the keyless constant**);
  `k=0x2001 lowered, comparand 80060000` (**key 1's constant**);
  `k=0x4000 lowered, comparand 80020000`; `k=0x4001 lowered, comparand 80060000`;
  and `every k: 28672 of 28672 lowered`.
- `test result: FAILED. 5 passed; 2 failed; ... 130 filtered out`; exit 101.

28,673 builds and prints took 5.4 s in the prototype.

**2.2 The change, one commit (`fix: no hint or guard.ctor without an early key; builder roots and the snapshot tool use early_key (#53)`).**

- `mir/build/guards.rs:181`: `if crate::wasm::mir::stamp::early_key(key).is_some() && self.ctor_layout(key).is_some() {`.
- `mir/build/ctors.rs:194`: `& crate::wasm::mir::abi::EARLY_KEY_MAX`; `:201`:
  `if crate::wasm::mir::stamp::early_key(key) != Some(early) {`.
  **Equivalence:** `early <= 0x0FFF` by the mask. If `key + 1 <= 0x0FFF`, `early_key(key)` is
  `Some(key + 1)` and both forms test `early != key + 1`. If `key + 1 > 0x0FFF`, the old form
  is true (a 12-bit value differs from a larger one) and the new form is `None != Some(_)`,
  true. In the `None` arm of `:197-200`, `key = early - 1`, so both are false.
- `mir/lower/inst_construct.rs`, `GuardCtor` (`:199-217`): first statement
  `let k = early_key(key.get()).ok_or("BUG: guard.ctor of a layout with no early key")?;`
  and `k << EARLY_KEY_SHIFT` at `:212`.
- `compiler/src/wasm/mod.rs`, in `pub mod stamp` (`:32-43`): `pub use super::mir::stamp::early_key;`.
  At `:26`, `pub use` becomes `use`: after site 7 nothing outside the crate names
  `EARLY_KEY_MAX` (`grep -rn EARLY_KEY_MAX nightmonkey snapshot guest wasm-jit-runner` is then
  empty).
- `nightmonkey/src/main.rs:682-693`: `let key = env.stamp_ctors_tx.get(&script).map_or(0, |si| night_compiler::wasm::stamp::early_key(si.layout_id).unwrap_or(0));`,
  the `if key <= EARLY_KEY_MAX` block removed. The comment at `:685-688` is rewritten in the
  same edit: an id with no early key gets a zero key half (the object is then allocated
  keyless, sized, **with SLOTS seeded**, as site 1 does); the words "SLOTS-unseeded" go
  (spec delta 5). **Equivalence:** `(id + 1 <= MAX) ? id + 1 : 0` in both forms.

**Design note, `guard.ctor` and `BUG:`.** The spec says no `guard.ctor` is produced; it does
not say what the lowering does if one arrives. It returns an error, an assertion on a
violated invariant and not a recovery path (org.md "KISS"); a guard lowered as "always
fails" would hide a builder bug as a slow program. The text must start with `BUG:`. A
lowering error becomes a MIR decline and the script falls back to baseline
(`mir/mod.rs:216-219`, `wasm/mod.rs:1807-1824`); the strict coverage gate fails a run only
for a decline whose reason contains `BUG:` (`TierStatus::is_gap`, `wasm/tier.rs:76-83`).
Without the marker, a builder that still produced such a guard would pass every strict lane
on baseline code. With it, `--strict-coverage` fails. Existing lowering assertions without
the marker (`"lowering: init_field without a layout claim"`, `props.rs:663`) are not changed
here.

**What tests which site.** Sites 3 and 5 have the red tests. Site 6 is a behaviour-preserving
rewrite of correct code with no cheap Rust test (it needs an inlined `new` across two
scripts with a `Source`): its evidence is the equivalence above, mutant M14 in the identity
check on a named fixture, and the whole-file identity result. Site 7 is a behaviour-preserving
rewrite inside the tool's `main`: its evidence is the equivalence above and the **direct check
of the packed entries** in "Verification", at their guest-memory addresses and joined by script, with mutants M16 and M17. No production
abstraction is added for either.

**2.3 Green.**

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tail -12; echo "exit ${PIPESTATUS[0]}"
cargo test -p night-compiler --lib --locked 2>&1 | grep -E '^test result'; echo "exit ${PIPESTATUS[0]}"
```

Read `7 passed; 0 failed` with `130 filtered out`, then `137 passed; 0 failed`.

**2.4 Mutants.**

| Mutant | Must go red, and what the report must show |
|---|---|
| M7 site 3 shifts unchecked again: **remove the refusal** and write `(key.get() + 1) << EARLY_KEY_SHIFT` (leaving the refusal in place would not be this mutant) | `early_key_guard_ctor`: all five `K_BAD` lower, and the report shows comparand `80020000` at `0x2000` and `0x4000` (the keyless constant) and `80060000` at `0x2001` and `0x4001` (key 1's): the aliasing kills. `0x1000` (`c0020000`) asserts the fix's behaviour only |
| M7b the refusal without the marker (`"lowering: guard.ctor ..."`) | `early_key_guard_ctor` (the exact-text assertion) |
| M12 site 5 without the `early_key` test | `early_key_standalone_hint` at all five `K_BAD`. The guard it would build aliases at `0x2000`, `0x4000`, `0x2001`, `0x4001` by M7's constants (spec `:996-998`); with site 3 in place the same mutant also turns the generated program of "Verification" into a `BUG:` decline |
| M13 site 5 never hints (`false &&`) | `early_key_standalone_hint`, `K_OK` control |
| M14 site 6 always returns `None` | no Rust test; identity check, control (iv) |
| M15a site 2 small-id constant (`(k ^ 1) << EARLY_KEY_SHIFT` in `ctor_stamp_inline`) | in Rust only `early_key_inline_stamp`, its two `K_OK` assertions: `ctor.stamp` got `[0, 3ff80000]` want `[0, 3ffc0000]`; `ctor.publish` got `[3ff80000]`. Identity check, control (iii) |
| M15b site 3 small-id constant (`(k ^ 1) << EARLY_KEY_SHIFT` in `GuardCtor`) | in Rust only `early_key_guard_ctor`, its `K_OK` comparand: got `bffa0000` want `bffe0000`. Identity check, control (iii) |
| M15c site 4 small-id constant (`(k ^ 1) << EARLY_KEY_SHIFT` in the restamp loop) | in Rust `early_key_inline_restamp`: the `K_OK` control (got `[0, c0000, 3ff80000]` want `[0, 80000, 3ffc0000]`), and (a), (b) through their representable keys; `early_key_every_k_lowering`'s `restamp` line (the prefix arm `80000` becomes `c0000`). Identity check, control (iii) |
| M16, M17 site 7: zero key half; unchecked conversion | the packed-entry verifier, steps 4 and 5 of "Verification" (which entries fail is stated there) |

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM; one heavy job at a time, `-j4`. Every command prints its own exit
status; with a pipe, `set -o pipefail` or `${PIPESTATUS[0]}`.

**Disk.** 19 GB is free now (the coordinator removed PR H's leftover build directories). A
debug `cargo test --workspace` plus clippy leaves about 6 to 8 GB in the worktree's
`target/`; a CMake build directory is 1.9 GB; the cargo-built host tools of the mutant
controls and of the packed-entry check share one `CARGO_TARGET_DIR` (about 1.5 GB). That fits. Keep the order anyway: Rust checks first, then the
CMake build. Check `df -h /home/user` before the CMake build and before the mutant builds;
if less than 6 GB is free, remove this worktree's own `target/` first. Never delete another
session's directory.

**Engine release and directories.** `engine/ENGINE_RELEASE` pins `engine-v161.0-5`, fetched
and verified at `/home/user/nm-engine/rel161-5`.

```sh
cd /home/user/nightmonkey/.worktrees/pr-k
R=/home/user/nm-engine/rel161-5
BASE=/home/user/nm-engine/build-prh        # the base reference, see below
B=/home/user/nm-engine/build-prk           # this branch
W=/home/user/nm-tools/wasmtime-v45.0.0-x86_64-linux/wasmtime
L=/home/user/nm-logs/pr-k; mkdir -p "$L"
```

`build-prh` cannot be reused as this branch's build directory: its `CMAKE_HOME_DIRECTORY` is
the `pr-h` worktree. It is the **base reference** instead: `pr-h`'s head `b74cc9c` has the
same tree as `bf5cae7` (`git diff --stat b74cc9c bf5cae7` is empty) and it was configured
against the same release. Confirm before relying on it, and fall back to building `bf5cae7`
in a second directory if any line fails:

```sh
git -C /home/user/nightmonkey/.worktrees/pr-h diff --quiet bf5cae7 HEAD -- . ; echo "exit $?"      # 0
git -C /home/user/nightmonkey/.worktrees/pr-h status --porcelain | wc -l                          # 0
grep -c "SPIDERMONKEY_DIST:PATH=$R/spidermonkey" "$BASE/CMakeCache.txt"                           # 1
cmake --build "$BASE" -j4 2>&1 | tail -3; echo "exit ${PIPESTATUS[0]}"                              # nothing rebuilt
```

**Rust** (all four; recheck the base before blaming a failure on K):

```sh
cargo fmt --all -- --check                                     > "$L/fmt.log" 2>&1;    echo "exit $?"
cargo check --workspace --locked                               > "$L/check.log" 2>&1;  echo "exit $?"
cargo test --workspace --locked                                > "$L/test.log" 2>&1;   echo "exit $?"
cargo clippy --workspace --all-targets --locked -- -D warnings > "$L/clippy.log" 2>&1; echo "exit $?"
grep -E '^test result' "$L/test.log"
```

Read every `test result` line as `ok`; `night-compiler`'s lib line is `137 passed; 0 failed`
(base: 130). The other lines keep the base's counts (5, 3, 0, 3, 3, 0, `0 passed ... 1
ignored`, 3, and two empty doc-test lines, measured at `bf5cae7`).

**Build:**

```sh
cmake -S . -B "$B" -DSPIDERMONKEY_DIST="$R/spidermonkey" \
  -DNIGHT_TOOLCHAIN_ROOT="$R/toolchain/clang" \
  -DNIGHT_SYSROOT="$R/toolchain/sysroot-wasm32-wasi" > "$L/configure.log" 2>&1; echo "exit $?"
cmake --build "$B" -j4 > "$L/build.log" 2>&1; echo "exit $?"
test -x "$B/bin/inproc-shell.sh" && test -f "$B/bin/js" && test -f "$B/bin/js-inproc" \
  && test -x "$B/bin/nightmonkey"; echo "exit $?"
```

**Local regressions, three lanes** (147 `.js` files under `tests/jit-test` at `bf5cae7`;
require `night tests: 147 passed, 0 failed` in each, the base's result):

```sh
scripts/run-night-tests.sh "$B"                       > "$L/night-aot.log" 2>&1;    echo "exit $?"; tail -1 "$L/night-aot.log"
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage \
  scripts/run-night-tests.sh "$B"                     > "$L/night-strict.log" 2>&1; echo "exit $?"; tail -1 "$L/night-strict.log"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"; tail -1 "$L/night-interp.log"
```

What the strict run does and does not show for K: with `--strict-coverage` a `BUG:` decline
fails the run, so a `guard.ctor` refused for a small id (a wrong boundary) is caught here.
`NIGHT_INPROC_STRICT` alone would not catch it: the function would fall back to baseline and
pass. No file in these lanes has an unrepresentable id, so they say nothing about K's new
behaviour; the Rust tests and the generated program below do.
`tests/jit-test/night/mir-ctor-init-prop.js` carries `mir-has=init_field`: it fails in the
AOT lane if the standalone hint were lost for small ids.

**jit-tests, both lanes** (about 28 minutes compiled, 5 interpreted on this machine):

```sh
NIGHT_INPROC_STRICT=1 NIGHT_OPTIONS=--strict-coverage \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-aot.log" 2>&1; echo "exit $?"
NIGHT_INPROCESS_OFF=1 \
  scripts/run-jit-tests.sh "$R/testsrc" "$B" -- --format=automation > "$L/jit-interp.log" 2>&1; echo "exit $?"
grep -E '^(Passed|Failed):|passing execution results verified' "$L/jit-aot.log" "$L/jit-interp.log"
```

Require the base totals: AOT `Passed: 14297`, `Failed: 0`; interpreter `Passed: 14453`,
`Failed: 0`; and the "passing execution results verified" counts of the base
(`/home/user/nm-logs/prh-v4-jit-*.log`: 13655 and 13809). Any difference is a bug in K or a
spec delta: stop and report, do not exclude. Scoped jstests are not required: K touches no
language semantics. Say so in the report.

**Shipping snapshot flow** (site 7 is in the snapshot tool):
`WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"` with its tier lines. It
shows the tool still produces a working module; it cannot see the key half (nothing reads
it). The packed-entry check below is what covers site 7.

### Can K change emitted code for a real program?

**By construction, no, for a module whose layout ids are all below `0x0FFF`** (every layout id
at most 4,094, so every early key at most 4,095): at each site `early_key(id)` is `Some(id + 1)`, the constant is the same
number, and the operators are emitted in the same order (site 2 keeps `km`, `key`, `mine`,
`ours`, then `z`, `none`, `or`; site 4 keeps the loop order target, then prefixes; site 3
adds no operator; sites 1, 5, 6, 7 compute the same values). **For a module that assigns a
row the layout id 4,095 or higher (early key 4,096 or higher), yes, on purpose:** such an id loses the dead or aliasing keyed
arm, the hint and the guard. The thresholds are about **assigned keys**, not a count of
constructors: `ordered_groups` gives the low keys to regions that contain a constructor row
(`likelier/emit.rs:417-424`), and such a region can also hold literal-only groups, so "a
module with N constructor layouts" is only approximately the condition.

**The identity check.** The host tool compiles a wizer snapshot to one Wasm module. Given
the **same pre-made snapshot**, its output is byte-reproducible (measured at `bf5cae7` on
`tests/jit-test/night/mir-ctor-init-prop.js`: two runs of `build-prh/bin/nightmonkey` from
one snapshot are identical byte for byte). From a `.js` input it is not always: two runs on
`tests/fixtures/snapshot-roundtrip/main.js` differed in the data section (2,333,762 against
2,333,790 bytes), because the wizened heap differs. So each input is snapshotted **once**,
and both tools compile that snapshot; the comparison is then of whole files, data section
included.

- Corpus: all 147 files under `tests/jit-test` (every one tried compiled with the host
  tool), `tests/fixtures/snapshot-roundtrip/main.js`, and the first 300 files, sorted, of
  `$R/testsrc/js/src/jit-test/tests/basic`. About 2 s per compile.
- Procedure, as an uncommitted script in the scratch directory (one-off evidence, not a
  gate): for each file `f`, `"$BASE/bin/nightmonkey" --shell "$BASE/bin/js" "$f" -o "$out/f.js.wasm"
  --keep-snapshot "$out/f.snap.wasm"`; a file whose snapshot fails is counted `no-snapshot`
  and listed. Then `"$X/bin/nightmonkey" "$out/f.snap.wasm" -o "$out/f.$X.wasm"` for `X` in
  `BASE`, `B`, recording each exit status, and `cmp`. (`|night-test| setpref` directives
  are not applied; that changes which paths a file exercises, not the comparison.)
- Eligibility, per input, from a **fresh** facts dump of the base tool on the same snapshot
  (`--dump-facts` to a path in a new empty directory; require the file and the line
  `likelier: facts dump written to <path>` from this invocation): the number of
  `class_layouts` rows is at most 4,095, their keys are exactly `0..N-1`, and the largest
  value over the `ctor_stamps`, `deleg_restamps`, `construct_site_keys` and `lit_stamps`
  lines is at most 4,094. (The facts print class keys; a `layout_id` is the key's **rank**
  among the sorted class keys, `wasm/mod.rs:1190-1196`, `:1320`. With keys exactly `0..N-1`
  rank and key are the same number, so every layout id is at most 4,094. If the keys are not
  dense, the input is not eligible by this rule: say so and compute ranks.) An input that is not eligible is outside the identity claim: name it and
  inspect its diff by hand. Report the corpus maximum (expected: a few hundred at most).
- Pass: both tools agree on success or failure for every snapshot; at least 147 inputs
  compiled on both sides and were eligible (fewer is a failure of the check, not a pass);
  zero differing files. Print `identity: <n> identical, <d> differing, <s> both-failed,
  <e> ineligible, <x> no-snapshot`.
- A section walker (about 25 lines of Python) names what differs when something does, and is
  what the mutant controls read. It requires the 8-byte header; walks sections in file
  order, keeping every one, repeated custom sections included, as `(index, id, size,
  sha256)`; and **fails** (exit nonzero, not "differs") on a bad header, a truncated LEB128,
  a section running past the end of the file, or trailing bytes. Two outputs are compared
  as ordered lists, so a reordered, added or dropped section is a difference.
- Controls that show the check can fail, each with both sides built the same way (the two
  mutant tools and their unmutated counterpart are built by `cargo build --release -p
  nightmonkey --no-default-features --features ff161 --features wizen,parallel` with
  `RUSTFLAGS=-Cdebuginfo=0`, as `CMakeLists.txt:300-301` does, from the branch head with and
  without the one mutation, and all consume the **same** snapshot):
  - (i) determinism first: for every snapshot, **two independent compiles by the base tool**
    (two processes, two output files; the tool is built with the `parallel` feature, so this
    is what tests that rayon's scheduling does not reach the output): `0 differing` over the
    whole corpus. If not, stop: the comparison means nothing;
  - (ii) one input's output against another's: reported as differing;
  - (iii) **small-id lowering constants** on `tests/jit-test/night/mir-new.js` (its dump has
    2 `ctor.stamp`, 2 `ctor.publish`, 7 `guard.ctor`, 2 `new_this.init`, measured at
    `bf5cae7`): M15a (site 2) and M15b (site 3), each alone, and M15c (site 4) on
    `tests/jit-test/night/mir-ctor-types.js` (5 `restamp`). Require: both sides compile; the
    mutant's output **is valid Wasm** (`"$W" compile <out.wasm> -o <scratch>.cwasm` exits 0:
    the walker checks framing only, and a difference in a module that does not validate is
    a broken build, not evidence; control of that command: it also exits 0 on the unmutated
    counterpart's output and on one output of the CMake-built `$B/bin/nightmonkey`, measured
    at `bf5cae7` on `mir-new.js` with `build-prh`: exit 0 in 3 s); the files differ; the walker shows the code section
    (id 10) differing. Record which op;
  - (iv) **M14** on `tests/jit-test/night/mir-new.js`, which reaches `ctor_of_word`
    (`new_this.init` comes only through `ctor_prefill`): both sides compile, the mutant's
    output validates as above, the code section differs, and the mutant's `--dump-mir` has
    no `new_this.init`.
- Limit, stated in the report: this covers the host tool. The in-process lane runs the same
  compiler source built for wasm32; it is covered by the strict night and jit-test lanes
  (behaviour), not by a byte comparison.

`--dump-mir` text is not used for the identity itself: it shows the builder's output
(sites 5, 6) but none of the lowering constants (sites 1-4).

**Unrepresentable ids on the real path, and the packed ctor-nslots entries (site 7).** One
generated input, not committed: `big.js` with 4,200 lines of
`function C<i>(){this.f<i>=1}` / `var o<i>=new C<i>();` and an empty `main`. Measured at
`bf5cae7`: the host tool compiles it in 4.4 s, the facts dump has 4,200 `ctor_stamps` with
keys up to 4,199, the tool (with `--stats`) reports `4200 ctor-nslots entries`, the tier
summary is `mir=4223 baseline=1 interp=0`, and the MIR dump has `guard.ctor` for ids 4,095 to
4,199 (the defect, on a real program).

What this input is and is not: it checks **host compilation only** (its `main` is empty;
nothing here runs the module), and it reaches the **first unrepresentable range** (early
keys 4,096 to 4,200, where the unchecked shift can never match), not the aliasing range (a
`guard.ctor` first aliases a keyless word at `k = 0x2000` and a nonzero live key at
`k = 0x2001`). The aliasing range is covered by the Rust tests only.

**Scratch instrumentation (uncommitted, never in a commit).** The entries are verified at
their guest-memory addresses, not by comparing file bytes: the tool re-segments the image at
runs of zeros and merges gaps of up to 4 bytes (`snapshot_memory`,
`nightmonkey/src/image.rs:87-140`, called from `image::update`, `main.rs:775`), so zeroing a
key half moves segment boundaries and shifts later file offsets. The verifier therefore
needs each entry's address. One scratch line inside the writer's `if let Some(&n)` block
(`main.rs:680-699`),
`eprintln!("K-ENTRY sid={sid} idx={idx} addr={}", u32::try_from(ctor_nslots_base).unwrap() + 4 * idx);`,
prints the script, its funcref index and the address, and **not** the word written. The same
one-line patch is applied to every host tool built for this section, each with `cargo build
--release -p nightmonkey --no-default-features --features ff161 --features wizen,parallel`,
`RUSTFLAGS=-Cdebuginfo=0` (as `CMakeLists.txt:300-301`), one shared `CARGO_TARGET_DIR`, the
binary copied out after each build:

- `T_base`: the production sources of `bf5cae7` plus the scratch print. **Preflight, before
  Task 1:** `git diff --quiet bf5cae7 HEAD -- compiler nightmonkey; echo "exit $?"` must print
  0 (the branch head is not `bf5cae7`, it carries this plan, but those two directories are
  unchanged: checked at `1d24d5c`); apply the print, build, copy the binary out, revert,
  `git diff --quiet`. Fallback if Task 1 has already started: a detached worktree,
  `git worktree add --detach .worktrees/pr-k-base bf5cae7`, built there the same way and
  removed afterwards (`git worktree remove`; it is this task's own);
- `T_k`: the branch head plus the patch;
- `T_16`: `T_k` plus M16 (site 7 writes key 0 always, slot count kept);
- `T_17`: `T_k` plus M17 (site 7 unchecked: `si.layout_id + 1` without `early_key`).

**Scratch verifier (Python, uncommitted).** Input: an output module, that run's `K-ENTRY`
lines, and a fresh facts dump of the same snapshot. It decodes the data section's active
segments (memory index, which must be 0; an `i32.const` offset expression; the bytes) onto
a zero-filled memory, failing on a passive segment, any other offset expression, or a
segment past the declared memory size. Then, **for every `K-ENTRY`** (not only where two
outputs differ), it reads the little-endian word at `addr` and requires both halves:

- low half `== min(ctor_nslots[sid], 16)` from the facts dump (`wasm/mod.rs:1476-1479`);
- high half `== ctor_stamps[sid] + 1` if that is at most `0x0FFF`, else `0`; `0` if the
  script has no `ctor_stamps` line. This reads the printed class key as the layout id, which
  holds only when the class keys are dense (`layout_id` is the key's rank,
  `wasm/mod.rs:1190-1196`, `:1320`): the verifier first requires the `class_layouts` keys of
  the dump to be exactly `0..N-1` and fails otherwise.

The facts dump given to the verifier comes from **the same tool run** as the output it
checks (`T_k`'s for `T_k`, `T_base`'s for `T_base`, each mutant's for the mutant; K changes
no fact, so they are expected to be identical files, and the verifier's caller `cmp`s them
and reports).

The join is **by script id**: the `K-ENTRY` line ties the address (`ctor_nslots_base +
4 * funcref index`, `main.rs:694-698`) to the script, and the facts tie the script to its
slot count and key. So two constructors' keys swapped fail the check even though the
multiset of words is the same. It also requires: every `K-ENTRY` script has a `ctor_nslots`
line; the number of `K-ENTRY` lines equals the `<n> ctor-nslots entries` count of `--stats`;
the addresses are distinct, each `base + 4 * idx` for one base, and inside the declared
memory.

Snapshot `big.js` once: `T_base --shell "$BASE/bin/js" big.js -o <out> --keep-snapshot
<snap>` (the base build's shell; K changes no C++, so `$B/bin/js` is the same source). All
runs below compile that snapshot.

1. `T_k --strict-coverage --dump-tiers`: exit 0 (the gate is `wasm/mod.rs:2223`, fed by
   `tier.rs:115`), a tier summary with the base's counts (expected: every constructor still
   compiles in MIR, without the hint), no `BUG:` in the output.
   (With M12, the builder still hinting, this run must fail with the `BUG: guard.ctor`
   decline: that is the real-path proof that the marker works.)
2. `--dump-mir`, selector `guard\.ctor v[0-9]+ L<id>,` with the id parsed as a number.
   **Positive control of the selector, on `T_base`:** exit 0, a nonempty dump (record the
   number of `func @s` headers), a positive count for ids at most 4,094, and exactly **105**
   for ids from 4,095 (the prototype's count on the base). Then on `T_k`: exit 0, the same
   number of `func @s` headers, the **same positive** count for ids at most 4,094, and
   **zero** from 4,095. An empty or failed dump is a failure, never "zero guards".
3. **Packed entries on the branch.** `T_k --stats` on `big.js`: 4,200 `K-ENTRY` lines; the
   verifier passes on all 4,200: `nslots = 1` everywhere, key half `id + 1` for the 4,095
   scripts with ids 0 to 4,094, and `0` for the 105 with ids 4,095 to 4,199. And on
   `tests/jit-test/night/mir-ctor-init-prop.js` (its own snapshot): 4 entries, low halves
   2, 2, 2, 3 and key halves from its facts.
4. **M16** (`T_16`): the verifier **fails** on `big.js` at exactly the 4,095 representable
   entries (key half 0, low half still 1) and passes at the other 105; on
   `mir-ctor-init-prop.js` it fails at every entry whose script has a `ctor_stamps` line.
5. **M17** (`T_17`): the verifier **fails** on `big.js` at exactly the 105 unrepresentable
   entries (key half 4,096 to 4,200) and passes at the other 4,095; on
   `mir-ctor-init-prop.js` it passes. So the unchecked conversion is visible only for
   unrepresentable ids and the zero-key writer for representable ones; both fail.
6. **Base against branch, same method.** The verifier passes on `T_base`'s output of
   `big.js` at all 4,200 entries, each at `T_base`'s own addresses (they may differ from
   `T_k`'s: the code changes on purpose here), and per script the word equals `T_k`'s. That
   is site 7's "same value for every input", on representable and unrepresentable ids. The
   two modules as a whole are **expected to differ** (ids from 4,095 lose the hint and the
   guard): record the walker's output; it is the intended change, not a failure.

Secondary checks, kept because they are cheap: decoded onto memory, `T_k` and `T_16` differ
in exactly 4,095 words and `T_k` and `T_17` in exactly 105, all at `K-ENTRY` addresses and
nowhere else in memory; the code sections of `T_k`, `T_16` and `T_17` are identical. If any
count, address or half is not as stated, stop and report; do not adjust the expectation.

**What each check would show if K were wrong:** a keyed arm or guard changed for a small id:
the identity check reports a differing code section (controls iii, iv show it can). A
`guard.ctor` refused for a small id: a `BUG:` decline, failing the `--strict-coverage`
lanes. A wrong boundary: `early_key_boundaries` and the `K_OK` controls. An unrepresentable
id still keyed: the `K_BAD` and every-`k` tests, and steps 1 and 2 on `big.js`. A wrong key
half from the tool: steps 3 to 6.

**Hosted:** the PR tier runs fmt, check, test, clippy, the script checks, the engine build,
local regressions and the `JIT_SUBSET` jit-tests in both lanes. Check live branch protection
before calling any job required. No `ci:full` label is planned; the full local jit-test runs
above stand in, and the merge tier runs all shards on push to `yurt`.

## Estimates

| | Lines |
|---|---|
| `early_key` with its doc comment | 9 |
| site 1 (`early_stamp_word`, its caller, the corrected comment) | 6 |
| site 2 (`ctor_stamp_inline`) | 14 |
| site 3 (`guard.ctor`) | 3 |
| site 4 (restamp loop) | 6 |
| site 5 | 2 |
| site 6 | 2 |
| site 7 with its comment, the re-export, the now private `use` | 7 |
| `use` in `lower.rs` | 1 |
| **Production, added or changed** | **about 50** (spec: 40-60) |
| Test helpers (`lower_mir_into`, `i32_const`, `masked_eq_consts`, `i32_stores`, the failure collector, the MIR texts) | about 85 |
| Seven tests | about 215 |
| **Tests** | **about 300** |

The test-to-code ratio is high, about 6 to 1, and it is the surface, not padding: five entry
points, each at six boundary values with a positive control and per-sample reporting, plus
the every-`k` property the spec requires because the aliasing set is wider than the samples
(spec `:980-983`). The identity and packed-entry scripts are uncommitted evidence and count
in neither column. Tasks: 2, as the spec says; four commits (red, green, red, green) plus
this plan.

## Spec deltas (found by reading `bf5cae7`; none is silently adopted)

1. **Seven conversion sites, not five.** The spec's five and their line numbers are right
   (`mir/stamp.rs:26-30`; `lower/stamps.rs:29`; `lower/inst_construct.rs:206-216`;
   `lower/stamps.rs:484-488`; `build/guards.rs:177-184`). Two more places hold the rule:
   `ctor_of_word` (`build/ctors.rs:190-206`, literal `0xFFF` and `early != key + 1`), which is
   the other root of a constructing type (an inlined `new`); and the snapshot tool's
   ctor-nslots key half (`nightmonkey/src/main.rs:682-693`), with its own range test. Both
   are correct today. All three round-1 reviewers recommended delegating both; the plan does.
2. **`guard.ctor` at the lowering.** The spec says none is produced for an unrepresentable
   id. The builder then builds none; a `guard.ctor` that reaches the lowering anyway is
   refused with a `BUG:` error, which the strict coverage gate fails on. The spec does not
   say this; it is the plan's choice, accepted in round 1.
3. **Reach: layout ids 4,095 and 8,191, not 16,384 layouts.** Section 10 (`:1339`) says
   the wrap needs more than 16,383 layouts. By the spec's own table (`:666-673`), confirmed
   in emitted constants by the prototype: the intended change starts at layout id 4,095
   (early key 4,096; speed only up to `k = 0x1FFF`); `guard.ctor` first aliases a keyless
   word at `k = 0x2000` (layout id 8,191) and a nonzero live key at `k = 0x2001`, because the
   standalone hint is unchecked today. 16,384 is the threshold for the
   inline stamp and restamp only. These are thresholds on assigned row keys (regions with a
   constructor row are keyed first), not exact constructor counts. No JavaScript fixture is
   added for K; the host tool is shown the first threshold on a generated, uncommitted input.
4. **The restamp table is not in MIR text.** The parser reads only the table index
   (`mir/parse.rs:1319`); the test fills `mm.restamps` after parsing. PR T's dump change will
   make that unnecessary.
5. **Comments contradict the code about SLOTS.** `mir/stamp.rs:15-17` says a key past the
   space means "SLOTS must not be seeded"; `main.rs:685-686` and `wasm/mod.rs:1272` say
   "SLOTS-unseeded". The code seeds SLOTS on the keyless word (`mir/stamp.rs:23-29`), and
   `:69-74` explains why that is sound. K keeps the code's behaviour, which is what the spec
   describes (`:986-987`), and corrects the two comments inside functions it edits (site 1,
   site 7). `wasm/mod.rs:1272` is the one left; say so in the PR. The site 1 comment also
   cites a `translate.rs` `early_stamp_word` that does not exist.
6. **The ctor-nslots key half has no reader in this repository.** `ctor_nslots_patches` is
   `vec![]` in both tiers (`baseline/mod.rs:67`, `mir/mod.rs:319`) and nothing under
   `runtime/` or `shell/` names the region; the tool still fills it. The region is kept and
   its writer is verified directly; whether it is dead is for the user.
7. **`early_key` itself has no red-first test.** Its unit test lands with the function. The
   red commits test it through the entry points that exist today.
8. **`build-prh` is the base reference, not a reusable build directory** (see "Verification").
9. **`early_key_alloc_word` is green from the start**, because site 1 already checks. It is
   kept as a characterization test with mutants.
10. **A JavaScript-reachable demonstration exists for the host tool.** The spec calls a
    program at the limit impractical as a jit-test (`:1006`). As a test it still is (K adds
    none), but a generated 4,200-constructor input compiles in 4.4 s with the host tool and
    reaches ids up to 4,199, which is what the real-path steps use. It checks host
    compilation only and reaches the first unrepresentable range, not the aliasing one.

## Review log

### Round 1 — plan at `9051d33` — Claude: APPROVED with nits (one Medium); Codex, Astra: CHANGES REQUIRED

All three agreed on the production design, on the seven sites, on `Err` at the lowering, and
recommended delegating sites 6 and 7; that is adopted as the resolved choice (the coordinator
puts it to the user at the gate). Every finding was checked against `bf5cae7` before a
change. None was rebutted.

| # | Finding | Checked | Disposition |
|---|---|---|---|
| 1 | Codex M1: the `guard.ctor` refusal needs the `BUG:` marker, or strict coverage accepts the baseline fallback and the plan's strict-lane claim is false; never verify or ship the refusal without the builder fixes | **confirmed**: `TierStatus::is_gap` fails only on `BUG:` (`wasm/tier.rs:76-83`); a lowering error is a decline (`mir/mod.rs:216-219`, `wasm/mod.rs:1807-1824`) | error text `BUG: guard.ctor of a layout with no early key`, asserted exactly; mutant M7b; site 3 moved from Task 1 to Task 2 so it lands in one commit with sites 5 and 6 (new global constraint); the strict-lane paragraph rewritten and the night strict lane now passes `--strict-coverage`; real-path step 1 on the generated program |
| 2 | Codex, Astra Medium: `early_key` must be total over `u32` | **confirmed**: `Some(layout_id + 1)` overflows at `u32::MAX` (a panic in debug); `LayoutKey::new` enforces no limit (`ids.rs:134-136`) | compare before adding; `u32::MAX` case; mutant M3b |
| 3 | All: the property test's predicted red vector was wrong (five entries with both ops in one body). Astra: add a `K_OK` positive target control to the restamp test | **confirmed**: `[0, 0, 524288, 1073741824, 1073741824]` | one function per op (also item 4), predictions restated; control added (`[0, 80000, 3ffc0000]`) |
| 4 | All: fail-fast sample order stops M4/M7/M9/M12 at `0x1000`; print the comparand; make each op attributable; M7 must also remove the refusal | **confirmed** | failures are collected per sample and printed in hex with the actual comparand; the property reports per op and always prints the aliasing samples; M7 restated |
| 5 | All: identity check. A host-tool mutant that changes small-id constants and must change section 10 (Claude Medium); M14 on a named fixture reaching `ctor_of_word`, both sides built alike, same shell (Codex, Astra); eligibility from `class_layouts` rows and `construct_site_keys` too; the walker keeps order and repeated custom sections and fails on malformed output | **confirmed**, and one thing found while checking: from a pre-made snapshot the tool's output is byte-reproducible, data section included, so the shell question disappears | whole-file comparison from one snapshot per input; controls (iii) M15a/M15b on `night/mir-new.js` and the restamp variant on `night/mir-ctor-types.js`, (iv) M14 on `night/mir-new.js` (fixtures chosen by grepping base dumps); eligibility widened; walker requirements stated |
| 6 | Codex, Astra Medium: verify the packed ctor-nslots entry directly, representable and unrepresentable, with the low half; a zero-key mutant and an unchecked mutant must fail; test-only | **confirmed**: the data section was excluded and nothing reads the half | packed-entry steps 3 and 4 with M16 and M17, by difference against a mutant on the same snapshot, joined to the facts dump; no production abstraction |
| 7 | Correct "SLOTS-unseeded" at `main.rs:685-686` inside the site 7 rewrite | **confirmed** | done in Task 2.2; delta 5 now lists only `wasm/mod.rs:1272` as left |
| 8 | All: reach wording; regions containing constructor rows are keyed first, so a constructor count is approximate; no large JavaScript fixture | **confirmed** (`emit.rs:417-424` keys by region) | "assigned keys" wording in the goal, the emitted-code section and delta 3; no fixture added (the generated input is uncommitted) |
| 9 | Claude Low: the "not conversions" list must include the unshifted identity uses, or the grep rule be narrowed | **confirmed**, each line read | both: a second "not conversions" paragraph with those lines (`inst_construct.rs` is `:247`), and the PR-description rule narrowed to the key field |
| 10 | Nits: M9 goes red at `0x1000`; the "Today" column; optionally re-export from `pub mod stamp`; the site 7 limit line | **confirmed** | M9 and "Today" restated; re-export moved into `pub mod stamp`; the snapshot-flow line says the packed-entry check is what covers site 7 |
| - | Disk: 19 GB free now | measured | "Disk" paragraph rewritten: both fit; order kept; threshold given |

### Round 2 — plan at `1baaa7b` — Claude: APPROVED with nits; Codex, Astra: CHANGES REQUIRED

All three accept the production design; every finding is about verification. Each was
checked against `bf5cae7`. None was rebutted. The one production effect is item 9 (one word).

| # | Finding | Checked | Disposition |
|---|---|---|---|
| 1 | All, Medium: the M16/M17 packed-entry check must read guest-memory addresses, not file bytes; "the pair matches one script" plus counts would accept swapped keys | **confirmed**: `snapshot_memory` re-segments at zero runs and merges gaps of at most 4 bytes (`image.rs:87-140`, `MIN_ACTIVE_SEGMENT_OVERHEAD`), so a zeroed key half moves later file offsets; and the old join was by value | scratch only: a one-line `K-ENTRY` print (script, index, address; not the word) in every host tool built for the check; a verifier that decodes active segments onto zeroed memory and checks **both halves at every expected entry**, joined by script id to the facts; counts and addresses kept as secondary checks; the same method for base against branch (step 6, with `T_base` built before Task 1) |
| 2 | Astra Medium, Codex Low: M1 and M15 pass criteria | **confirmed** by computing `(k << 18) mod 2^31` over the range: zero only at `0x2000`, `0x4000`, `0x6000` | M1 and M11 state the killing samples (`0x1000`, `0x2001`, `0x4001`) and the every-`k` count (28,669 of 28,672); M15a and M15b name their one failing test and assertion with values; the site 4 mutant is M15c in 2.4 |
| 3 | Low: validate a mutant's output before crediting a section-10 difference | accepted (the walker checks framing only) | `wasmtime compile` must exit 0, controls (iii) and (iv) |
| 4 | Low: control (i) must be two independent base compiles of one snapshot | accepted (the tool is built with `parallel`) | restated |
| 5 | Wording: the change starts at layout id 4,095 / early key 4,096; the guard first aliases a keyless word at `k = 0x2000` and a live key at `k = 0x2001` | **confirmed** | goal, emitted-code section, delta 3 |
| 6 | The grep also hits comments (`wasm/mod.rs:1264`, `translate.rs:1451`) | **confirmed** | comment hits are named and excluded |
| 7 | The step-3 join was by key and funcref index, not by script | **confirmed** | superseded by item 1: the join is now by script id, and the plan says so |
| 8 | Generated-input acceptance: a successful nonempty dump, a positive representable count, zero unrepresentable; the base's 105 as the selector's positive control; `--stats` explicit; host compilation only, first unrepresentable range only | accepted | step 2 and the paragraph before the steps |
| 9 | Optional: `pub use mir::abi::EARLY_KEY_MAX` has no external user after site 7 | **confirmed** (outside `compiler/`, only `main.rs:689` names it, and site 7 removes that); agreed | becomes a private `use` (`wasm/mod.rs:1275-1280` still need the name) |

### Round 3 — plan at `1d24d5c` — Claude, Codex, Astra: APPROVED with nits (nothing above Low)

Each item was checked against `bf5cae7`; all are folded in. Wording and scratch-verification
text only; no production change.

| # | Finding | Checked | Disposition |
|---|---|---|---|
| 1 | Claude: the high-half check, and the eligibility rule, read a class key as the layout id; `layout_id` is the key's rank | **confirmed** (`wasm/mod.rs:1190-1196`, `:1320`) | assumption stated in both places; the verifier and the eligibility rule require the keys to be exactly `0..N-1` |
| 2 | Claude, Codex: `T_base` as an explicit preflight, "production sources at `bf5cae7` plus the scratch print"; a detached-worktree fallback; `git diff --quiet` before and after scratch builds | **confirmed**: the head is not `bf5cae7` (plan commits), `compiler` and `nightmonkey` are unchanged | preflight with the diff check; fallback; a global constraint that no scratch edit reaches a commit |
| 3 | Claude: a control for `wasmtime compile` | measured: exit 0 in 3 s on a `build-prh` output of `mir-new.js` | required on the unmutated counterpart and on one CMake-built output |
| 4 | Codex: the ban on checking the refusal without the builder fixes is about the unmutated candidate; M12 restores the hint on purpose | accepted | stated in the constraint |
| 5 | Codex, Astra: M1 does not reach the overflow panic; the boundary test fails first at `early_key(0x0FFF)` | **confirmed** from the test's stated order | M1 is credited with that failure; M3b keeps the overflow path |
| 6 | Codex: every grep hit is classified; a missed site is an unclassified conversion or producer, not any code hit | accepted (`EARLY_KEY_MAX`'s own declaration is a hit) | rule restated |
| 7 | Astra: "every assigned key at most 4,094" | **confirmed** wrong by one | "every layout id at most 4,094, so every early key at most 4,095" (the one place it stood) |
| 8 | Nit: name the shell of the single `big.js` snapshot | accepted | `$BASE/bin/js`, with the command |
| 9 | Nit: the step-3 facts dump from `T_k`, or show the facts identical | accepted | each verifier run uses the dump of the same tool run; the dumps are also `cmp`'d |
