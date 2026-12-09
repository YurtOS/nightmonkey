# PR K: representable early keys (D10) — Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.
> Read `AGENTS.md` and `docs/agents/org.md` first. Work only in the worktree
> `/home/user/nightmonkey/.worktrees/pr-k` (branch `pr-k`).

Revision 1 (not yet reviewed).

**Goal:** One function, `early_key(layout_id) -> Option<u32>`, is the only conversion from a
layout id to its 12-bit early key. It fails for an id whose key (`id + 1`) is above
`EARLY_KEY_MAX = 0x0FFF`. Every place that turns an id into a key, a hint, a `guard.ctor`, a
constructing type or a keyed stamp arm goes through it; for an unrepresentable id none of
those is produced. This applies to each prefix key in the inline restamp loop as well as to
the target. No change of emitted code for any id below `0x0FFF` (key at most `0x0FFF`).

**Spec:** `docs/superpowers/specs/2026-12-08-private-name-ctor-layouts-design.md`: the D10 row
of section 2 (`:66`); "D10: representable early keys (step K, its own PR)" in 6.3a
(`:657-683`) with its aliasing table (`:666-673`) and the writer table (`:598-610`); the owner
line of section 7 (`:758-759`); the D10 tests of section 8 (`:978-1006`, `:1117`); the K row
of section 9 (`:1235`: 2 tasks, 40-60 production lines). Issue: YurtOS/nightmonkey#53.
Stack: 2/5 (H, K, T, 1a, 1b). K does not depend on H's content; H is merged (#84).

**Base:** `origin/yurt` at `bf5cae7`. Every `file:line` below was read in that tree.

**Tech stack:** Rust only (`compiler/`, three lines in `nightmonkey/`). No C++, no ABI
change, no wire change, no new file other than this plan.

## Scope

1. `early_key` in `compiler/src/wasm/mir/stamp.rs`, beside `early_stamp_word`.
2. Its use at the five sites the spec names, and at the two further places found in the code
   that hold a copy of the rule (see "Sites" and spec delta 1).
3. Rust lowering and builder tests that assert on emitted constants.

## Non-goals (do not plan or build any of this here)

- Anything about private names, opaque rows, D9 (`own_key_only`, removing the keyless arm of
  an opaque-bearing row), `NightRowStampAllowed`: PR 1a/1b. K keeps the keyless arm of the
  inline stamp and the `key == 0` term of the inline restamp exactly as they are.
- Test infrastructure of PR T: the MIR dump of `restamp` table entries, shell probes, census.
- Any C++ change. The helpers compare unshifted ids and are not affected (spec `:675`).
- Raising the key width, changing key assignment order (`likelier/emit.rs:417-424`), or the
  ctor-nslots region (spec delta 6).
- A JavaScript test of the wrap (spec `:1006`, `:1117`; see spec delta 3 for the real reach).
- A verifier rule for `guard.ctor` keys; the lowering refuses (Task 1, design note).

## Global constraints

- Red test first, in its own commit, shown failing for the stated reason; then the fix.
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
    Some(layout_id + 1).filter(|&k| k <= EARLY_KEY_MAX)
}
```

It returns the unshifted key (`1..=0x0FFF`); a site that needs the field value writes
`k << EARLY_KEY_SHIFT`. Ids are at most `LayoutKey::LIMIT - 1 = 0x7FFE`
(`compiler/src/ids.rs:132`), so `layout_id + 1` cannot overflow.

## Sites (all found at `bf5cae7`; command and classification)

Commands used, from the worktree root:

```sh
grep -rn 'EARLY_KEY\|early_stamp_word\|<< 18\|>> 18\|0x0FFF\|0xFFF\b' --include='*.rs' compiler/src nightmonkey/src snapshot/src guest wasm-jit-runner
grep -rn 'layout_id + 1\|GuardCtor\|ctor_hint\|Ty::Ctor(\|ctor_of_word' --include='*.rs' compiler/src nightmonkey/src
grep -rn 'EarlyKey\|>> 18\|<< 18\|0x0FFF' runtime shell
```

Re-run them before Task 1 and before the PR is opened; a hit that is not in one of the three
tables below is a missed site.

**I found seven places that convert an id to a key, not five.** The spec's five are right;
two more hold their own copy of the rule and are correct today (spec delta 1).

| # | Site | Today | Change |
|---|---|---|---|
| 1 | allocation word: `early_stamp_word`, `mir/stamp.rs:22-31`, called from `construct_alloc_word` `:54-59` with `si.layout_id + 1` | checks the range itself (`:26-30`) | takes `layout_id`; the key comes from `early_key`; `None` gives the keyless word, as today |
| 2 | inline first stamp: `ctor_stamp_inline`, `mir/lower/stamps.rs:10-93`; the constant at `:29` (`(layout + 1) << EARLY_KEY_SHIFT`), the arms at `:30-37`. Reached from `ctor.stamp` (`exact = false`) and `ctor.publish` (`exact = true`), `mir/lower/inst_calls.rs:206-211` | shifts unchecked | `early_key(layout)`. `None` and `exact`: return before emitting anything. `None` and not `exact`: the keyless arm only (`key == 0`). `Some`: as today, same operators in the same order |
| 3 | `guard.ctor`: `mir/lower/inst_construct.rs:199-226`; the constant at `:210-215` | shifts unchecked | `early_key(key.get())`, else `Err("lowering: guard.ctor of a layout with no early key")` before any operator is emitted |
| 4 | inline restamp: `restamp`, `mir/lower/stamps.rs:457-534`; the loop at `:484-488` over the target (`layout + 1`) and the nonzero prefixes (already `id + 1`) | shifts each unchecked | every key in the loop comes from `early_key` (target: `early_key(layout)`; prefix `p`: `early_key(p - 1)`); a `None` is dropped from the comparison. The `key == 0` term (`:483`), the `already` test (`:471-472`), the stored identity (`:514`) and the helper's arguments (`:525-529`) are unchanged: they are unshifted ids |
| 5 | standalone constructor hint: `guard_this_layout`, `mir/build/guards.rs:169-187`; the insert at `:184` | no range test | the hint is given only if `early_key(key).is_some()` (tested before `ctor_layout`, so an unrepresentable id registers no layout row either) |
| 6 | inlined `new`: `ctor_of_word`, `mir/build/ctors.rs:190-206`; `:194` masks with the literal `0xFFF`, `:201` compares `early != key + 1` | correct: it reads the allocation word, which site 1 checks, and a 12-bit field can never equal an unrepresentable `key + 1` | `& EARLY_KEY_MAX` and `early_key(key) != Some(early)`. Same result for every input (proof in Task 2) |
| 7 | snapshot tool, ctor-nslots key half: `nightmonkey/src/main.rs:682-693` | its own copy of the range test (`:689-693`) | `.map_or(0, \|si\| early_key(si.layout_id).unwrap_or(0))`; needs `pub use mir::stamp::early_key;` beside `compiler/src/wasm/mod.rs:26`. Same value for every input |

**Derived producers (no conversion of their own; they carry a key that came through 5 or 6).**
Shown so the single-owner claim can be checked:

| Producer | Where the key comes from |
|---|---|
| `Ty::Ctor` at a callee's entry, `mir/build/entry.rs:352-353` (`this_ctor`) | the caller's `Ty::Ctor` (`mir/build/op_calls.rs:122-127`) or `ctor_of_word` (`mir/build/calls/inline.rs:280-283`) |
| `new_this.init` and its `Ty::Ctor`, `mir/build/calls/inline.rs:216-236` | `ctor_prefill` (`mir/build/ctors.rs:458-469`), which starts with `ctor_of_word` |
| `guard.ctor` built at `mir/build/calls/inline.rs:291-296` | `ctor_of_word` at `:280` |
| `guard.ctor` built at `mir/build/ctors.rs:282-288` (`ctor_set`) and `:439-445` (`ctor_reguard`) | `ctor_hint` or a `Ty::Ctor` slot |
| `guard.ctor` built at `mir/build/guards.rs:651-655` | a `Ty::Ctor` in a block signature |
| `ctor_hint` inserts: `mir/build/exits.rs:15-17`, `mir/build/ctors.rs:372-375` (`ctor_pass`), `:414-418` (`ctor_after`, from a callee's `this_out`, itself a `Ty::Ctor`, `:394-396`) | an existing `Ty::Ctor` |
| `init_field`, `publish_layout` (`mir/lower/props.rs:652-664`, `mir/lower/inst_construct.rs:228-250`) | a `constructing(n)` type, which only `guard.ctor`, `new_this.init` and `new_object` give (`mir/ops/signature.rs:418-431`, `:1023-1032`, `:1210-1225`); `new_object` is built nowhere (`grep -rn 'Opcode::NewObject' compiler/src`: two match arms, no constructor) |

So the builder has exactly two roots of a hint or a constructing type, sites 5 and 6, and
every `guard.ctor` the builder emits carries a key that passed one of them. Site 3 is the
backstop for a `guard.ctor` that did not come from the builder (MIR text, a future producer).

**Not conversions (decode a word, compare in unshifted id space; unchanged).** A decoded key
is at most `0x0FFF` and is compared with an identity `id + 1`, so it cannot alias:
`mir/lower/stamps.rs:186-192` and `:263-269` (`keep_types`, `vouch_types`),
`mir/lower/props.rs:588-596`, `baseline/codegen/stamps.rs:28-34`, the mask constant of
`guard.ctor` (`inst_construct.rs:209`), `runtime/NightRuntime.cpp:2311`, `:2426`, `:5649`,
`:5689`. `restamp_args` (`mir/stamp.rs:170-187`) and the baseline stamps
(`baseline/codegen.rs:229-245`) pass unshifted ids to the C++ helpers. The warning at
`compiler/src/wasm/mod.rs:1275-1282` only reports the count.

## Owners (org.md "Single owner for every invariant")

| Invariant | Owner | Entry paths that delegate |
|---|---|---|
| "The early key of a layout id, and whether it has one" | `early_key`, `compiler/src/wasm/mir/stamp.rs` (new) | allocation word, both tiers (`typed_alloc_word` -> `construct_alloc_word` -> `early_stamp_word`; MIR `new`, baseline `codegen/op_control.rs:85`); `ctor.stamp` and `ctor.publish` (-> `ctor_stamp_inline`); `restamp`, target and each prefix (deleg, arg and local restamps all reach `Lower::restamp` through `Opcode::Restamp`, `mir/lower/inst_control.rs:40`); `guard.ctor` lowering; the standalone hint; `ctor_of_word` (inlined `new`, `new_this.init`); the snapshot tool's ctor-nslots key |
| "No constructing type without a representable key" | the two builder roots, `guard_this_layout` and `ctor_of_word`, both through `early_key`; `guard.ctor` lowering refuses anything else | every derived producer in the table above |
| The key field's position and width | `EARLY_KEY_SHIFT`, `EARLY_KEY_MAX`, `mir/abi.rs:93-94` (existing) | `early_key` (width); sites 1-4 (shift) |

After K, `grep -rn '+ 1) << EARLY_KEY_SHIFT\|<< EARLY_KEY_SHIFT' compiler/src` must show a
shift only of a value bound from `early_key` (sites 1-4) or of `EARLY_KEY_MAX` (masks), and
`grep -rn '0xFFF\b' compiler/src/wasm/mir` must be empty. Both greps go in the PR description.

## File structure

- `compiler/src/wasm/mir/stamp.rs`: `early_key`; `early_stamp_word` uses it; a `#[cfg(test)]`
  module with the boundary test.
- `compiler/src/wasm/mir/lower.rs`: `use crate::wasm::mir::stamp::early_key;` (the `lower/*.rs`
  files see it through `use super::*`).
- `compiler/src/wasm/mir/lower/stamps.rs`, `lower/inst_construct.rs`: sites 2, 4, 3.
- `compiler/src/wasm/mir/build/guards.rs`, `build/ctors.rs`: sites 5, 6 (full path
  `crate::wasm::mir::stamp::early_key`, as `ctors.rs:21` does for `typed_keep_bits`).
- `compiler/src/wasm/mod.rs`: the re-export. `nightmonkey/src/main.rs`: site 7.
- `compiler/src/wasm/translate.rs`, `mod tests` (`:2913`): the lowering and builder tests,
  next to the harness they need (`module_with_helpers` `:3067`, `empty_ctx` `:2924`, `script`
  `:4263`, `lower_mir_text_atoms` `:5143`). No new test file.

## Test helpers (Task 1, red commit; test-only, in `translate.rs` `mod tests`)

All of this was compiled and run as an uncommitted prototype at `bf5cae7`; the red outputs
below are that prototype's numbers.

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

/// The keyed arms of a body: `c` of every `i32.eq(i32.and(_, KEY_FIELD), c)`,
/// sorted. `KEY_FIELD` is `EARLY_KEY_MAX << EARLY_KEY_SHIFT`, the mask the
/// inline stamp and restamp compare under (`lower/stamps.rs:27-30`, `:481-486`).
/// A comparand that is not a constant is a test failure, not a skip.
fn key_arms(body: &waffle::FunctionBody) -> Vec<u32> { /* as prototyped */ }

/// How many `i32.store` a body has (the stamp's write of the class word).
fn i32_stores(body: &waffle::FunctionBody) -> usize { /* as prototyped */ }
```

`key_arms` walks `body.values.entries()`, matches `ValueDef::Operator(Operator::I32Eq, args,
_)`, reads `body.arg_pool[*args]`, requires operand 0 to be an `I32And` whose operand 1 is the
constant `0x3FFC_0000`, and pushes `i32_const(operand 1).expect("a constant key")`.

MIR text used (parses and lowers today):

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
`guard.ctor` function:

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

### Task 1: `early_key`; the allocation word and the three lowering sites

**Files:** `compiler/src/wasm/mir/stamp.rs`, `mir/lower.rs`, `mir/lower/stamps.rs`,
`mir/lower/inst_construct.rs`, `compiler/src/wasm/translate.rs` (tests).

**1.1 Failing tests (commit `test: early keys of unrepresentable layout ids (red) (#53)`).**
Five tests in `translate.rs` `mod tests`, all named `early_key_*`:

| Test | Asserts | Today |
|---|---|---|
| `early_key_alloc_word` | through `construct_alloc_word(&ctx, Some(sid), site)` with `stamp_ctors_in = {sid: StampCtorIn { layout_id: k - 1, masks: [Claim::NONE], ranges: [None], .. }}`: `K_OK` gives `SENTINEL \| SLOTS \| (0x0FFF << 18)` = `0xBFFE_0000`; each `K_BAD`, and every `k` in `0x1000..=0x7FFF`, gives the keyless `SENTINEL \| SLOTS` = `0x8002_0000` | **passes** (site 1 already checks). A characterization test: it pins site 1 before its range test moves into `early_key`, and is shown able to fail by mutant M1 |
| `early_key_inline_stamp` | `K_OK`: `ctor.stamp` arms `[0, 0x3FFC_0000]`, `ctor.publish` arms `[0x3FFC_0000]`, one store each (positive control). Each `K_BAD`: `ctor.stamp` arms exactly `[0]` with one store (a named row keeps its keyless arm); `ctor.publish` arms `[]` and **no** store (the exact arm is not emitted, and is not replaced by the keyless one) | fails at `k = 0x1000` |
| `early_key_guard_ctor` | `K_OK`: lowers, and the body has the constant `0xBFFE_0000` (sentinel, key `0x0FFF`, SLOTS). Each `K_BAD`: `lower` returns `Err` whose text contains `guard.ctor` | fails at `k = 0x1000` (it lowers) |
| `early_key_inline_restamp` | (a) the prefix-only case: target `k = 5`, prefixes `[0x4001, 3]`: arms exactly `[0, 3 << 18, 5 << 18]` = `[0, 0xC_0000, 0x14_0000]`, so not the constant for key 1 (`0x4_0000`). (b) each `K_BAD` as the target with prefix `[2]`: arms exactly `[0, 2 << 18]` = `[0, 0x8_0000]` (the keyless term and the representable prefix stay; nothing for the target) | fails at (a) |
| `early_key_every_k_lowering` | the property, for every `k` in `0x1000..=0x7FFF` (28,672 values), one shared module: a function with `ctor.stamp` then `restamp` (target `k`, prefix `[2]`) has arms exactly `[0, 0, 0x8_0000]`; a function with `ctor.publish` has no arm and no store; a function with `guard.ctor` does not lower. So the input id contributes no keyed arm and no guard, and what remains (the keyless arms, the supplied representable prefix) is checked positively, as spec `:983-992` requires | fails at `k = 0x1000` |

Each assertion's message names the op and `k` in hex. If a failed `lower` leaves the shared
module unusable for the next call (not seen in the prototype, where every call succeeded),
give the `guard.ctor` part a fresh module every 1,024 values.

Command and predicted red output:

```sh
cd /home/user/nightmonkey/.worktrees/pr-k
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tee /tmp/k-t1-red.log | tail -40; echo "exit ${PIPESTATUS[0]}"
```

- `early_key_alloc_word ... ok`
- `early_key_inline_stamp ... FAILED`: `ctor.stamp k=0x1000`, left `[0, 1073741824]`
  (`0x4000_0000`: the unchecked shift, a comparison that can never match), right `[0]`.
- `early_key_guard_ctor ... FAILED`: `guard.ctor k=0x1000 lowered` (prototype: the constant
  it emits is `0xC002_0000`).
- `early_key_inline_restamp ... FAILED`: `prefix-only`, left `[0, 262144, 786432, 1310720]`
  (`262144 = 0x4_0000`, key 1: the false arm), right `[0, 786432, 1310720]`.
- `early_key_every_k_lowering ... FAILED`: `k=0x1000`, left `[0, 0, 524288, 1073741824]`,
  right `[0, 0, 524288]`.
- `test result: FAILED. 1 passed; 4 failed; 0 ignored; 0 measured; 130 filtered out`; exit 101.

The base has 130 `night-compiler` lib tests, all passing (measured at `bf5cae7`). A red run
with any other split (0 tests, 5 failed, a compile error) is not the predicted red: stop.

For the record, the prototype's constants for the other samples, which are the spec's table
(`:666-673`) observed in emitted code: `guard.ctor` `k=0x2000` and `0x4000` emit
`0x8002_0000` (equal to the keyless constant), `k=0x2001` and `0x4001` emit `0x8006_0000`
(equal to live key 1's); `ctor.publish` `k=0x4000` has arms `[0]` (the exact arm matches a
keyless word), `k=0x4001` `[0x4_0000]` (key 1); `k=0x2000` `[0x8000_0000]` and `k=0x2001`
`[0x8004_0000]` can never match.

**1.2 The change (commit `fix: one early_key for layout ids; unrepresentable ids get no keyed arm or guard (#53)`).**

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
- `mir/lower/inst_construct.rs`, `GuardCtor` (`:199-217`): first statement
  `let k = early_key(key.get()).ok_or("lowering: guard.ctor of a layout with no early key")?;`
  and `k << EARLY_KEY_SHIFT` at `:212`.
- `mir/lower.rs`: the `use`.

**Design note, `guard.ctor`.** The spec says no `guard.ctor` is produced; it does not say what
the lowering does if one arrives. It returns `Err`, like its neighbours
(`"lowering: init_field without a layout claim"`, `props.rs:663`): an assertion on a violated
invariant, not a recovery path (org.md "KISS"). A guard lowered as "always fails" would hide
a builder bug as a slow program.

**Unit test added in this commit** (`mir/stamp.rs`, `mod tests`, `early_key_boundaries`):
`early_key(0) == Some(1)`, `early_key(0x0FFE) == Some(0x0FFF)`, `early_key(0x0FFF) == None`,
`None` for each `K_BAD - 1` and for every id in `0x0FFF..=0x7FFE`, and `Some(id + 1)` for
every id below `0x0FFF`. It cannot be committed red: the function does not exist before
this commit. Mutants M1-M3 show it can fail.

**1.3 Green.**

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tail -12; echo "exit ${PIPESTATUS[0]}"
cargo test -p night-compiler --lib --locked 2>&1 | grep -E '^test result'; echo "exit ${PIPESTATUS[0]}"
```

Read `6 passed; 0 failed` with `130 filtered out`, then `136 passed; 0 failed`. The property
test took about 4 s per 28,672 lowerings in the prototype (debug build), so about 13 s.

**1.4 Mutants (each applied alone, uncommitted, the filter command re-run, then reverted
with `git checkout -- <file>`; record the failing test and its message in the PR).**

| Mutant | Must go red |
|---|---|
| M1 `early_key` without the range test (`Some(layout_id + 1)`) | all six; `early_key_alloc_word` at `k = 0x1000` (the word gets bit 30, RANGES) |
| M2 `<` for `<=` | `early_key_boundaries` and every `K_OK` control (`0x0FFF` loses its key) |
| M3 `<= EARLY_KEY_MAX + 1` | `early_key_boundaries` and every test at `k = 0x1000` |
| M4 site 2 shifts unchecked again (`self.i32c((layout + 1) << EARLY_KEY_SHIFT)`, no early return) | `early_key_inline_stamp`, `early_key_every_k_lowering`. Mutant-killing by aliasing only at `0x4000` (key 0 on the exact arm) and `0x4001` (key 1); at `0x1000`, `0x2000`, `0x2001` the test asserts the fix's behaviour (spec `:999-1002`) |
| M5 `ctor.publish` falls back to the keyless arm for `None` (no early return, `owned = none`) | `early_key_inline_stamp` (`ctor.publish`: arms `[0]`, one store) |
| M6 `ctor.stamp` returns early for `None` whatever `exact` is | `early_key_inline_stamp` (`ctor.stamp`: no arm, no store) |
| M7 site 3 shifts unchecked again | `early_key_guard_ctor`, `early_key_every_k_lowering`. By aliasing at `0x2000`, `0x4000` (the keyless constant) and `0x2001`, `0x4001` (key 1's) |
| M8 site 4 checks the target, shifts prefixes unchecked (the spec's prefix-only mutant, `:1003-1005`) | `early_key_inline_restamp` (a) only; (b) and the property stay green, which is why (a) exists |
| M9 site 4 checks prefixes, shifts the target unchecked | `early_key_inline_restamp` (b) at `0x4001`, `early_key_every_k_lowering` |
| M10 site 4 drops every prefix when the target is `None` | `early_key_inline_restamp` (b), `early_key_every_k_lowering` (the arm `0x8_0000` is missing) |
| M11 site 1 shifts unchecked (`(layout_id + 1) << EARLY_KEY_SHIFT`) | `early_key_alloc_word` |

---

### Task 2: the builder roots and the tool delegate

**Files:** `compiler/src/wasm/mir/build/guards.rs`, `mir/build/ctors.rs`,
`compiler/src/wasm/mod.rs`, `nightmonkey/src/main.rs`, `compiler/src/wasm/translate.rs` (test).

**2.1 Failing test (commit `test: no constructing hint for an unrepresentable layout id (red) (#53)`).**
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
`publish_layout`, and the module has no layout row for the id (`mm.layouts` is empty); it
does contain `ctor.stamp v`, the named row's exit stamp (`mir/build/ctors.rs:9-25`), whose
lowering Task 1 covers. The two assertions about what the fixed builder does emit (no layout
row, `ctor.stamp` present) are predicted from the code and were not prototyped, because they
need the fix; if the fixed builder gives something else there, read why before changing the
assertion.

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tee /tmp/k-t2-red.log | tail -20; echo "exit ${PIPESTATUS[0]}"
```

Predicted red: `early_key_standalone_hint ... FAILED` with `standalone hint k=0x1000:
guard.ctor emitted` (prototype: the hint is given, and `guard.ctor`, `init_field` and
`constructing(` are printed, for every id tried: `0x0FFF`, `0x1FFF`, `0x2000`, `0x3FFF`,
`0x4000`); `test result: FAILED. 6 passed; 1 failed; ... 130 filtered out`; exit 101.
28,673 builds and prints took 5.4 s in the prototype.

**2.2 The change (commit `fix: builder roots and the snapshot tool take early keys from early_key (#53)`).**

- `mir/build/guards.rs:181`: `if crate::wasm::mir::stamp::early_key(key).is_some() && self.ctor_layout(key).is_some() {`.
- `mir/build/ctors.rs:194`: `& crate::wasm::mir::abi::EARLY_KEY_MAX`; `:201`:
  `if crate::wasm::mir::stamp::early_key(key) != Some(early) {`.
  **Equivalence:** `early <= 0x0FFF` by the mask. If `key + 1 <= 0x0FFF`, `early_key(key)` is
  `Some(key + 1)` and both forms test `early != key + 1`. If `key + 1 > 0x0FFF`, the old form
  is true (a 12-bit value differs from a larger one) and the new form is `None != Some(_)`,
  true. In the `None` arm of `:197-200`, `key = early - 1`, so both are false.
- `compiler/src/wasm/mod.rs:26`: add `pub use mir::stamp::early_key;`.
- `nightmonkey/src/main.rs:682-693`: `let key = env.stamp_ctors_tx.get(&script).map_or(0, |si| night_compiler::wasm::early_key(si.layout_id).unwrap_or(0));`,
  the `if key <= EARLY_KEY_MAX` block removed, the comment kept and shortened to say the
  ceiling is `early_key`'s. **Equivalence:** `(id + 1 <= MAX) ? id + 1 : 0` in both forms.

**What is and is not tested here.** Site 5 has the red test. Sites 6 and 7 are
behaviour-preserving rewrites of correct code: no Rust test reaches them cheaply (site 6
needs an inlined `new` across two scripts with a `Source`; site 7 is inside the tool's
`main`, and nothing in this repository reads the key half it writes, spec delta 6). Their
evidence is the equivalence above plus the emitted-code identity check in "Verification",
which fails if site 6 changes any program with an inlined constructor (mutant M14). If a
reviewer prefers not to touch sites 6 and 7 without a test of their own, leaving them as they
are is sound (both are correct today); the cost is two more copies of the rule. That is the
one open choice in this plan.

**2.3 Green.**

```sh
cargo test -p night-compiler --lib --locked early_key -- --test-threads=1 2>&1 | tail -12; echo "exit ${PIPESTATUS[0]}"
cargo test -p night-compiler --lib --locked 2>&1 | grep -E '^test result'; echo "exit ${PIPESTATUS[0]}"
```

Read `7 passed; 0 failed` with `130 filtered out`, then `137 passed; 0 failed`.

**2.4 Mutants.**

| Mutant | Must go red |
|---|---|
| M12 site 5 without the `early_key` test | `early_key_standalone_hint` at `k = 0x1000`; by aliasing at `0x2000`, `0x4000` (the guard it would build equals the keyless one) and `0x2001`, `0x4001` (key 1's), spec `:996-998` |
| M13 site 5 never hints (`false &&`) | `early_key_standalone_hint`, `K_OK` control |
| M14 site 6 always returns `None` (or compares `Some(early + 1)`) | no Rust test; the identity check of "Verification" must report differing files (run it for this mutant with a cargo-built host tool, see there). If it reports none, the identity corpus has no inlined constructor: add `tests/jit-test/night/mir-ctor-init-prop.js`-style input until it does, and say so |

---

## Verification (maps to AGENTS.md "Verification")

Machine: 4 cores, 15 GB RAM; one heavy job at a time, `-j4`. Every command prints its own exit
status; with a pipe, `set -o pipefail` or `${PIPESTATUS[0]}`.

**Disk (a prerequisite, measured while writing this plan).** `/home/user` has 6.6 GB free. A
debug `cargo test --workspace` leaves a 5.9 GB `target/` in the worktree; a CMake build
directory is 1.9 GB. They do not fit together with clippy's artifacts. Before starting, free
space or say so: `build-prh-base` and `build-prh-mut` (1.9 GB each, PR H's leftovers) are
candidates, but they belong to H's session: ask the user. Do the Rust checks first, remove
this worktree's own `target/`, then do the CMake build. If that still does not fit, stop and
report; do not delete another session's directory. (The user's instructions also allow an
`ec2-burst` machine for a full gate; tell the user before launching one.)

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
same tree as `bf5cae7` (`git diff --stat b74cc9c bf5cae7` is empty). Confirm before relying
on it, and fall back to building `bf5cae7` in a second directory if either line fails:

```sh
git -C /home/user/nightmonkey/.worktrees/pr-h diff --quiet bf5cae7 HEAD -- . ; echo "exit $?"      # 0
git -C /home/user/nightmonkey/.worktrees/pr-h status --porcelain | wc -l                          # 0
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
NIGHT_INPROC_STRICT=1 scripts/run-night-tests.sh "$B" > "$L/night-strict.log" 2>&1; echo "exit $?"; tail -1 "$L/night-strict.log"
NIGHT_INPROCESS_OFF=1 scripts/run-night-tests.sh "$B" > "$L/night-interp.log" 2>&1; echo "exit $?"; tail -1 "$L/night-interp.log"
```

The strict run matters for K: `guard.ctor` lowering now can return an error, and without
strict a function that failed to compile would be interpreted and every test still pass.
`tests/jit-test/night/mir-ctor-init-prop.js` carries `mir-has=init_field`: it fails in the
AOT lane if the constructing path were lost for small ids.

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
`WASMTIME="$W" scripts/snapshot-roundtrip.sh "$B"; echo "exit $?"` with its tier lines.

### Can K change emitted code for a real program?

**By construction, no, for a module whose layout ids are all below `0x0FFF`** (at most 4,095
layouts): at each site `early_key(id)` is `Some(id + 1)`, the constant is the same number, and
the operators are emitted in the same order (site 2 keeps `km`, `key`, `mine`, `ours`, then
`z`, `none`, `or`; site 4 keeps the loop order target, then prefixes; site 3 adds no
operator; sites 1, 5, 6, 7 compute the same values). **For a module with 4,096 or more
layouts, yes, on purpose:** ids from `0x0FFF` lose the dead or aliasing keyed arm, the hint
and the guard. Constructor rows are keyed first (`likelier/emit.rs:417-424`), so that takes
4,096 constructor layouts in one module.

**The check that confirms it.** The host tool compiles a program to one Wasm module; compare
the modules the base and the branch tools emit.

- What is compared: every section except the data section (id 11), by SHA-256 per section.
  The data section holds the wizened heap and is **not reproducible even with one binary**
  (measured at `bf5cae7`: two runs of `build-prh/bin/nightmonkey` on
  `tests/fixtures/snapshot-roundtrip/main.js` differ only in section 11, 2,333,762 against
  2,333,790 bytes; sections 1-7, 9, 10 and both custom sections are identical). The code
  section (id 10) is where every lowering constant of K lands.
- Corpus: all 147 files under `tests/jit-test` (12 of 12 tried compiled with the host tool),
  `tests/fixtures/snapshot-roundtrip/main.js`, and the first 300 files, sorted, of
  `$R/testsrc/js/src/jit-test/tests/basic`. About 2 s per compile.
- Procedure, as an uncommitted script in the scratch directory (not added to the repository:
  it is one-off evidence, not a gate): for each file run
  `"$X/bin/nightmonkey" --shell "$X/bin/js" "$f" -o "$out/$X-name.wasm"` for `X` in `BASE`,
  `B`; record the exit status of each; split each output into sections (a 20-line Python
  LEB128 walker: check the `\0asm` header, then `id`, `size`, hash) and compare.
- Pass: both tools agree on success or failure for every file; at least 147 files compiled
  on both sides (a lower count is a failure of the check, not a pass); zero files with a
  differing non-data section. Print `identity: <n> compared, <d> differing, <s> both-failed`.
- Controls that show it can fail: (i) base against base over the same corpus first: `0
  differing` (if not, the comparison means nothing: stop); (ii) one file's base output
  compared with another file's: must be reported as differing; (iii) mutant M14 built as a
  host tool only (`cargo build --release -p nightmonkey --no-default-features --features
  ff161 --features wizen,parallel`, as `CMakeLists.txt:300-301` does, in a separate
  `CARGO_TARGET_DIR`), run with `--shell "$B/bin/js"`: at least one differing file.
- Reach of the corpus: run the base tool once more per file with `--dump-facts <fresh path>`
  and take the largest value over the `ctor_stamps <script> = <key>` and
  `deleg_restamps <script> = <key>` lines. Expected far below 4,094. Report the maximum. A
  file at or above 4,094 is outside the identity claim: name it and inspect its diff by hand.
- Limit, stated in the report: this covers the host tool. The in-process lane runs the same
  compiler source built for wasm32; it is covered by the strict night and jit-test lanes
  (behaviour), not by a byte comparison.

`--dump-mir` text is not used for this: it shows the builder's output (sites 5, 6) but none of
the lowering constants (sites 1-4).

**What each check would show if K were wrong:** a keyed arm lost for a small id: the identity
check reports differing code sections, and construction-heavy night tests lose TYPES (slower,
`mir-has=init_field` fails if the hint is lost). A `guard.ctor` refused for a small id: the
strict lanes fail with the lowering error. A wrong boundary: `early_key_boundaries` and the
`K_OK` controls. An unrepresentable id still keyed: the `K_BAD` and every-`k` tests; no
JavaScript lane can show it.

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
| site 7 and the re-export | 4 |
| `use` in `lower.rs` | 1 |
| **Production, added or changed** | **about 47** (spec: 40-60) |
| Test helpers (`lower_mir_into`, `i32_const`, `key_arms`, `i32_stores`, the three MIR texts) | about 75 |
| Seven tests | about 190 |
| **Tests** | **about 265** |

Without sites 6 and 7 (the open choice of Task 2): about 41. The test-to-code ratio is high,
about 5.6 to 1, and it is the surface, not padding: five entry points, each at six boundary
values with a positive control, plus the every-`k` property the spec requires because the
aliasing set is wider than the samples (spec `:980-983`). Tasks: 2, as the spec says; four
commits (red, green, red, green) plus this plan.

## Spec deltas (found by reading `bf5cae7`; none is silently adopted)

1. **Seven conversion sites, not five.** The spec's five and their line numbers are right
   (`mir/stamp.rs:26-30`; `lower/stamps.rs:29`; `lower/inst_construct.rs:206-216`;
   `lower/stamps.rs:484-488`; `build/guards.rs:177-184`). Two more places hold the rule:
   `ctor_of_word` (`build/ctors.rs:190-206`, literal `0xFFF` and `early != key + 1`), which is
   the other root of a constructing type (an inlined `new`); and the snapshot tool's
   ctor-nslots key half (`nightmonkey/src/main.rs:682-693`), with its own range test. Both
   are correct today. The plan delegates both to `early_key` (6 lines), as behaviour-preserving
   rewrites; Task 2 names this as the open choice.
2. **`guard.ctor` at the lowering.** The spec says none is produced for an unrepresentable
   id. The builder then builds none; a `guard.ctor` that reaches the lowering anyway (MIR
   text) is refused with an error. The spec does not say this; it is the plan's choice.
3. **Reach is 4,096 and 8,192 layouts, not 16,384.** Section 10 (`:1339`) says the wrap needs
   more than 16,383 layouts. By the spec's own table (`:666-673`), confirmed in emitted
   constants by the prototype: behaviour changes from id `0x0FFF` (4,096 layouts; speed only),
   and `guard.ctor`'s false proof starts at `k = 0x2000`, a constructor with layout id 8,191,
   because the standalone hint is unchecked today. 16,384 is the threshold for the inline
   stamp and restamp only. A generated program with 8,192 constructors may be a practical
   JavaScript test after all; it is not planned here (spec `:1006`), and is put to the user
   as a question.
4. **The restamp table is not in MIR text.** The spec lists the inline restamp among the
   "real lowering entry points" to test. The parser reads only the table index
   (`mir/parse.rs:1319`); the test fills `mm.restamps` after parsing. PR T's dump change will
   make that unnecessary.
5. **A comment contradicts the code at site 1.** `mir/stamp.rs:15-17` says a key past the
   space means "SLOTS must not be seeded", and `wasm/mod.rs:1272` and `main.rs:685-686` say
   "SLOTS-unseeded"; the code seeds SLOTS on the keyless word (`:23-29`), and `:69-74`
   explains why that is sound. K keeps the code's behaviour, which is what the spec describes
   ("the allocation word for an out-of-range id is the keyless word", `:986-987`), and
   corrects the sentence in the function it edits. The other two comments are left; say so in
   the PR. The same comment cites a `translate.rs` `early_stamp_word` that does not exist.
6. **The ctor-nslots key half has no reader in this repository.** `ctor_nslots_patches` is
   `vec![]` in both tiers (`baseline/mod.rs:67`, `mir/mod.rs:319`) and nothing under
   `runtime/` or `shell/` names the region; the tool still fills it. Not K's to remove;
   reported so the user can decide whether it is dead.
7. **`early_key` itself has no red-first test.** Its unit test lands with the function. The
   red commits test it through the entry points that exist today.
8. **`build-prh` is the base reference, not a reusable build directory** (see "Verification").
9. **`early_key_alloc_word` is green from the start**, because site 1 already checks. It is
   kept as a characterization test with a mutant.

## Review log

(empty)
