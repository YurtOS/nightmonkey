//! AOT Wasm codegen: the opcode-translation engine.
//!
//! Abstract-interprets a script's bytecode into a waffle SSA `FunctionBody`
//! honoring the JS-to-JS ABI (`(cx, sp, argc, retval_out, script,
//! new_target) -> err`),
//! rooting, and operand-location tracking. It emits the **generic-helper**
//! forms for property access and calls, plus guarded dynamic fast paths driven
//! by the intraprocedural prepass and the likely-facts hints.
//!
//! Each op has one `(Block, AbstractState)` entry and one exit.
//!
//! Selection is **capability-gated** (`is_supported`): a script is compiled
//! iff every op it contains is translatable; otherwise it is left interpreted
//! (`nightFuncIndex = 0`). A script is never partially compiled -- that would be
//! a miscompile, not a fallback.

use waffle::{
    Block, BlockTarget, Func, FuncDecl, FunctionBody, Memory, MemoryArg, Module, Operator,
    Signature, SignatureData, Table, Terminator, Type, Value, ValueDef,
};

use crate::bytecode::{JSOp, OpcodeVisitor, Script};
use crate::options::Options;
use crate::source::Source;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

/// Resolved runtime-helper function indices in the merged module + the shared
/// memory, threaded into the translator so it can emit calls to the runtime
/// helper ABI.
#[derive(Clone, Copy)]
pub struct Helpers {
    pub mem: Memory,
    /// The shared JS-to-JS compiled-body ABI signature `(cx, sp, argc,
    /// retval_out, script,
    /// new_target i64) -> err`. Every compiled body has this type, and a
    /// specialized call site `call_indirect`s through it.
    pub night_abi_sig: Signature,
    /// The shared `__indirect_function_table` (C function-pointer table). The
    /// appended bodies live here; a specialized call dispatches through it with
    /// the callee's `nightFuncIndex`.
    pub indirect_table: Table,
    /// An inert `night_abi_sig` function used as the initial target of a Direct
    /// call's emitted `call` instruction. After placement the caller rewrites the
    /// `function_index` to the resolved callee (and the constant-folded guard to
    /// take the direct arm); a callee that turned out uncompiled leaves the call
    /// pointing here in the dead (folded-out) arm, so it is never executed. It
    /// must exist with the right signature so the dead arm still validates.
    pub direct_call_stub: Func,
    /// The WIDENED ABI for compiled-to-compiled direct calls (call-round
    /// part 2): same params, multivalue returns `(err, eff)` where `eff`
    /// is the effect-provenance flag (1 = this invocation provably ran no
    /// GC and no heap mutation, so the caller's facts survive; 0 = assume
    /// everything). MIR and baseline bodies carry this signature; the C-visible
    /// funcref table holds per-script `night_abi_sig` adapters that call
    /// the body and drop `eff`, so runtime entries and `call_indirect`
    /// never see multivalue.
    pub night_abi_sig2: Signature,
    /// The AOT regex matchers' all-i32 signature `(input, length, start,
    /// output regs, backtrack stack, its elems) -> status`, for MIR's
    /// regexp arm's `call_indirect` (Wasm compares function types
    /// structurally, so this is the matchers' own type).
    pub regex_matcher_sig: Signature,
    /// Inert `night_abi_sig2` stub: the initial target of a widened direct
    /// call, rewritten at placement exactly as `direct_call_stub`.
    pub direct_call_stub2: Func,
    /// `night_runtime_add(cx, a, b, out) -> ok` (generic JS `+`).
    pub add: Func,
    /// `night_runtime_concat(cx, top, a, b) -> ok`: string concat for a
    /// pair the compiled arm proved both-string. Quiet alloc -- no user
    /// code, no pre-existing-heap writes.
    pub concat: Func,
    /// `night_runtime_call(cx, top, frame, argc, callerSp) -> ok` (generic
    /// call; `callerSp` is the calling frame's base).
    pub call: Func,
    /// `night_runtime_call` for a `CallIter`/`CallContentIter` site: a
    /// primitive callee reports the iterable as not iterable.
    pub call_iter: Func,
    /// `night_runtime_native_dispatch(cx, top, sp, argc, callerSp) -> ok`: lean native invoke
    /// for a callee already proved (by identity cell) a pristine builtin --
    /// recursion check + AutoRealm + `fun->native()`, no classify/apply/rope
    /// machinery. Used by the String.prototype direct-dispatch arms (Part B).
    pub native_dispatch: Func,
    /// `night_runtime_apply_fwd(cx, top, applyFn, target, this, callerSp, callerArgc)
    /// -> ok`: compile-time apply-forward for `T.apply(this,arguments)`.
    pub apply_fwd: Func,
    /// `night_runtime_construct(cx, sp, argc, out) -> ok` (generic `new`; the frame is
    /// `[callee, this_placeholder, arg0..arg_{argc-1}, newTarget]`).
    pub construct: Func,
    /// `night_runtime_set_property(cx, recv, atomId, val) -> ok`: the generic
    /// property set helper.
    pub set_property: Func,
    /// `night_runtime_get_prop_ic_miss(cx, top, recv, atomId, cacheIdx) -> ok`
    /// (the property-IC miss helper): the
    /// miss helper behind the inline GetProp hit path. The compiled body emits
    /// the shape/generation/holder guards + slot load inline and calls this only
    /// on a miss (generic get + populate the linear-memory inline cache way).
    pub get_prop_ic_miss: Func,
    /// `night_runtime_set_prop_ic_miss(cx, top, recv, atomId, val, cacheIdx) ->
    /// ok` (the property-IC miss helper):
    /// the miss helper behind the inline SetProp hit path. The body emits the
    /// shape+gen guard + barriered slot store inline and calls this only on a miss
    /// (generic set + populate the linear-memory inline cache way).
    pub set_prop_ic_miss: Func,
    /// `night_runtime_get_gname(cx, atomId, out) -> ok` (global-name read).
    pub get_gname: Func,
    /// `night_runtime_get_element(cx, recv, key, out) -> ok` (element read).
    pub get_element: Func,
    /// `night_runtime_set_element(cx, recv, key, val) -> ok` (element write).
    pub set_element: Func,
    /// In-module `night_ta_get(objptr, idx) -> boxed` (magic bits = miss):
    /// polymorphic typed-array element read for sites with no (or a wrong)
    /// compile-time kind prediction. Pure leaf (no GC, no engine crossing).
    pub ta_get_poly: Func,
    /// In-module `night_ta_set(objptr, idx, val) -> stored?` (0 = miss): the
    /// store-side twin of `ta_get_poly`. Pure leaf.
    pub ta_set_poly: Func,
    /// In-module `night_ic_get(recvBoxed, atomId, wayBase) -> boxed` (magic
    /// bits = miss): the generic property-get IC probe, emitted once and
    /// called from every fact-free read site. Pure leaf.
    pub ic_get_poly: Func,
    /// In-module `night_ic_set_cold(shape, way_base, atom) -> packed`:
    /// the fact-free SetProp cold validation (mega probe + transition
    /// guards), once per module (see `build_ic_set_cold_helper`).
    pub ic_set_cold: Func,
    /// In-module `night_elem_mega_get(objptr, keyBoxed) -> boxed` (magic
    /// bits = miss): by-value string-keyed element read through the mega-get
    /// table's elem key namespace. Pure leaf.
    pub elem_mega_get: Func,
    /// In-module `night_elem_mega_set_probe(objptr, keyBoxed) -> entry`
    /// (0 = miss): the write-side probe; the site does the barriered store
    /// off the returned row. Pure leaf.
    pub elem_mega_set_probe: Func,
    /// `night_runtime_census(kind, id) -> 0`: the dynamic per-site counter
    /// behind `Instrumentation::census`. `None` when the shell predates the
    /// helper -- a snapshot taken from an older build still compiles, it just
    /// cannot be instrumented.
    pub census: Option<Func>,
    /// In-module `night_call_classify(calleeBoxed, cellAddr, trashAddr) ->
    /// (funcidx, script, isNative)`: the generic callee classify behind every
    /// call site's inline cell probe. Leaf; writes the cell row only.
    pub call_classify: Func,
    /// In-module `night_elem_append_check(objptr, elements, initlen, idx) ->
    /// (row << 32) | elemAddr` (0 = no): proves a dense append or hole store
    /// is legal and returns where to put it. Pure leaf; the stores stay at
    /// the site, which is what keeps their receiver classification.
    pub elem_append_check: Func,
    /// `night_runtime_binop(cx, kind, a, b, out) -> ok` (generic Sub/Mul/Div/Mod/bitops).
    pub binop: Func,
    /// `night_runtime_compare(cx, kind, a, b, out) -> ok` (generic compares -> boolean).
    pub compare: Func,
    /// `night_runtime_string(cx, atomId, out) -> ok` (string constant from atom table).
    pub string: Func,
    /// `night_runtime_get_intrinsic_cell(cx, top, atomId, cellAddr) -> ok`: resolve a
    /// self-hosted intrinsic by name and populate the per-intrinsic value
    /// cell (tenured values only; the region is zeroed on major GC). The
    /// slow arm behind the inline armed-cell read.
    pub get_intrinsic_cell: Func,
    /// `night_runtime_get_intrinsic(cx, atomId, out) -> ok` (self-hosted intrinsic
    /// value by name; may lazily clone from the self-hosting zone).
    pub get_intrinsic: Func,
    /// `night_runtime_str_chars_eq(aPtr, bPtr) -> 0/1` (pure leaf): char equality of
    /// two linear same-length strings (the inline compare arm's residual).
    pub str_chars_eq: Func,
    /// `night_runtime_tonumeric(cx, a, out) -> ok` (ToNumeric coercion).
    pub tonumeric: Func,
    /// `night_runtime_pos(cx, top, a) -> ok` (ToNumber; unlike ToNumeric, throws on
    /// BigInt) -- the `Pos` slow path.
    pub pos: Func,
    /// `night_runtime_neg(cx, top, a) -> ok` (`NegOperation`: ToNumeric + negate) --
    /// the `Neg` non-number slow path.
    pub neg: Func,
    /// `night_runtime_instanceof(cx, top, l, r) -> ok` (the full `instanceof`
    /// operator incl. Symbol.hasInstance; boxed boolean out).
    pub instanceof_: Func,
    /// `night_runtime_del_prop(cx, top, val, atomId, strict) -> ok`
    /// (`delete obj.name`; boxed boolean out; strict throws on
    /// non-configurable).
    pub del_prop: Func,
    /// `night_runtime_mutate_proto(cx, top, obj i64, proto i64) -> ok`: object-literal
    /// `__proto__: expr` (`JSOp::MutateProto`); sets `obj`'s prototype to
    /// `proto` when `proto` is object-or-null, else a no-op. Leaves `obj`.
    pub mutate_proto: Func,
    /// `night_runtime_init_home_object(cx, top, fn i64, homeObj i64) -> ok`:
    /// `JSOp::InitHomeObject`; stores `homeObj` as `fn`'s `[[HomeObject]]`. Leaves
    /// `fn`.
    pub init_home_object: Func,
    /// `night_runtime_super_base(cx, top, callee i64) -> ok`: `JSOp::SuperBase`; writes
    /// the callee method's home-object `[[Prototype]]` (object-or-null).
    pub super_base: Func,
    /// `night_runtime_super_fun(cx, top, callee i64) -> ok`: `JSOp::SuperFun`; writes the
    /// derived-ctor `[[Prototype]]` (object-or-null). Unreachable for now.
    pub super_fun: Func,
    /// `night_runtime_get_prop_super(cx, top, recv i64, superBase i64, atomId i32) -> ok`:
    /// `JSOp::GetPropSuper`; GetProperty(superBase, name) with `recv` receiver.
    pub get_prop_super: Func,
    /// `night_runtime_get_elem_super(cx, top, recv i64, key i64, superBase i64) -> ok`:
    /// `JSOp::GetElemSuper`; computed-key variant.
    pub get_elem_super: Func,
    /// `night_runtime_set_prop_super(cx, top, recv i64, superBase i64, atomId i32, val
    /// i64, strict i32) -> ok`: `JSOp::SetPropSuper`/`StrictSetPropSuper`; writes
    /// `val` back to the out-slot.
    pub set_prop_super: Func,
    /// `night_runtime_set_elem_super(cx, top, recv i64, key i64, superBase i64, val i64,
    /// strict i32) -> ok`: `JSOp::SetElemSuper`/`StrictSetElemSuper`.
    pub set_elem_super: Func,
    /// `night_runtime_tostring(cx, top, v i64) -> ok`: `JSOp::ToString` (template-literal
    /// coercion); writes `ToString(v)` to the out-slot. May GC/throw.
    pub tostring: Func,
    /// `night_runtime_pow(cx, top, a i64, b i64) -> ok`: `JSOp::Pow` (`**`); generic
    /// numeric/bigint exponentiation to the out-slot. May GC/throw.
    pub pow: Func,
    /// `night_runtime_check_obj_coercible(cx, top, v i64) -> ok`: `JSOp::CheckObjCoercible`
    /// -- throws a TypeError if `v` is null/undefined, else leaves it.
    pub check_obj_coercible: Func,
    /// `night_runtime_check_class_heritage(cx, top, v i64) -> ok`:
    /// `JSOp::CheckClassHeritage` -- throws if `v` is not a constructor or null.
    pub check_class_heritage: Func,
    /// `night_runtime_create_generator(cx, top, callee i64, env i64) -> ok`:
    /// `JSOp::Generator` -- create the GeneratorObject for this frame
    /// (callee/env/subtype). May GC; result to the out-slot.
    pub create_generator: Func,
    /// `night_runtime_gen_suspend(cx, gen i64, k i32, locals_ptr i32, nlocals i32,
    /// ops_ptr i32, nops i32, env i64) -> i32`: save the frame's locals +
    /// live operands into the generator's stack storage and mark it
    /// suspended at resume index `k`. Leaf (in-capacity dense writes; no GC).
    pub gen_suspend: Func,
    /// `night_runtime_gen_restore(cx, gen i64, locals_ptr i32, nlocals i32,
    /// env_ptr i32, ops_ptr i32) -> i32`: copy the generator's saved state
    /// back into the frame (locals, operands, env head), mark it running.
    /// Leaf (no GC); returns the restored operand count (unused).
    pub gen_restore: Func,
    /// `night_runtime_gen_check_resume(cx, top, gen i64, val i64, kind i32,
    /// rval_addr i32) -> ok`: non-Next resume kinds; always raises -- Throw:
    /// pending exception = val; Return: stages val in the frame's rval slot
    /// and raises the JS_GENERATOR_CLOSING magic (finallys run; the
    /// generator error epilogue converts it into a normal return).
    pub gen_check_resume: Func,
    /// `night_runtime_gen_closing(cx) -> i32`: if the pending exception is the
    /// JS_GENERATOR_CLOSING magic, clear it and return 1 (the error
    /// epilogue then returns the rval register normally); else 0. Leaf.
    pub gen_closing: Func,
    /// `night_runtime_gen_final(cx, top, gen i64) -> ok`: `JSOp::FinalYieldRval` --
    /// close the completed generator (the interpreter's finalSuspend).
    pub gen_final: Func,
    /// `night_runtime_async_await(cx, top, gen i64, val i64) -> ok`:
    /// `JSOp::AsyncAwait` -- register the await continuation; the promise
    /// the initial call returns goes to the out-slot.
    pub async_await: Func,
    /// `night_runtime_async_resolve(cx, top, gen i64, val i64) -> ok`:
    /// `JSOp::AsyncResolve` -- fulfill the result promise (to the out-slot).
    pub async_resolve: Func,
    /// `night_runtime_async_reject(cx, top, gen i64, reason i64, stack i64) -> ok`:
    /// `JSOp::AsyncReject` -- reject the result promise (to the out-slot).
    pub async_reject: Func,
    /// `night_runtime_can_skip_await(cx, top, val i64) -> ok`: `JSOp::CanSkipAwait`
    /// -- boolean to the out-slot.
    pub can_skip_await: Func,
    /// `night_runtime_maybe_extract_await(cx, top, val i64, canSkip i32) -> ok`:
    /// `JSOp::MaybeExtractAwaitValue` -- the (maybe-)extracted value to the
    /// out-slot.
    pub maybe_extract_await: Func,
    /// `night_runtime_check_is_obj(cx, top, v i64, kind i32) -> ok`: `JSOp::CheckIsObj`
    /// -- throws a TypeError if `v` is not an object, else leaves it.
    pub check_is_obj: Func,
    /// `night_runtime_check_this(cx, top, v i64) -> ok`: `JSOp::CheckThis` -- throws a
    /// ReferenceError if `this` is the uninitialized-lexical magic, else leaves it.
    pub check_this: Func,
    /// `night_runtime_check_lexical(cx, top, v i64, script i32, pc i32) -> ok`:
    /// `JSOp::CheckLexical`/`CheckAliasedLexical` -- throws a TDZ ReferenceError
    /// if `v` is the uninitialized-lexical magic, else leaves it.
    pub check_lexical: Func,
    /// `night_runtime_throw_set_const(cx, top, script i32, pc i32)`: `JSOp::ThrowSetConst`
    /// -- unconditionally throws the const-reassignment TypeError.
    pub throw_set_const: Func,
    /// `night_runtime_push_lexical_env(cx, top, env i64, script i32, pc i32) -> ok`:
    /// `JSOp::PushLexicalEnv` -- creates a block lexical env for the scope at
    /// `pc` over `env`, writing the new env to the out-slot.
    pub push_lexical_env: Func,
    /// `night_runtime_push_class_body_env(cx, top, env i64, script i32, pc i32) -> ok`:
    /// `JSOp::PushClassBodyEnv` -- like `push_lexical_env` but a class-body env.
    pub push_class_body_env: Func,
    /// `night_runtime_freshen_lexical_env(cx, top, env i64) -> ok`:
    /// `JSOp::FreshenLexicalEnv` -- clones the current block lexical env.
    pub freshen_lexical_env: Func,
    /// `night_runtime_recreate_lexical_env(cx, top, env i64) -> ok`:
    /// `JSOp::RecreateLexicalEnv` -- recreates the current block lexical env.
    pub recreate_lexical_env: Func,
    /// `night_runtime_init_glexical(cx, top, val i64, script i32, pc i32) -> ok`:
    /// `JSOp::InitGLexical` -- initializes the global lexical binding named at
    /// `pc` with `val` (clears the TDZ); leaves `val` on the stack.
    pub init_glexical: Func,
    /// `night_runtime_get_name(cx, top, env i64, atomId i32, forTypeof i32) -> ok`:
    /// `JSOp::GetName` -- scope-chain name read over the env head.
    pub get_name: Func,
    /// `night_runtime_bind_name(cx, top, env i64, atomId i32) -> ok`: `JSOp::BindName`
    /// -- push the env a subsequent `SetName` assigns into.
    pub bind_name: Func,
    /// `night_runtime_get_bound_name(cx, top, env i64, atomId i32) -> ok`:
    /// `JSOp::GetBoundName` -- read the name from an already-bound env.
    pub get_bound_name: Func,
    /// `night_runtime_bind_unqualified_name(cx, top, env i64, atomId i32) -> ok`:
    /// `JSOp::BindUnqualifiedName` -- binding resolution for a `name =` store.
    pub bind_unqualified_name: Func,
    /// `night_runtime_bind_var(cx, top, env i64) -> ok`: `JSOp::BindVar` -- the var
    /// environment object for the env head.
    pub bind_var: Func,
    /// `night_runtime_del_name(cx, top, env i64, atomId i32) -> ok`: `JSOp::DelName` --
    /// `delete name` (unqualified) -> boolean.
    pub del_name: Func,
    /// `night_runtime_push_var_env(cx, top, env i64, script i32, pc i32) -> ok`:
    /// `JSOp::PushVarEnv` -- push a VarEnvironmentObject onto the env chain.
    pub push_var_env: Func,
    /// `night_runtime_enter_with(cx, top, env i64, val i64, script i32, pc i32) -> ok`:
    /// `JSOp::EnterWith` -- push a WithEnvironmentObject wrapping `val`.
    pub enter_with: Func,
    /// `night_runtime_throw_msg(cx, top, kind i32)`: `JSOp::ThrowMsg` -- unconditionally
    /// throws the error named by the ThrowMsgKind byte.
    pub throw_msg: Func,
    /// `night_runtime_builtin_object(cx, top, kind i32) -> ok`: `JSOp::BuiltinObject` --
    /// the builtin object named by the BuiltinObjectKind byte to the out-slot.
    pub builtin_object: Func,
    pub builtin_object_cell: Func,
    /// `night_runtime_arguments(cx, top, sp, argc) -> ok`: build the (unmapped)
    /// arguments object from the frame at `sp`.
    pub arguments_: Func,
    /// `night_runtime_arguments_env(cx, top, sp, argc, env i64) -> ok`: build the
    /// arguments object passing the activation's environment head as the scope
    /// chain, so a mapped args object whose formals are closed over forwards
    /// `arguments[i]` to the CallObject slot (see `MaybeForwardToCallObject`).
    /// Used in the prologue of a mapped script that also closes over bindings.
    pub arguments_env: Func,
    /// `night_runtime_box_nonstrict_this(cx, top, this) -> ok`: the sloppy
    /// `FunctionThis` slow arm -- null/undefined -> the global `this`,
    /// primitives -> wrapper objects (boxed object out). May GC/throw.
    pub box_nonstrict_this: Func,
    /// `night_runtime_get_mapped_arg(argsobj, i) -> value`: mapped-arguments formal
    /// read through the args object (the canonical location once created).
    /// Infallible leaf.
    pub get_mapped_arg: Func,
    /// `night_runtime_set_mapped_arg(argsobj, i, value)`: mapped-arguments formal
    /// write through the args object (runs the GCPtr barriers). Leaf.
    pub set_mapped_arg: Func,
    /// `night_runtime_in(cx, top, id, obj) -> ok` (`key in obj`; boxed boolean out).
    pub in_: Func,
    /// `night_runtime_has_own(cx, top, id, val) -> ok` (boxed boolean out).
    pub has_own: Func,
    /// `night_runtime_to_property_key(cx, top, val) -> ok` (coerced key out).
    pub to_property_key: Func,
    /// `night_runtime_del_elem(cx, top, val, key, strict) -> ok` (boxed boolean out).
    pub del_elem: Func,
    /// `night_runtime_global_this(cx, top) -> ok` (the global lexical this out).
    pub global_this: Func,
    /// `night_runtime_regexp(cx, top, script, index) -> ok` (cloned regexp out).
    pub regexp: Func,
    /// `night_runtime_init_prop_getset(cx, top, obj, atomId, fn, kind) -> ok`:
    /// object-literal accessor definition (kind bit0=setter, bit1=hidden).
    pub init_prop_getset: Func,
    /// `night_runtime_to_boolean(cx, a) -> i32` (JS ToBoolean; a pure structural test --
    /// never runs user code, allocates, or throws, so no rooting/err handshake).
    pub to_boolean: Func,
    /// `night_runtime_typeof(cx, a) -> u64` (boxed string): the `typeof` operator. The
    /// result is a runtime-pinned common atom, so this is a leaf (no GC/throw).
    pub typeof_: Func,
    /// `night_runtime_typeof_eq(cx, a, operand) -> i32` (0/1): the fused
    /// `typeof a CMP "type"` (`TypeofEq`); infallible leaf.
    pub typeof_eq: Func,
    /// `night_runtime_regexp_leaf(cx, re, str, forTest) -> i64`: the
    /// pristine RegExp exec/test decided by a leaf, magic bits to take the
    /// call.
    pub regexp_leaf: Func,
    /// `night_runtime_constant_strict_eq(cx, a, operand) -> i32` (0/1): strict-equality of
    /// `a` against an immediate constant (`StrictConstantEq`/`Ne`); infallible
    /// leaf. The `Ne` form negates the result in the translator.
    pub constant_strict_eq: Func,
    /// `night_runtime_bind_unqualified_gname(cx, top, atomId) -> ok`: push the binding
    /// object for a global-name assignment (`BindUnqualifiedGName`). May GC/throw.
    pub bind_unqualified_gname: Func,
    /// `night_runtime_set_name(cx, top, env, atomId, val, strict) -> ok`: assign `val` to
    /// `name` on the binding object `env` (`SetGName`/`SetName` + strict forms).
    /// May GC/throw.
    pub set_name: Func,
    /// `night_runtime_new_object(cx, out) -> ok` (empty `{}` plain object literal).
    pub new_object: Func,
    /// `night_runtime_new_array(cx, length, out) -> ok` (array literal of given length).
    pub new_array: Func,
    /// `night_runtime_init_prop(cx, obj, atomId, val, attrs) -> ok` (define own data
    /// property on an object/array literal under construction).
    pub init_prop: Func,
    /// `night_runtime_init_elem(cx, top, obj, key, val, attrs, cacheIdx) -> ok` (define
    /// own indexed data property on an object/array literal under construction;
    /// `cacheIdx` is a hidden define's site, `u32::MAX` for none).
    pub init_elem: Func,
    /// `night_runtime_init_elem_getset(cx, top, obj, key, fn, kind) -> ok`: object-literal
    /// accessor with a computed key (`InitElemGetter`/`Setter` + Hidden forms;
    /// kind bit0=setter, bit1=hidden). May GC/throw (ToPropertyKey).
    pub init_elem_getset: Func,
    /// `night_runtime_check_private_field(cx, top, obj, key, cond, kind) -> bool`: private
    /// brand/presence check (`CheckPrivateField`); throws per the ThrowCondition.
    pub check_private_field: Func,
    /// `night_runtime_new_private_name(cx, top, atomId) -> symbol`: create a private-name
    /// symbol for a `#x` class member (`NewPrivateName`). May GC.
    pub new_private_name: Func,
    /// `night_runtime_env_setup(cx, sp, out) -> ok` (the environment
    /// prologue): build the function's
    /// environment head -- its CallObject (over `callee->environment()`) when the
    /// callee `needsCallObject`, else `callee->environment()` itself -- and write
    /// it boxed to `*out`. May GC (allocates the CallObject).
    pub env_setup: Func,
    /// `night_runtime_get_aliased(cx, env, hops, slot) -> u64` (boxed value): walk `hops`
    /// enclosing links from `env`, read environment slot `slot`. Leaf (no GC/throw).
    pub get_aliased: Func,
    /// `night_runtime_set_aliased(cx, env, hops, slot, val)`: walk `hops`, write the slot.
    /// Leaf (no GC/throw).
    pub set_aliased: Func,
    /// `night_runtime_lambda(cx, env, script, func_index, out) -> ok`: clone the function
    /// template `script->getFunction(func_index)` capturing `env`. May GC.
    pub lambda: Func,
    /// `night_runtime_exception(cx, out) -> ok`: get and clear the pending
    /// exception (the `Exception` op). May fail (interrupt) -> err edge.
    pub exception: Func,
    /// `night_runtime_throw(cx, val)`: set `val` as the pending exception with a
    /// captured stack (the `Throw` op). May GC.
    pub throw: Func,
    /// `night_runtime_throw_with_stack(cx, val, stack)`: re-throw `val` with the
    /// saved exception `stack` (the `ThrowWithStack` op, finally re-raise).
    pub throw_with_stack: Func,
    /// `night_runtime_get_exception_for_finally(cx, exc_out, stack_out)`: get the
    /// pending exception value + stack and clear it, for a finally's exceptional
    /// entry (which pushes `[exception, exceptionStack, true]`).
    pub get_exception_for_finally: Func,
    /// `night_runtime_global_decl_instantiation(cx, top, script, gcthingIndex) -> ok`:
    /// instantiate the hoisted global `function`/`var` declarations onto the
    /// global (the `GlobalOrEvalDeclInstantiation` op, pc 0 of a global script).
    /// May GC (creates bindings); no operand-stack effect.
    pub global_decl_instantiation: Func,
    /// `night_runtime_iter(cx, top, val) -> ok` (for-in): build the property iterator
    /// (boxed object to the out-slot). May GC/throw.
    pub iter_: Func,
    /// `night_runtime_more_iter(cx, iter) -> u64`: the next property name, or the
    /// NO_ITER magic when exhausted. Leaf.
    pub more_iter: Func,
    /// `night_runtime_end_iter(cx, iter)`: close the iterator (leaf; also called on
    /// exception unwind through a ForIn try-note range).
    pub end_iter: Func,
    /// `night_runtime_post_whole_cell(cx, cell i32)`: the whole-cell post
    /// barrier for a tenured cell a compiled for-in start stored a nursery
    /// object in (leaf).
    pub post_whole_cell: Func,
    /// `night_runtime_close_iter_for_exception(cx, top, done i64, iter i64)`: exception
    /// unwind through a `Destructuring` try-note -- close the destructuring
    /// iterator unless `done` is truthy, via IteratorCloseForException (which
    /// preserves the pending exception). May GC/throw (runs `return()`).
    pub close_iter_for_exception: Func,
    /// `night_runtime_symbol(cx, code i32) -> i64` (leaf): push the well-known symbol
    /// named by the `SymbolCode` byte (`JSOp::Symbol`, e.g. `@@iterator`).
    pub symbol: Func,
    /// `night_runtime_optimize_get_iterator(cx, v i64) -> i32` (leaf): the
    /// `OptimizeGetIterator` predicate -- `v` is an array with the default
    /// iteration protocol (for-of/destructuring fast-path gate).
    pub optimize_get_iterator: Func,
    /// `night_runtime_close_iter(cx, top, iter i64, kind i32) -> ok`: `JSOp::CloseIter`
    /// -- IteratorClose on `iter` with the CompletionKind byte. May GC/throw.
    pub close_iter: Func,
    /// `night_runtime_to_async_iter(cx, top, iter i64, next i64) -> ok`:
    /// `JSOp::ToAsyncIter` -- async-from-sync iterator wrapper to the out-slot.
    pub to_async_iter: Func,
    /// `night_runtime_spread_call(cx, top, callee i64, this i64, arr i64, newTarget i64,
    /// constructing i32) -> ok`: `JSOp::SpreadCall`/`SpreadNew` -- call/construct
    /// `callee` spreading the packed array `arr`; result to the out-slot.
    pub spread_call: Func,
    /// `night_runtime_optimize_spread_call(cx, top, v i64) -> ok`:
    /// `JSOp::OptimizeSpreadCall` -- forward-array-or-undefined to the out-slot.
    pub optimize_spread_call: Func,
    /// `night_runtime_object(cx, script, gcthingIndex) -> u64` (boxed object): push the
    /// precompiled object `script->getObject(gcthingIndex)` (the `Object` op, a
    /// run-once frozen object literal). Leaf: a load of an already-rooted GC
    /// pointer (no GC/throw).
    pub object: Func,
    /// `night_runtime_post_write_barrier(ownerBits, slot, valBits)` (leaf): the
    /// generational post-write barrier slow path for an inlined static fixed-slot
    /// store. The translator inlines the raw `store_i64` and the is-GC-thing/
    /// is-nursery check, calling this only when a nursery pointer is stored (to
    /// record the (owner, slot) store-buffer edge -- `HeapSlot::post`). A
    /// store-buffer append never moves objects, so no rooting/err handshake.
    /// The pre-write (incremental-marking) barrier is separate:
    /// `pre_write_barrier` below.
    pub post_write_barrier: Func,
    /// `night_runtime_pre_write_barrier(valBits)` (leaf): the pre-write (incremental-
    /// marking / sab) barrier slow path. The translator inlines the gate -- it
    /// reads the zone's `needsIncrementalBarrier` flag (`cx->zone()->...`) inline
    /// and, only when set (active incremental marking), reads the old slot value
    /// and calls this to mark it (before the store overwrites it). Marking is
    /// non-moving, so no rooting/err handshake.
    pub pre_write_barrier: Func,
    /// `night_runtime_post_write_barrier_elem(ownerBits, index, valBits)` (leaf): the
    /// generational post-write barrier for an inlined dense-element store. Like
    /// `post_write_barrier` but records the **element** store-buffer edge
    /// (`HeapSlot::Element`) -- a different edge than the slot one. The driver
    /// inlines the raw element `store_i64` and the is-GC-thing/is-nursery check,
    /// calling this only on a nursery-pointer store. The helper converts the
    /// logical `index` to the unshifted store-buffer index from the owner (so a
    /// post-`.shift()` array records the right edge). No rooting/err handshake.
    pub post_write_barrier_elem: Func,
    /// `night_runtime_resolve_global_slot_guarded(cx, bindingId) -> u32` (leaf): the
    /// no-TI variant -- caches `[entry, globalShape]` only for an own plain
    /// data slot of the global object (not lexically shadowed); returns 0
    /// ("not cacheable"), sending the site to the char-based helper.
    pub resolve_global_slot_guarded: Func,
    /// `night_runtime_binding_written(bindingId)` (leaf): the inline
    /// `SetGName` store unarmed the binding's value-fuse cell; re-arm it.
    pub binding_written: Func,
    /// Linear-memory base address of the `gGlobalSlots` region (one `u32`
    /// per binding id; zero = unresolved). The inline `GetGName` reads
    /// `i32.load(global_slots_base + 4 * binding_id)`.
    pub global_slots_base: u32,
    /// Linear-memory base of the inline property-IC region. A GetProp IC
    /// site `cacheIdx` reads way `w` at `prop_ic_base + cacheIdx*INLINE_IC_STRIDE
    /// + w*INLINE_IC_WAY_BYTES` (fields: recvShape, ownFixedOff, holderPtr,
    /// holderShape, slotEnc). Written by the miss helper; zero == empty way.
    pub prop_ic_base: u32,
    /// Linear-memory address of the single `u32` inline-IC generation
    /// counter (bumped by the reactor's major-GC callback). The inline guard
    /// compares it against each way's cached generation.
    pub prop_ic_gen_base: u32,
    /// Static per-layout add-check bound table base (the retired guard
    /// cells' region, stride 8): word 0 of each entry holds the byte-offset
    /// bound `FIXED_SLOTS_BASE + 8 * maxExtPrefixLen` the unknown-receiver
    /// add arms compare assigned slot offsets against (0 = unfilled ->
    /// conservative clear). Filled by the runtime at install from the
    /// layout blob.
    pub this_cells_base: u32,
    /// Observed-slot layout table base: one row per layout id (stride 40:
    /// u32 published-count + 16 x u16 observed slots), published write-once
    /// by the runtime validator. In observed-slot mode the layout arms read
    /// each field's slot from here instead of assuming index == slot.
    pub this_slots_base: u32,
    /// Linear-memory base of the global megamorphic get table
    /// (`MEGA_GET_SIZE` direct-mapped entries of `MEGA_GET_ENTRY_BYTES`,
    /// keyed by hash(receiver shape, atomId); GC-zeroed). Poly GetProp sites
    /// (mono way holds the sentinel) probe it inline.
    pub mega_get_base: u32,
    /// The set-side megamorphic table (`MEGA_SET_SIZE` x
    /// `MEGA_SET_ENTRY_BYTES`, same hash; GC-zeroed). Poly SetProp sites
    /// probe it inline (barriered own-slot store on hit).
    pub mega_set_base: u32,
    /// The dense-append cache region (`APPEND_CACHE_SIZE` x
    /// `APPEND_CACHE_ENTRY_BYTES`, shape-hashed; GC-zeroed). The SetElem
    /// append arm probes it inline; the generic set-element helper primes.
    pub append_cache_base: u32,
    /// The accessor-call cache (`ACCESSOR_CACHE_SIZE` x
    /// `ACCESSOR_CACHE_ENTRY_BYTES`, (shape, atom^kind)-hashed;
    /// GC-zeroed). Accessor-classified property sites probe it inline;
    /// the generic get/set miss helpers prime it.
    pub accessor_cache_base: u32,
    /// Linear-memory address of the startup-written pair `[&js::FunctionClass,
    /// &js::ExtendedFunctionClass]` (two u32 slots), for the inline callee
    /// classify's `is<JSFunction>` clasp compares.
    pub fn_class_slot: u32,
    /// Linear-memory address of the startup-written StaticStrings unit-string
    /// table base (JSString* per latin1 char < 128), for the inline string
    /// element fast path.
    pub static_strings_slot: u32,
    pub atom_table_slot: u32,
    /// Linear-memory address of the startup-written u32 pair holding the
    /// addresses of the nursery's `position_` and `currentEnd_` words (the
    /// same pair the JIT's bumpPointerAllocate uses). Zero == nursery
    /// allocation disabled (the alloc cells then never fill, so the inline
    /// arm never runs).
    pub nursery_pos_slot: u32,
    pub nursery_end_slot: u32,
    /// Linear-memory addresses of the u64 cells holding the boxed bits of the
    /// original String.prototype.charCodeAt / charAt (0 = unarmed; the GC
    /// callback re-arms after moves). The generic-call fallback compares the
    /// runtime callee against them to enter the inline char-access arm --
    /// callee identity subsumes a proto fuse: a monkeypatched prototype hands
    /// the site a different callee value and the guard self-misses.
    pub str_ccat_cell: u32,
    pub str_cat_cell: u32,
    /// As above for the original String.fromCharCode (static method; the
    /// inline arm serves codes < 256 from the static unit-string table).
    pub str_fcc_cell: u32,
    /// Linear-memory slot holding the address of the engine's
    /// OptimizeStringCharOpsFuse guard word (Watchtower pops it on any
    /// mutation of the char-op methods -- set, defineProperty, delete).
    /// Guard: load slot, load word, == 0 means intact. The reactor points
    /// the slot at a permanently-popped word when the fuse is unavailable.
    pub str_fuse_addr_slot: u32,
    /// Linear-memory slot holding the address of the runtime's
    /// HasSeenObjectEmulateUndefinedFuse guard word (popped when the first
    /// shape of an emulates-undefined class is created). While the word is
    /// 0 the loose-eq nullish and truthiness arms skip the per-operand
    /// clasp walk.
    pub dda_fuse_addr_slot: u32,
    /// Linear-memory slot holding &js::ArrayObject::class_ (startup-written;
    /// the inline array-length arm's clasp identity compare).
    pub array_class_slot: u32,
    /// Base of the two startup-written arguments class pointers
    /// (`[mapped @0, unmapped @4]`); the inline `arguments.length` arm's
    /// clasp identity guard.
    pub args_class_base: u32,
    /// Base of the string-literal inline-materialization block (32 bytes):
    /// `[emptyString u32 @0]` (startup-written permanent atom, never zeroed),
    /// then the thin `[hdrWord @4, flagsWord @8, totalSize @12]` and fat
    /// `[hdrWord @16, flagsWord @20, totalSize @24]` replay triples the slow
    /// helper fills from its first nursery inline allocation of each kind
    /// (zeroed on major GC like the alloc cells). The JSOp::String inline
    /// path bump-allocates a fresh nursery inline Latin1 string from them.
    pub strlit_slot: u32,
    /// Base of the builtin callee-identity cells (u64 boxed bits of the
    /// pristine builtin each, 0 = unarmed, GC re-armed; BC_* indexes).
    pub builtin_cells_base: u32,
    /// Base of the startup-written Math native-pointer slots (`MN_*`).
    pub math_natives_base: u32,
    /// Base of the typed-array clasp table: 9 startup-written `u32` class
    /// pointers (fixed-length TA class for element kind 1..=9 at index
    /// kind-1). The inline typed-array read arm's clasp identity guard.
    pub ta_class_base: u32,
    /// `night_runtime_math_unary(kind, x) -> f64` (leaf): kind 0 = sin, 1 = cos,
    /// routed to the engine's own impl (fdlibm/native per realm config).
    pub math_unary: Func,
    /// `night_runtime_math_pow(x, y) -> f64` (leaf): `js::ecmaPow`.
    pub math_pow: Func,
    /// `night_runtime_fmod(x, y) -> f64` (leaf): `js::NumberMod`, the pure
    /// form of `%` at range-proven-numeric sites (no wasm f64 modulo).
    pub fmod: Func,
    /// Base of the per-binding value-fuse cells
    /// (`[bits u64][fuseWord u32][pad]`, 16 bytes each), right after the
    /// gGlobalSlots rows; GC-zeroed
    /// with them). fuseWord 1 == the bits are the binding's current value
    /// (armed at resolve, blown by the compiled global write paths).
    pub global_vals_base: u32,
    /// `night_runtime_create_this(cx, top, calleeBits, newTargetBits, nSlots) -> ok`
    /// (direct construct): create the `this` object for a specialized `new`
    /// (empty sized allocation for a resolved layout ctor, else ordinary `CreateThis`).
    /// May GC.
    pub create_this: Func,
    /// `night_runtime_rest(cx, top, sp i32, argc i32, nformal i32) -> ok`: `JSOp::Rest`
    /// -- build the rest array from the actuals beyond the formal count. Boxed
    /// array to the out-slot. May GC.
    pub rest: Func,
    /// `night_runtime_implicit_this(cx, top, env i64) -> ok`: `JSOp::ImplicitThis` --
    /// the implicit `this` for an unqualified name call from the env object.
    pub implicit_this: Func,
    /// `night_runtime_check_this_reinit(cx, top, v i64) -> ok`: `JSOp::CheckThisReinit`
    /// -- throw if `v` is not the uninitialized-lexical magic, else a no-op.
    pub check_this_reinit: Func,
    /// `night_runtime_check_return(cx, top, thisv i64, rval i64) -> ok`:
    /// `JSOp::CheckReturn` (derived ctor) -- checked return value to the
    /// out-slot (object rval -> rval; undefined -> thisv; else throws).
    pub check_return: Func,
    /// `night_runtime_obj_with_proto(cx, top, proto i64) -> ok`: `JSOp::ObjWithProto`
    /// -- `Object.create(proto)` for an object literal with `__proto__`.
    pub obj_with_proto: Func,
    /// `night_runtime_fun_with_proto(cx, top, env i64, proto i64, script i32,
    /// funcIndex i32) -> ok`: `JSOp::FunWithProto` -- clone the function
    /// template with an explicit proto (class heritage). Boxed fn to out-slot.
    pub fun_with_proto: Func,
    /// `night_runtime_gen_is_closing(cx) -> i32` (leaf): peek-only generator-closing
    /// check (the pending magic is not cleared) for the catch-pad split.
    pub gen_is_closing: Func,
    /// `night_runtime_mir_stress(period i32) -> i32` (leaf): 1 on every
    /// `period`-th call, the MIR guard-failure stress mode's trigger.
    pub mir_stress: Func,
    /// `night_runtime_ctor_stamp(this i64, layout i32, nfields i32, keep i32)`
    /// (leaf): the baseline and MIR tiers' ctor-exit stamp.
    /// `night_runtime_slots_covered(obj, n) -> i32`: every slot below `n`
    /// holds a property (the stamp gates' test for a permuted shape, whose
    /// span does not say it). Leaf.
    pub slots_covered: Func,
    pub ctor_stamp: Func,
    /// `night_runtime_ctor_restamp(this i64, layout, nfields, keep, p0..p3)`
    /// (leaf): the baseline and MIR tiers' init-delegate restamp.
    pub ctor_restamp: Func,
    /// `night_runtime_init_field(cx, top, recv i64, atomId, val i64,
    /// cacheIdx, expectSpan, wantBits) -> ok`: MIR's `init_field` slow
    /// path (the object to the out-slot). May GC.
    pub init_field: Func,
    /// `night_runtime_elem_grow(cx, top, recv i64, idx, val i64) -> ok`:
    /// MIR's `store_elem.append` slow path, an append the inline arm
    /// refused (growth, an uncached row). May GC; runs no JS.
    pub elem_grow: Func,
    /// `night_runtime_get_prop_pure(cx, recv i64, atomId, cacheIdx) -> i64`
    /// (leaf): MIR's `getprop.data` miss, `recv.atom` where the lookup runs
    /// no code (data properties, absence, pure builtin lengths), filling
    /// the site's ways; a magic value where it would run code or throw.
    /// No GC, no JS.
    pub get_prop_pure: Func,
    /// `night_runtime_set_prop_pure(cx, top, recv i64, atomId, val i64,
    /// cacheIdx, flags) -> 1 stored | 2 stored, demoting a claim | 0 a set that
    /// would run code | 3 error`: MIR's `setprop.data` miss. May GC; runs
    /// no JS.
    pub set_prop_pure: Func,
    /// `night_runtime_to_primitive_pure(cx, v i64) -> i32` (leaf): 1 iff
    /// ToPrimitive of `v` runs no user code (a primitive, or Object.prototype's
    /// own conversion): MIR's `prim.*` on an object operand.
    pub to_primitive_pure: Func,
    /// `night_runtime_get_elem_pure(cx, top, recv i64, key i64) -> 1 ok |
    /// 0 a read that would run code | 2 error`, the value to the out-slot:
    /// MIR's `getelem.data` miss. May GC; runs no JS.
    pub get_elem_pure: Func,
    /// `night_runtime_set_elem_pure(cx, top, recv i64, key i64, val i64)
    /// -> 1 stored | 2 stored, demoting a claim | 0 a set that would run
    /// code | 3 error`: MIR's `setelem.data` miss. May GC; runs no JS.
    pub set_elem_pure: Func,
    /// `night_runtime_new_this(cx, top, callee i64, proto i64, nslots, cell,
    /// word) -> ok`: MIR's `new_this` slow path (the object to the
    /// out-slot). May GC; runs no JS.
    pub new_this: Func,
    /// `night_runtime_new_this_init(cx, top, callee i64, proto i64, nslots,
    /// cell, word, vals, n, cache0, wantBits) -> 1 made | 0 error | 2 an add
    /// that is not plain`: MIR's `new_this.init` slow path (the object to
    /// the out-slot). May GC; runs no JS.
    pub new_this_init: Func,
    /// `night_runtime_method_arm(recv i64, cell i32, atom i32, script i32)
    /// -> i32` (leaf): arm a predicted-method cell for the receiver's
    /// prototype (`method.load`'s miss).
    pub method_arm: Func,
    /// `night_runtime_set_fun_name(cx, top, fun i64, name i64, prefixKind i32) -> ok`:
    /// `JSOp::SetFunName` -- set the inferred name on an anonymous function.
    /// Leaves `fun` on the stack (no out-slot).
    pub set_fun_name: Func,
    // Baseline-tier helpers (docs/BASELINE.md §6).
    /// `(cx, top, script, gcthingIndex) -> ok`; the BigInt literal.
    pub bigint: Func,
    /// `(cx, top, env i64) -> ok`.
    pub non_syntactic_global_this: Func,
    /// `(cx, top, script, pcOffset, val i64) -> ok`.
    pub set_intrinsic: Func,
    /// Leaf `(cx, env i64, hops) -> callee i64`.
    pub env_callee: Func,
    /// `(cx, top, sp, argc, env i64, script, pcOffset) -> ok`: direct eval
    /// when the callee is `eval`, else an ordinary call.
    pub eval: Func,
    /// `(cx, top, callee, this, arr, env i64, script, pcOffset) -> ok`.
    pub spread_eval: Func,
    /// `(cx, top, script, specifier i64, options i64) -> ok`.
    pub dynamic_import: Func,
    /// `(cx, top, script) -> ok`.
    pub import_meta: Func,
    /// `(cx, top, env i64, script, pcOffset) -> ok`.
    pub get_import: Func,
    /// `(cx, top, env i64, val, method, needsClosure, hint) -> ok`.
    pub add_disposable: Func,
    /// `(cx, top, env i64) -> ok`.
    pub take_dispose_capability: Func,
    /// `(cx, top, error i64, suppressed i64) -> ok`.
    pub create_suppressed_error: Func,
    /// `(cx, top, gen i64, val i64, kind i64) -> ok`: `JSOp::Resume`.
    pub resume: Func,
}

/// A monotonically-incrementing dense-index allocator: `next()` claims the next
/// index (post-increment) and `count()` reports how many have been claimed
/// (which sizes the corresponding linear-memory region).
#[derive(Default)]
struct DenseCounter {
    next: u32,
}

impl DenseCounter {
    fn next(&mut self) -> u32 {
        let idx = self.next;
        self.next += 1;
        idx
    }

    fn count(&self) -> u32 {
        self.next
    }
}

/// The names an emitter recognizes by identity, so the test is an integer
/// compare rather than a UTF-16 comparison at every op that could be one.
#[derive(Default)]
pub struct WellKnownNames {
    pub length: NameId,
    pub char_code_at: NameId,
    pub char_at: NameId,
}

/// Property-name atom table built during translation: the names compiled
/// bodies actually reference, each assigned a dense `atomId`. The merge
/// embeds them; the runtime interns each to a `JSAtom*` at startup and the
/// generic property helpers index by `atomId`.
///
/// The `atomId` is a *serialization index*, not an identity -- it exists so
/// the embedded table is dense and so the emitted immediates are small. The
/// identity is the [`NameId`], and this table owns the compilation's one
/// [`Names`] (handed over from `LikelyFacts`) rather than keeping a second
/// copy of the strings: `intern` maps an already-interned `NameId` to the
/// next dense slot.
pub struct AtomTable {
    /// The compilation's string table, moved here for the translation phase.
    /// Codegen can still intern: it reaches names in scripts the analysis
    /// skipped.
    pub names: Names,
    /// `NameId -> atomId`, and its inverse in assignment order.
    atom_of: HashMap<NameId, u32>,
    emitted: Vec<NameId>,
    /// The names the lowerings test for by identity, interned once.
    pub well_known: WellKnownNames,
    /// Running count of allocated property-IC cache slots: each
    /// specialized GetProp/SetProp site claims the next dense index, baked into
    /// the body as the offset of its way block in the `gPropIC` linear-memory
    /// region (sized by this count). Shared across all scripts in the module
    /// (threaded with the atom table).
    prop_cache_count: DenseCounter,
    /// Running count of per-site callee value cells: each inline-classify site
    /// claims the next dense index into the call-cell region (16-byte rows
    /// `[callee_bits i64][funcidx u32][script u32]`). The region's base is only
    /// known post-translation (it sits after the prop-IC ways), so sites bake a
    /// placeholder address const that mod.rs patches (`call_cell_patches`).
    call_cell_count: DenseCounter,
    /// Running count of inline-alloc site cells (object/array literals): each
    /// site claims the next dense index into the alloc-cell region (32-byte
    /// rows filled by the slow-path helper from the first allocated object).
    /// The base is only known post-translation; sites bake placeholder consts
    /// mod.rs patches (`alloc_cell_patches`).
    alloc_cell_count: DenseCounter,
    /// Running count of per-site instanceof cells: each `Instanceof` site claims
    /// the next dense index into the iof-cell region (16-byte rows
    /// `[funShape u32][gen u32][protoSlotEnc u32][pad]`, populated by the miss
    /// helper). Base known post-translation; sites bake placeholder consts
    /// mod.rs patches (`iof_cell_patches`).
    iof_cell_count: DenseCounter,
    /// Running count of per-site construct-`this` cells (40-byte rows; alloc
    /// fields + a constructor-shape/prototype guard, populated by the miss
    /// helper). Base known post-translation; sites bake placeholder consts
    /// mod.rs patches (`construct_cell_patches`).
    construct_cell_count: DenseCounter,
    /// Latin1 bytes of the string literals the inline JSOp::String path
    /// copies from (one padded entry per distinct eligible atom; thin
    /// entries padded to 8 bytes, fat to 24, so the copy can use whole-word
    /// loads). Embedded as a data segment; sites bake placeholder consts
    /// mod.rs patches with the blob base (`strlit_patches`).
    strlit_blob: Vec<u8>,
    /// Per-intrinsic value cells (8-byte rows holding the boxed Value bits;
    /// 0 == unresolved), deduped by atom -- every GetIntrinsic site of the
    /// same name shares one cell. Base known post-translation; sites bake
    /// placeholder consts mod.rs patches (`intrinsic_cell_patches`).
    intrinsic_cells: HashMap<u32, u32>,
}

impl AtomTable {
    /// Take the compilation's string table over for the translation phase.
    ///
    /// The only constructor: the well-known ids have to be interned into
    /// *this* table, so a default-constructed one would answer every
    /// well-known test with id 0.
    pub fn new(mut names: Names) -> AtomTable {
        let well_known = WellKnownNames {
            length: names.intern_str("length"),
            char_code_at: names.intern_str("charCodeAt"),
            char_at: names.intern_str("charAt"),
        };
        AtomTable {
            names,
            well_known,
            atom_of: HashMap::default(),
            emitted: Vec::new(),
            prop_cache_count: DenseCounter::default(),
            call_cell_count: DenseCounter::default(),
            alloc_cell_count: DenseCounter::default(),
            iof_cell_count: DenseCounter::default(),
            construct_cell_count: DenseCounter::default(),
            strlit_blob: Vec::new(),
            intrinsic_cells: HashMap::default(),
        }
    }

    /// The dense `atomId` for a name, assigning the next one on first use.
    /// Emission order, so the embedded table holds only what compiled bodies
    /// reference.
    /// The name of `atomId` `id`.
    pub fn name_of(&self, id: u32) -> NameId {
        self.emitted[id as usize]
    }

    pub fn intern(&mut self, name: NameId) -> u32 {
        if let Some(&id) = self.atom_of.get(&name) {
            return id;
        }
        assert!(
            !self.names.is_private(name),
            "a private name is never an atom"
        );
        let id = u32::try_from(self.emitted.len()).unwrap();
        self.atom_of.insert(name, id);
        self.emitted.push(name);
        id
    }

    /// Intern by code units: the path for a name the string table has not
    /// seen (a script the analysis skipped).
    pub fn intern_chars(&mut self, chars: &[u16]) -> u32 {
        let name = self.names.intern(chars);
        self.intern(name)
    }

    /// The emitted names, in `atomId` order -- what the module embeds.
    pub fn emitted_names(&self) -> impl Iterator<Item = &JsString> {
        self.emitted.iter().map(|&n| self.names.get(n))
    }

    /// How many names compiled bodies referenced.
    pub fn emitted_len(&self) -> usize {
        self.emitted.len()
    }

    /// Claim the next property-IC cache index.
    pub(crate) fn next_prop_cache(&mut self) -> u32 {
        self.prop_cache_count.next()
    }

    /// Total property-IC cache slots allocated across the module (sizes the
    /// property-IC
    /// inline-cache linear-memory region).
    pub fn prop_cache_count(&self) -> u32 {
        self.prop_cache_count.count()
    }

    /// Claim the next callee value-cell index.
    pub(crate) fn next_call_cell(&mut self) -> u32 {
        self.call_cell_count.next()
    }

    /// Total callee value cells allocated across the module (sizes the
    /// call-cell linear-memory region; 16 bytes per cell).
    pub fn call_cell_count(&self) -> u32 {
        self.call_cell_count.count()
    }

    /// Claim the next inline-alloc cell index.
    pub(crate) fn next_alloc_cell(&mut self) -> u32 {
        self.alloc_cell_count.next()
    }

    /// Total inline-alloc cells allocated across the module (sizes the
    /// alloc-cell linear-memory region; 32 bytes per cell).
    pub fn alloc_cell_count(&self) -> u32 {
        self.alloc_cell_count.count()
    }

    /// Claim the next instanceof cell index.
    pub(crate) fn next_iof_cell(&mut self) -> u32 {
        self.iof_cell_count.next()
    }

    /// Total instanceof cells allocated across the module (sizes the iof-cell
    /// linear-memory region; 16 bytes per cell).
    pub fn iof_cell_count(&self) -> u32 {
        self.iof_cell_count.count()
    }

    /// Claim the next construct-`this` cell index.
    pub(crate) fn next_construct_cell(&mut self) -> u32 {
        self.construct_cell_count.next()
    }

    /// Total construct-`this` cells allocated across the module (sizes the
    /// construct-cell linear-memory region; 40 bytes per cell).
    pub fn construct_cell_count(&self) -> u32 {
        self.construct_cell_count.count()
    }

    /// The value cell shared by every GetIntrinsic site reading `atom_id`
    /// (row index into the intrinsic-cell region).
    pub(crate) fn intrinsic_cell(&mut self, atom_id: u32) -> u32 {
        let next = u32::try_from(self.intrinsic_cells.len()).unwrap();
        *self.intrinsic_cells.entry(atom_id).or_insert(next)
    }

    /// The value cell shared by every `BuiltinObject` site of `kind`: the
    /// same region (and compacting-GC purge) as the intrinsic cells, keyed
    /// above the atom-id space.
    pub(crate) fn builtin_object_cell(&mut self, kind: u32) -> u32 {
        self.intrinsic_cell(0x8000_0000 | kind)
    }

    /// Total intrinsic value cells (sizes the region; 8 bytes per cell).
    pub fn intrinsic_cell_count(&self) -> u32 {
        u32::try_from(self.intrinsic_cells.len()).unwrap()
    }

    /// The accumulated Latin1 literal blob (a data segment in the merge).
    pub fn strlit_blob(&self) -> &[u8] {
        &self.strlit_blob
    }
}

/// Callee value-cell row size and field offsets (must match NightRuntime.cpp's
/// zeroing region math): `[callee_bits i64 @0][funcidx u32 @8][script u32 @12]`.
pub const CALL_CELL_BYTES: u32 = 16;

// The native-route arm is cheaper than a cell (two blocks, no stores), so it
// tolerates mid-size bodies (generated functions that call natives in loops);
// only the truly giant ones skip it.
pub const NATIVE_ROUTE_SCRIPT_MAX_BYTECODE: usize = 64 * 1024;

/// Inline-alloc cell row size and field offsets (must match NightRuntime.cpp's fill
/// helpers and zeroing region math). Object-literal rows: `[shape u32 @0]
/// [totalSize u32 @4][slotsWord u32 @8][elementsWord u32 @12][headerWord u32
/// @16]`. Array-literal rows reuse: `@12 = elements offset from the object`,
/// plus `[elemFlags u32 @20][capacity u32 @24][length u32 @28]`. `shape == 0`
/// means empty (helper not yet run / GC-zeroed); the helper fills the row by
/// copying words from the first object it allocates at the site.
pub use crate::region_shape::ALLOC_CELL_BYTES;

/// Instanceof cell row size and field offsets (must match NightRuntime.cpp's populate
/// + region math): `[funShape u32 @0][gen u32 @4][protoSlotEnc u32 @8][pad]`.
/// `funShape == 0` means empty. The miss helper (`night_runtime_instanceof`) populates
/// it when rhs is a function with the default @@hasInstance and its `.prototype`
/// is an own data slot; the inline hit guards funShape + the live generation
/// (`prop_ic_gen_base`), then reads the live `.prototype` slot and walks lhs's
/// prototype chain. Staleness is handled by the gen stamp (no GC zeroing).
pub const IOF_CELL_BYTES: u32 = 16;

/// Inline construct-`this` cell (must match NightRuntime.cpp populate + region math).
/// The first five u32 mirror an alloc cell exactly
/// (`[shape@0, total@4, slotsWord@8, elementsWord@12, headerWord@16]`) so
/// `NightFillAllocCellObject`
/// fills them unchanged from the freshly-created empty `this`; the constructor
/// guard fields follow: `[ctorShape@20, gen@24, protoPtr@28, protoSlotEnc@32]`.
/// A `new C()` whose `this` is an empty PlainObject nursery-bumps inline (same
/// machinery as an object literal), guarded by C's shape + generation + a live
/// re-read of C's `.prototype` (a reassignment is a slot write, no shape change,
/// so the cached this-shape would otherwise go stale). `shape == 0` means empty.
pub use crate::region_shape::CONSTRUCT_CELL_BYTES;

/// Strlit block field offsets off `helpers.strlit_slot` (mirrored in
/// NightRuntime.cpp's arming/fill/zeroing): emptyString @0, thin/fat replay triples.
pub use crate::region_shape::STRLIT_BLOCK_BYTES;

/// Intrinsic value-cell row size (a boxed Value; 0 == unresolved) and the
/// placeholder mod.rs patches to `intrinsic_cells_base + 8 * row`.
pub const INTRINSIC_CELL_BYTES: u32 = 8;

// nunbox32 value tags (the runtime is wasm32 => JS_NUNBOX32). A boxed
// `JS::Value` is `(tag << 32) | payload`; doubles are stored as their raw
// IEEE bits (the tag space is NaN-space). Carried from prior phases / Value.h.
pub(super) const TAG_CLEAR: u32 = 0xFFFF_FF80;
// 147 and 159 number the immediates INT32, BOOLEAN, UNDEFINED, NULL, MAGIC
// consecutively from 1. 160 gives every non-GC, non-double type an even
// code (js/public/Value.h, point 7 of the encoding's rules) and so orders
// them INT32, NULL, UNDEFINED, BOOLEAN, MAGIC with the odd codes unused;
// nothing may assume the tags are consecutive (`TAG_IMMEDIATE_SPAN`).
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_INT32: u64 = 0xFFFF_FF81;
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_BOOLEAN: u64 = 0xFFFF_FF82;
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_UNDEFINED: u64 = 0xFFFF_FF83;
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_NULL: u64 = 0xFFFF_FF84;
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_MAGIC: u64 = 0xFFFF_FF85;
#[cfg(feature = "ff160")]
pub(super) const TAG_INT32: u64 = 0xFFFF_FF82;
#[cfg(feature = "ff160")]
pub(super) const TAG_BOOLEAN: u64 = 0xFFFF_FF88;
#[cfg(feature = "ff160")]
pub(super) const TAG_UNDEFINED: u64 = 0xFFFF_FF86;
#[cfg(feature = "ff160")]
pub(super) const TAG_NULL: u64 = 0xFFFF_FF84;
#[cfg(feature = "ff160")]
pub(super) const TAG_MAGIC: u64 = 0xFFFF_FF8A;
// 159 renumbered the GC-thing types (JSVAL_TYPE_PRIVATE_GCTHING 0x07,
// SYMBOL 0x08, STRING 0x0e; 147: STRING 0x06, SYMBOL 0x07, PRIVATE_GCTHING
// 0x08), so a string's tag is no longer the lowest GC-thing tag:
// `VAL_GCTHING_TAG_MIN` (mir/abi.rs) is the boundary, never `TAG_STRING`.
// runtime/NightEngineVersion.h static_asserts each against the engine.
#[cfg(feature = "ff147")]
pub(super) const TAG_STRING: u64 = 0xFFFF_FF86;
#[cfg(feature = "ff147")]
pub(super) const TAG_SYMBOL: u64 = 0xFFFF_FF87;
#[cfg(feature = "ff159")]
pub(super) const TAG_STRING: u64 = 0xFFFF_FF8E;
#[cfg(all(feature = "ff159", not(feature = "ff160")))]
pub(super) const TAG_SYMBOL: u64 = 0xFFFF_FF88;
#[cfg(feature = "ff160")]
pub(super) const TAG_SYMBOL: u64 = 0xFFFF_FF8F;
#[cfg(not(feature = "ff160"))]
pub(super) const TAG_BIGINT_HI: u32 = 0xFFFF_FF89;
#[cfg(feature = "ff160")]
pub(super) const TAG_BIGINT_HI: u32 = 0xFFFF_FF8D;
/// The distance from `TAG_INT32` to the highest of the four immediates that
/// ToBoolean and (in)equality decide inline (int32, boolean, undefined,
/// null): `tag - TAG_INT32 <= TAG_IMMEDIATE_SPAN` selects them (and, in 160,
/// the unused odd codes between them, which no Value carries).
pub(super) const TAG_IMMEDIATE_SPAN: u32 = {
    let (i, b, u, n) = (TAG_INT32, TAG_BOOLEAN, TAG_UNDEFINED, TAG_NULL);
    let mut hi = i;
    if b > hi {
        hi = b;
    }
    if u > hi {
        hi = u;
    }
    if n > hi {
        hi = n;
    }
    (hi - i) as u32
};
// INT32 is the lowest of the four, and no other tag lies in its range: the
// magic, symbol, bigint, object and string tags are above it, and doubles
// below `TAG_CLEAR`.
const _: () = {
    assert!(TAG_INT32 < TAG_BOOLEAN && TAG_INT32 < TAG_UNDEFINED && TAG_INT32 < TAG_NULL);
    let hi = TAG_INT32 + TAG_IMMEDIATE_SPAN as u64;
    assert!(TAG_MAGIC > hi);
    assert!(TAG_SYMBOL > hi);
    assert!(TAG_BIGINT_HI as u64 > hi);
    assert!(TAG_OBJECT > hi);
    assert!(TAG_STRING > hi);
};
// `JSVAL_TAG_OBJECT` (= `JSVAL_TAG_CLEAR | JSVAL_TYPE_OBJECT` = 0xFFFFFF80|0x0c),
// Value.h:200-212. On NUNBOX32 the low 32 bits of a boxed object Value are the
// `JSObject*` directly (Value::toObjectOrNull, Value.h:945), so the object
// pointer is `i32.wrap_i64(value)`.
pub(super) const TAG_OBJECT: u64 = 0xFFFF_FF8C;

/// A JavaScript value the compiler knows at compile time, together with the
/// boxed `JS::Value` bit pattern the runtime will see.
///
/// The boxing rule is the engine's, not ours, so it belongs next to the tag
/// constants rather than at each place that needs a literal: a Number boxes
/// as `Int32` exactly when it is an exact int32 and not negative zero, and
/// as its raw IEEE bits otherwise. Anywhere that spells the tags out again
/// is a second copy of that rule, and the two can drift.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ConstValue {
    Number(f64),
    Boolean(bool),
    Null,
    Undefined,
}

impl ConstValue {
    pub(super) fn boxed_bits(self) -> u64 {
        match self {
            ConstValue::Number(f) => {
                let i = f as i32;
                if f64::from(i) == f && !(f == 0.0 && f.is_sign_negative()) {
                    (TAG_INT32 << 32) | u64::from(i as u32)
                } else {
                    f.to_bits()
                }
            }
            ConstValue::Boolean(b) => (TAG_BOOLEAN << 32) | u64::from(b),
            ConstValue::Null => TAG_NULL << 32,
            ConstValue::Undefined => TAG_UNDEFINED << 32,
        }
    }

    /// The constant a `StrictConstantEq`/`Ne` operand encodes (`js::ConstantCompareOperand`:
    /// the high byte its type, the low byte its payload). None: a type this compiler does not
    /// know, which only the engine can compare (the `constant_strict_eq` helper).
    pub(super) fn of_compare_operand(operand: u16) -> Option<ConstValue> {
        let [payload, ty] = operand.to_le_bytes();
        match u16::from(ty) {
            CMP_TYPE_INT32 => Some(ConstValue::Number(f64::from(payload as i8))),
            CMP_TYPE_BOOLEAN => Some(ConstValue::Boolean(payload != 0)),
            CMP_TYPE_UNDEFINED => Some(ConstValue::Undefined),
            CMP_TYPE_NULL => Some(ConstValue::Null),
            _ => None,
        }
    }
}

// A `StrictConstantEq`/`Ne` operand's type byte (its tag's low bits).
const CMP_TYPE_INT32: u16 = (TAG_INT32 - TAG_CLEAR as u64) as u16;
const CMP_TYPE_BOOLEAN: u16 = (TAG_BOOLEAN - TAG_CLEAR as u64) as u16;
const CMP_TYPE_UNDEFINED: u16 = (TAG_UNDEFINED - TAG_CLEAR as u64) as u16;
const CMP_TYPE_NULL: u16 = (TAG_NULL - TAG_CLEAR as u64) as u16;
const _: () = {
    // js/public/Value.h's numbers: 147 and 159, then 160 and later.
    let [i, b, u, n] = [[1, 2, 3, 4], [2, 8, 6, 4]][cfg!(feature = "ff160") as usize];
    assert!(TAG_CLEAR == 0xFFFF_FF80);
    assert!(CMP_TYPE_INT32 == i && TAG_INT32 == TAG_CLEAR as u64 + i as u64);
    assert!(CMP_TYPE_BOOLEAN == b && TAG_BOOLEAN == TAG_CLEAR as u64 + b as u64);
    assert!(CMP_TYPE_UNDEFINED == u && TAG_UNDEFINED == TAG_CLEAR as u64 + u as u64);
    assert!(CMP_TYPE_NULL == n && TAG_NULL == TAG_CLEAR as u64 + n as u64);
};

// MagicValue payloads (the low half of a TAG_MAGIC value): the engine's
// `JSWhyMagic` numbering, which 159 changed (JS_UNINITIALIZED_LEXICAL moved
// first, JS_GENERATOR_CLOSING removed). runtime/NightEngineVersion.h
// static_asserts each against the engine.
#[cfg(feature = "ff147")]
mod magic {
    pub(crate) const ELEMENTS_HOLE: u64 = 0;
    pub(crate) const NO_ITER_VALUE: u64 = 1;
    pub(crate) const GENERATOR_CLOSING: u64 = 2;
    pub(crate) const IS_CONSTRUCTING: u64 = 5;
    pub(crate) const UNINITIALIZED_LEXICAL: u64 = 10;
}
#[cfg(feature = "ff159")]
mod magic {
    pub(crate) const UNINITIALIZED_LEXICAL: u64 = 0;
    pub(crate) const ELEMENTS_HOLE: u64 = 1;
    pub(crate) const NO_ITER_VALUE: u64 = 2;
    pub(crate) const IS_CONSTRUCTING: u64 = 5;
    pub(crate) const ION_BAILOUT: u64 = 8;
}
pub(super) const MAGIC_ELEMENTS_HOLE: u64 = magic::ELEMENTS_HOLE;
pub(super) const MAGIC_NO_ITER_VALUE: u64 = magic::NO_ITER_VALUE;
pub(super) const MAGIC_IS_CONSTRUCTING: u64 = magic::IS_CONSTRUCTING;
pub(super) const MAGIC_UNINITIALIZED_LEXICAL: u64 = magic::UNINITIALIZED_LEXICAL;
/// `JS_GENERATOR_CLOSING` (147 only): raised as a pending exception by a
/// forced `.return()` so the enclosing finallys run, and observed by
/// `IsGenClosing` (see runtime/NightGenerator.cpp). 159 returns through
/// ordinary bytecode instead.
#[cfg(feature = "ff147")]
pub(super) const MAGIC_GENERATOR_CLOSING: u64 = magic::GENERATOR_CLOSING;
/// The resume sentinel, a magic value: `EnterNightResume`
/// stages it in the frame `this` slot to mark a re-entry, and no call
/// passes it as `this` (runtime/NightEngineVersion.h names the same one):
/// `JS_GENERATOR_CLOSING` in 147. 159 has no generator-closing magic; its
/// sentinel is `JS_ION_BAILOUT`, which only Ion creates and the wasm32
/// engine has no Ion (not `JS_GENERIC_MAGIC`, which the runtime also
/// returns as a failure value).
#[cfg(feature = "ff147")]
pub(super) const MAGIC_RESUME_THIS: u64 = magic::GENERATOR_CLOSING;
#[cfg(feature = "ff159")]
pub(super) const MAGIC_RESUME_THIS: u64 = magic::ION_BAILOUT;

/// The values a resumed generator finds pushed at its suspend op's landing
/// (`InitialYield`, `Yield`, `Await`): in 147 the sent value, the generator
/// and the resume kind (`CheckResumeKind` then raises a throw or return);
/// in 159 the sent value and the resume kind, which the bytecode itself
/// tests (a return resumption is an ordinary `SetRval` and return through
/// the finallys).
#[cfg(feature = "ff147")]
pub(super) const RESUME_VALUES: u32 = 3;
#[cfg(feature = "ff159")]
pub(super) const RESUME_VALUES: u32 = 2;

/// Whether a forced `.return()` unwinds a generator body as a pending
/// `JS_GENERATOR_CLOSING` exception (147: catches skip it, finallys run,
/// the error epilogue turns it into a normal return). 159 resumes a return
/// with ordinary bytecode (`SetRval`, then a return through the finallys),
/// so generator bodies unwind like any other.
pub(super) const GEN_CLOSING_UNWIND: bool = cfg!(feature = "ff147");

/// `ImportPhase::Evaluation` (builtin/ModuleObject.h), the one phase of
/// 159's `DynamicImport` operand the runtime implements (`import(x)`); a
/// script importing another phase is interpreted.
#[cfg(feature = "ff159")]
pub(crate) const IMPORT_PHASE_EVALUATION: u8 = 1;

// Fixed-slot object layout on wasm32 (JS_NUNBOX32). Consumed by the static
// slot-access path; the reactor `static_assert`s these against the engine
// (runtime/NightInlineHeap.cpp) so a layout change is a build error, not a
// silent miscompile.
//   sizeof(NativeObject) = shape_(4) + externalWord_(4) + slots_(4)
//   + elements_(4) = 16  (NativeObject.h:614-620, shadow/Object.h:34-52)
// First inline fixed slot at this offset; getFixedSlotOffset(i) =
// sizeof(NativeObject) + i*sizeof(Value)  (NativeObject.h:1751).
pub(crate) const FIXED_SLOTS_BASE: u32 = 16;
// pop additionally bails on MAYBE_IN_ITERATION (0x100): removing an element
// under an active for-in needs SuppressDeletedProperty.
pub const ELEMENTS_POP_BAIL_MASK: u32 = 0x172;
// Dense-append cache (the SetElem append arm): a direct-mapped
// shape-keyed table in linear memory. Row: [shape, protoPtr0, protoShape0,
// protoPtr1, protoShape1, isArray, pad, pad] (8 x u32). A row is primed by
// the generic set-element helper after a successful engine-side dense
// append/overwrite on a validated receiver (shared shape, Array or
// hook-free class, tenured <=2-hop proto chain to null, no indexed
// properties anywhere); the inline arm's hit re-checks the protos' live
// shape words. GC: the whole region is zeroed on major GC (shapes/protos
// can move); protos are tenured-only so minor GCs cannot invalidate.
pub use crate::region_shape::{
    APPEND_CACHE_ROWS as APPEND_CACHE_SIZE, APPEND_CACHE_ROW_BYTES as APPEND_CACHE_ENTRY_BYTES,
};
// Accessor-call cache ((shape, atom ^ kind)-hashed, GC-zeroed; mirrors the
// C++ kAccessorCache* constants; the base rides its own region-table
// slot, ABI v5). Entry: [callee_bits u64 @0, recvShape @8, atomKind @12
// (atomId << 1 | kind), holderPtr @16, holderShape @20, pad @24..32]. A
// zero recvShape marks the entry empty.
pub use crate::region_shape::{
    ACCESSOR_ATOM_KIND_OFF as ACCESSOR_ATOM_KIND, ACCESSOR_CACHE_ROWS as ACCESSOR_CACHE_SIZE,
    ACCESSOR_CACHE_ROW_BYTES as ACCESSOR_CACHE_ENTRY_BYTES, ACCESSOR_CALLEE_OFF as ACCESSOR_CALLEE,
    ACCESSOR_HOLDER_PTR_OFF as ACCESSOR_HOLDER_PTR,
    ACCESSOR_HOLDER_SHAPE_OFF as ACCESSOR_HOLDER_SHAPE,
    ACCESSOR_RECV_SHAPE_OFF as ACCESSOR_RECV_SHAPE,
};
// Builtin callee-identity cell indexes (u64 cells at helpers.builtin_cells_base
// + 8*BC_*; the reactor arms/re-arms them in the same order).
pub const BC_ARR_PUSH: u32 = 0;
pub const BC_ARR_POP: u32 = 1;
pub const BC_MATH_SQRT: u32 = 2;
pub const BC_MATH_ABS: u32 = 3;
pub const BC_MATH_FLOOR: u32 = 4;
pub const BC_MATH_MIN: u32 = 5;
pub const BC_MATH_MAX: u32 = 6;
pub const BC_MATH_SIN: u32 = 7;
pub const BC_MATH_COS: u32 = 8;
pub const BC_MATH_POW: u32 = 9;
pub const BC_PARSE_INT: u32 = 10;
pub const BC_MATH_CLZ32: u32 = 11;
pub const BC_MATH_IMUL: u32 = 12;
// String.prototype direct-dispatch identity cells (Part B): callee-identity
// against the pristine native, receiver-is-string guard, then invoke the
// native in place (night_runtime_native_dispatch) -- no classify/apply/rope machinery.
/// Startup-written Math native-pointer slots (4 bytes each; 0 = unavailable):
/// the math arms compare a classified-native callee's JSNative (JSFunction
/// slot 1 low word) against these. Pointer identity is clone-proof -- the
/// Math.max property and the std_Math_max self-hosting intrinsic are
/// different JSFunction objects wrapping the same native, so the old
/// value-identity cells missed every self-hosted call site.
pub use crate::region_shape::MATH_NATIVE_SLOTS;
pub const MN_MAX: u32 = 0;
pub const MN_MIN: u32 = 1;
pub const MN_POW: u32 = 2;
pub const MN_SQRT: u32 = 3;
pub const MN_ABS: u32 = 4;
pub const MN_FLOOR: u32 = 5;
pub const MN_CEIL: u32 = 6;
pub const MN_TRUNC: u32 = 7;
pub const MN_FROUND: u32 = 8;
pub const MN_IMUL: u32 = 9;
pub const MN_CLZ32: u32 = 10;
pub const MN_SIN: u32 = 11;
pub const MN_COS: u32 = 12;

pub const BC_STR_INDEXOF: u32 = 13;
pub const BC_STR_LASTINDEXOF: u32 = 14;
pub const BC_STR_SLICE: u32 = 15;
pub const BC_STR_SUBSTRING: u32 = 16;
pub const BC_STR_TOLOWERCASE: u32 = 17;
pub const BC_STR_TOUPPERCASE: u32 = 18;
pub const BC_STR_TRIM: u32 = 19;
pub const BC_STR_STARTSWITH: u32 = 20;
pub const BC_STR_ENDSWITH: u32 = 21;
pub const BC_STR_INCLUDES: u32 = 22;
/// The pristine Array constructor (construct-site identity: the compiled
/// `new Array()` bump arm; runtime NightRuntime.cpp arms it at startup).
pub const BC_ARRAY_CTOR: u32 = 23;
/// `Function.prototype.apply`. The apply-forward fast arm calls the resolved
/// target directly, which is only correct if the `.apply` the site reached is
/// the pristine one; this is the helper's `native() == js::fun_apply` test as
/// a value-identity compare.
pub const BC_FUN_APPLY: u32 = 24;
/// `Function.prototype.call` and `Object.prototype.hasOwnProperty`: the
/// `hasOwnProperty.call(o, k)` arm guards both by value identity.
pub const BC_FUN_CALL: u32 = 25;
pub const BC_OBJ_HASOWN: u32 = 26;
/// `RegExp.prototype.exec` and `.test` (self-hosted): the regexp arm's
/// callee identities.
pub const BC_REGEXP_EXEC: u32 = 27;
pub const BC_REGEXP_TEST: u32 = 28;
/// `Map.prototype.get`: the inline map lookup's callee identity.
pub const BC_MAP_GET: u32 = 29;
pub use crate::region_shape::BUILTIN_CELL_COUNT as BC_COUNT;
const SHAPE_BASESHAPE_OFFSET: u32 = 0; // Shape::offsetOfBaseShape (header word)
const BASESHAPE_CLASP_OFFSET: u32 = 0; // BaseShape::offsetOfClasp (header word)
                                       // Typed-array reserved-slot payload offsets (wasm32, JS_NUNBOX32): fixed slots
                                       // at 16 + i*8, PrivateValue payload in the low 32 bits. LENGTH_SLOT=1 (element
                                       // count), DATA_SLOT=3 (element data pointer, inline or out-of-line).
const TA_LENGTH_PAYLOAD_OFFSET: u32 = 16 + 8;
const TA_DATA_PAYLOAD_OFFSET: u32 = 16 + 8 * 3;

// Inline property-IC hit path. `shape_` is the first field of every JSObject
// (offset 0); the reactor `static_assert`s `offsetof(JS::shadow::Object, shape)
// == 0`. The per-site inline cache (in the reserved `gPropIC` linear-memory
// region) is one monomorphic way of five `u32` fields in this order:
// [recvShape, gen, holderPtr, holderShape, slotEnc] -- polymorphism is served
// by the poly sentinel plus the mega tables, not by extra ways. The way
// count, way size and stride are shared with NightRuntime.cpp through
// runtime/NightRegionShape.h -- see `crate::region_shape`.
const SHAPE_OFFSET: u32 = 0;
use crate::region_shape::{
    GCHAIN_ENTRY_BYTES, GCHAIN_MAX_HOPS, GCHAIN_NHOPS_OFF, GCHAIN_PROTO_PTR_OFF,
    GCHAIN_PROTO_SHAPE_OFF, GCHAIN_SIZE, GCHAIN_SLOT_ENC_OFF, IC_PRIM_BOOLEAN_SHAPE,
    IC_PRIM_NUMBER_SHAPE, IC_PRIM_STRING_SHAPE, IC_SLOT_ENC_ABSENT, STRLIT_GCHAIN_ADDR_OFF,
};
use crate::region_shape::{INLINE_IC_WAYS, INLINE_IC_WAY_BYTES};
/// Per-site add-transition row appended after the way (size shared through
/// NightRegionShape.h): [oldShape, newShape, slotOff (fixed-slot byte offset; 0 =
/// dynamic slot -> helper), absSlot, protoPtr0, protoShape0, protoPtr1,
/// protoShape1]. Written by the set-miss helper's populate; the inline set
/// arm replays the add (fresh fixed-slot store + shape word swap) when the
/// receiver shape matches oldShape and the cached proto shape words are
/// live. Adds on >2-hop proto chains never fill the row -- the helper's
/// global (shape, atom) set-add table serves them (growing the row to 4 hops
/// would widen the stride and cost dcache).
/// GC-zeroed with the rest of the region; also zeroed at minor-GC end when a
/// row cached a nursery proto.
const IC_TRANS_ROW_OFF: u32 = INLINE_IC_WAYS * INLINE_IC_WAY_BYTES;
pub use crate::region_shape::INLINE_IC_STRIDE;
use crate::region_shape::INLINE_IC_TRANS_BYTES as IC_TRANS_ROW_BYTES;
const _: () = assert!(INLINE_IC_STRIDE == IC_TRANS_ROW_OFF + IC_TRANS_ROW_BYTES);
// Global megamorphic get table: MEGA_GET_SIZE direct-mapped entries of
// [shape, atomId, holderPtr, holderShape, slotEnc, pad] (shape shared through
// NightRegionShape.h); the hash is mirrored by NightRuntime.cpp's
// MegaGetSlot. GC-zeroed.
pub use crate::region_shape::{MEGA_GET_ENTRY_BYTES, MEGA_GET_SIZE};

// Global megamorphic set table: direct-mapped linmem entries the inline
// poly-set probe reads (same hash as mega-get); the miss helper fills them.
// [shape @0, atomId @4, slotEnc @8, absSlot @12]; zero = empty; GC-zeroed.
pub use crate::region_shape::{MEGA_SET_ENTRY_BYTES, MEGA_SET_SIZE};

// Primitive-type bits (declaration order in `PrimType`); the canonical
// definitions live in the op-semantics vocabulary.
pub(crate) use crate::facts::{CallForm, Claim, LikelyFacts};
pub(crate) use crate::ids::{JsString, NameId, Names, Pc, ScriptId, Site, StampKey};
pub(crate) use crate::opsem::{Prims, TaKind, ValueRange};

/// Likely this-layout input for one method script (from the likely-facts
/// analysis via the
/// merge): the guard cell address, the layout id (indexing the reactor's
/// parsed table), and the ordered field names (position == predicted fixed
/// slot).
pub struct ThisLayoutIn {
    pub cell_addr: u32,
    pub layout_id: u32,
    /// Highest layout id of the predictor group when this is a range home
    /// (contiguous ctor-class ids); == layout_id for an exact ctor home.
    pub hi_layout_id: u32,
    pub fields: Vec<NameId>,
    /// Per-field likely value claims, parallel to `fields`.
    pub masks: Vec<Claim>,
    /// Per-field likely value RANGES, parallel to `fields` (None = no
    /// claim; only ever set where `masks` also claims).
    pub ranges: Vec<Option<ValueRange>>,
    /// The script is a this-forwarded init delegate (its layout-field
    /// stores are instance inits: the layout-set slow tail carries the
    /// add-transition arm so construction preserves the sentinel).
    pub init_home: bool,
}

/// A property-read site's predicted method (`method_sites`): the
/// receivers' layout ids, the site's method cell, and the predicted script
/// (and its address, which the runtime's arm compares).
#[derive(Clone, Copy)]
pub struct MethodSiteIn {
    pub layout_id: u32,
    pub hi_layout_id: u32,
    pub cell_addr: u32,
    pub script: ScriptId,
    pub script_addr: u32,
}

#[derive(Clone, Copy)]
pub struct PropSiteIn {
    pub cell_addr: u32,
    pub slot: u32,
    pub layout_id: u32,
    /// Highest layout id of the predictor group (range fact); ==
    /// layout_id for an exact ctor-class fact.
    pub hi_layout_id: u32,
    /// The field's likely value mask (PRIM_* bits; 0 = no claim).
    pub claim: Claim,
    /// The field's likely value range (None = no claim). Consumed
    /// checklessly behind the RANGES stamp bit, so it seeds the pushed
    /// operand's interval directly.
    pub range: Option<ValueRange>,
    /// Whether a receiver of the site's layouts can carry the SHALLOW bit
    /// at all: the allocation seeds it only for a layout with masked
    /// fields, and a prefix-stamped object (a two-phase or post-fill
    /// row) keeps it only if its prefix layout seeded it. A site whose
    /// receivers never carry it takes the SLOTS-guarded load with a tag
    /// test instead of the two-bit dispatch, which would miss every time.
    pub shallow_possible: bool,
}

/// Per-layout-ctor stamp input: at each return of the ctor's compiled body,
/// if `this` is an object whose live shape equals the layout's validated
/// shape (same `[shape, gen]` cell the method prologues use; primed via
/// `validate_this_layout` when cold), store the likely-class index
/// `layout_id + 1` into the object's class-idx word.
#[derive(Clone)]
pub struct StampCtorIn {
    pub cell_addr: u32,
    pub layout_id: u32,
    /// The ctor's own layout field names + masks (for the checked init
    /// stores that keep the CONSTRUCTING sentinel alive).
    pub fields: Vec<NameId>,
    pub masks: Vec<Claim>,
    /// Per-field likely value RANGES, parallel to `fields`: the checked
    /// init stores maintain these alongside the masks.
    pub ranges: Vec<Option<ValueRange>>,
    /// Layout ids whose field lists are proper nonempty prefixes of this
    /// layout's: the receivers a delegate-exit restamp may advance (their
    /// validity-bit history covers this clump).
    pub prefix_keys: Vec<u32>,
    /// Byte-offset add-check bound: FIXED_SLOTS_BASE + 8 * the longest
    /// prefix length over every layout extending this one (self included).
    /// An unpredicted add at an assigned offset below this bound could sit
    /// inside a clump member's guarded prefix and must clear SLOTS.
    pub ext_bound: u32,
    /// Whether the layout is one a stamp may make CLOSED
    /// (`closed_layouts`).
    pub closable: bool,
    /// `stamp::own_key_only` of `fields`: the row has a private id, so only
    /// a word constructing with this layout's own early key may take its
    /// stamp (D9).
    pub own_key_only: bool,
}

/// Outcome of trying to translate one script.
pub enum Outcome {
    /// Translated successfully: the built body and its signature, ready to be
    /// appended into the module and placed in the funcref table by the caller.
    Compiled {
        sig: Signature,
        body: FunctionBody,
        /// Likely-callee placeholders: `(expected I32Const, Call value,
        /// callee_source_id)`. Post-placement the caller patches the const to
        /// the callee's funcref-table index (the runtime guard compares the
        /// classified funcidx against it) and the `Call` to the callee body;
        /// an uncompiled callee leaves the const at `u32::MAX` (arm dead).
        likely_patches: Vec<(Value, Value, u32)>,
        /// Callee value-cell address placeholders: `(addr I32Const, row)`.
        /// Post-translation (once the prop-IC region size fixes the cell
        /// region's base) mod.rs patches each const to
        /// `call_cells_base + CALL_CELL_BYTES * row`. Row 0 is the shared
        /// trash row (nursery-callee stores divert there via `select` instead
        /// of branching around the store); a site's cell is row `idx + 1`.
        call_cell_patches: Vec<(Value, u32)>,
        /// Inline-alloc cell address placeholders: `(addr I32Const, row)`;
        /// mod.rs patches each const to `alloc_cells_base +
        /// ALLOC_CELL_BYTES * row` once the region base is known.
        alloc_cell_patches: Vec<(Value, u32)>,
        /// Instanceof cell address placeholders: `(addr I32Const, row)`; mod.rs
        /// patches each const to `iof_cells_base + IOF_CELL_BYTES * row`. A
        /// site's cell is row `idx + 1` (row 0 reserved so a missed patch is
        /// obvious); the placeholder-only 0 rows never occur (no trash row).
        iof_cell_patches: Vec<(Value, u32)>,
        /// Construct-`this` cell address placeholders: `(addr I32Const, row)`;
        /// mod.rs patches each const to `construct_cells_base +
        /// CONSTRUCT_CELL_BYTES * row` (row `idx + 1`).
        construct_cell_patches: Vec<(Value, u32)>,
        /// String-literal blob address placeholders: `(addr I32Const,
        /// blob offset)`; mod.rs patches each const to `strlit_blob_base +
        /// offset` once the blob segment is placed.
        strlit_patches: Vec<(Value, u32)>,
        /// Intrinsic value-cell address placeholders: `(addr I32Const, row)`;
        /// mod.rs patches each const to `intrinsic_cells_base +
        /// INTRINSIC_CELL_BYTES * row`.
        intrinsic_cell_patches: Vec<(Value, u32)>,
        /// Prop-IC way/row address consts: `(addr I32Const, byte offset from
        /// prop_ic_base)`. Emitted with the real address already baked
        /// (patching them to `prop_ic_base + offset` is a no-op there); an
        /// in-process caller re-patches them against its allocated region.
        prop_ic_patches: Vec<(Value, u32)>,
        /// Adapter-offset placeholders (widened-ABI `call_indirect`): the
        /// Body's table slot is `funcidx - offset`, where funcidx is the
        /// callee's adapter slot. Bodies precede the contiguous adapter
        /// block, so the offset is the compiled-script count -- known only
        /// post-loop; mod.rs patches each placeholder const to it.
        body_off_patches: Vec<Value>,
        /// Ctor-nslots region base placeholders: an unresolved construct
        /// site's fast arm reads `region[4 * funcidx]` (u32 per
        /// funcref-table index, 0 = unknown) to size `create_this` for the
        /// classified ctor's full layout. mod.rs patches the base once the
        /// region is placed; the production caller fills the content from
        /// `ctor_nslots` x `sid_to_index`.
        ctor_nslots_patches: Vec<Value>,
        /// Further bodies of the same script (`docs/BASELINE.md` §5): under
        /// `pipeline=mir`, the baseline body behind the MIR body. Each takes
        /// a table slot after the adapter block (the in-process runner
        /// appends every function to the table) but is called only
        /// directly.
        extra_bodies: Vec<ExtraBody>,
        /// Direct-call placeholders in `body` for the extra bodies: `(Call
        /// value, extra index)`. Post-placement the caller sets each
        /// `Call`'s target to that extra body's function.
        extra_call_patches: Vec<(Value, usize)>,
    },
    /// Not compiled -- the script is left interpreted (the always-safe
    /// fallback). The reason (first unsupported op, or a type the fast path
    /// cannot yet handle) is reported for the coverage line. Skipping is sound;
    /// it is never a silent miscompile.
    Skipped(String),
}

/// A script's second function (`Outcome::Compiled::extra_bodies`).
pub struct ExtraBody {
    pub sig: Signature,
    pub body: FunctionBody,
    /// Adapter-offset placeholders in this body, as `body_off_patches`.
    pub body_off_patches: Vec<Value>,
    /// Direct-call placeholders in this body for the script's main body
    /// (a baseline onramp into MIR); patched like `extra_call_patches`.
    pub main_call_patches: Vec<Value>,
    /// Property-IC way-address placeholders in this body, as
    /// `prop_ic_patches`.
    pub prop_ic_patches: Vec<(Value, u32)>,
}

/// Point the placeholder `Call` at `v` in `body` to `target`.
pub(crate) fn patch_call(body: &mut FunctionBody, v: Value, target: waffle::Func) {
    match &mut body.values[v] {
        ValueDef::Operator(Operator::Call { function_index }, _, _) => *function_index = target,
        d => panic!("patch_call: {v} is not a call ({d:?})"),
    }
}

/// The absolute target pc of a relative branch at `pc` with signed `off`.
pub(crate) fn branch_target(pc: Pc, off: i32) -> Pc {
    pc.branch(off)
}

thread_local! {
    static EDGE_REBOX: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(crate) fn scan_loop_intervals(script: &Script) -> Vec<(u32, u32)> {
    let scan = loop_scan(script);
    let mut m: HashMap<u32, u32> = HashMap::default();
    for &(bpc, target) in &scan.back_edges {
        if scan.loopheads.contains(&target) {
            let end = bpc + 5;
            let e = m.entry(target).or_insert(end);
            *e = (*e).max(end);
        }
    }
    m.into_iter().collect()
}

/// The one bytecode walk both loop queries need: every `LoopHead` pc, and
/// every backwards branch as (branch pc, target pc).
struct LoopScan {
    pc: Pc,
    loopheads: HashSet<u32>,
    back_edges: Vec<(u32, u32)>,
}

fn loop_scan(script: &Script) -> LoopScan {
    struct Scan(LoopScan);
    impl Scan {
        fn branch(&mut self, off: i32) {
            if off < 0 {
                let pc = self.0.pc;
                self.0
                    .back_edges
                    .push((pc.get(), branch_target(pc, off).get()));
            }
        }
    }
    impl OpcodeVisitor for Scan {
        fn before_op(&mut self, pc: Pc, op: JSOp, _u: usize, _d: usize) {
            self.0.pc = pc;
            if op == JSOp::LoopHead {
                self.0.loopheads.insert(pc.get());
            }
        }
        fn goto_(&mut self, off: i32) {
            self.branch(off);
        }
        fn jump_if_false(&mut self, off: i32) {
            self.branch(off);
        }
        fn jump_if_true(&mut self, off: i32) {
            self.branch(off);
        }
        fn and_(&mut self, off: i32) {
            self.branch(off);
        }
        fn or_(&mut self, off: i32) {
            self.branch(off);
        }
        fn coalesce(&mut self, off: i32) {
            self.branch(off);
        }
    }
    script
        .parser()
        .visit(Scan(LoopScan {
            pc: Pc::new(0),
            loopheads: HashSet::default(),
            back_edges: Vec::new(),
        }))
        .0
}

/// Whether the script uses any closure op (`Lambda`/`GetAliasedVar`/
/// `SetAliasedVar`), so it needs an environment head in the prologue.
pub(crate) fn uses_env_ops(script: &Script) -> bool {
    use JSOp::*;
    script.parser().opcodes().any(|op| {
        matches!(
            op,
            Lambda
                | GetAliasedVar
                | SetAliasedVar
                | GetAliasedDebugVar
                | InitAliasedLexical
                | PushLexicalEnv
                | PopLexicalEnv
                | FreshenLexicalEnv
                | RecreateLexicalEnv
                | PushClassBodyEnv
                | PushVarEnv
                | EnterWith
                | LeaveWith
                | GetName
                | BindName
                | BindUnqualifiedName
                | BindVar
                | DelName
        )
    })
}

/// Whether the script reads `new.target` (directly or via `super()`), so the
/// prologue must spill the 6th ABI param into a rooted frame slot: the raw
/// i64 param SSA is not forwarded by a moving GC, and any may-GC call before
/// the reading op would leave it stale.
pub(crate) fn uses_new_target(script: &Script) -> bool {
    script.parser().opcodes().any(|op| {
        matches!(
            op,
            JSOp::NewTarget | JSOp::SuperCall | JSOp::SpreadSuperCall
        )
    })
}

/// Whether the script pushes the arguments object (`JSOp::Arguments`), so the
/// prologue must capture it before locals-init: actuals beyond `nargs` live
/// where the site word and the locals region start (`FrameLayout::site`) and are
/// clobbered by the `undefined` seeding. Capturing once in the prologue also
/// gives the required per-activation identity (the interpreter frame caches
/// its args object the same way).
pub(crate) fn uses_arguments(script: &Script) -> bool {
    script
        .parser()
        .opcodes()
        .any(|op| matches!(op, JSOp::Arguments))
}

/// Whether the script reads actual args directly (`JSOp::Rest`/`GetActualArg`),
/// so the frame must keep the actuals beyond the formals intact: they live
/// where the locals region starts and are otherwise clobbered by locals-init.
/// This piggy-backs on the `needs_args_obj` vp-rebase (which moves the variable
/// region above `sp + 8*max(argc - nargs, 0)`), without building an args object.
pub(crate) fn uses_actual_args(script: &Script) -> bool {
    script
        .parser()
        .opcodes()
        .any(|op| matches!(op, JSOp::Rest | JSOp::GetActualArg))
}

/// The set of call pcs where `script`'s `arguments` is forwarded into a
/// syntactic `T.apply(this, arguments)` call -- or `None` when the arguments
/// object cannot be soundly elided. Sound elision requires:
///   - `nargs == 0` (no formals => no mapped aliasing, no `GetArg`/`SetArg`
///     through the object, and the caller-frame actual slots are immutable for
///     the activation -- they are the would-be `arguments` elements);
///   - every value the `Arguments` op produces flows only into such calls,
///     tracked linearly: it may be stored once into a dedicated local (the
///     `arguments` var binding's `Arguments; SetLocal k; Pop` prologue), and
///     every `GetLocal k` must feed an apply-shaped call (kind 2, argc 2) as
///     the immediately-following op. Any other producer/consumer (Dup, another
///     store, an aliased store, `ArgumentsLength`, a jump in between, a second
///     write to `k`) makes the object observable => `None`.
/// Membership keys on the syntactic apply-site map (the callee node is a
/// `.apply` property read) -- compile-time target resolution is not required:
/// the forward helper reads the real callee/target from the stack at runtime,
/// enters a compiled target directly, and falls back to a faithful
/// reconstruction otherwise. What this check must guarantee is only that the
/// object itself is unobservable.
pub(crate) fn compute_apply_fwd_pcs(
    script: &Script,
    apply_sites: &HashMap<Site, CallForm>,
    source_id: u32,
) -> Option<HashSet<Pc>> {
    if script.nargs != 0 {
        return None;
    }
    struct Scan<'a> {
        apply_sites: &'a HashMap<Site, CallForm>,
        sid: u32,
        /// The single local holding the arguments value (its var binding).
        args_local: Option<u32>,
        /// The args value is on top of the operand stack entering the next op.
        on_stack: bool,
        /// The current op is the `SetLocal` that stores the args value.
        expect_set: bool,
        ok: bool,
        saw: bool,
        fwd: HashSet<Pc>,
    }
    impl OpcodeVisitor for Scan<'_> {
        fn before_op(&mut self, pc: Pc, op: JSOp, nuses: usize, _ndefs: usize) {
            use JSOp::*;
            if !self.ok {
                return;
            }
            let entering = self.on_stack;
            self.on_stack = false;
            self.expect_set = false;
            if entering {
                match op {
                    // The prologue store; SetLocal keeps the value on top.
                    SetLocal => {
                        self.expect_set = true;
                        self.on_stack = true;
                    }
                    Pop => {}
                    Call | CallContent | CallIgnoresRv
                        if nuses == 4
                            && self
                                .apply_sites
                                .get(&Site::new(ScriptId::new(self.sid), pc))
                                .is_some_and(|&k| k == CallForm::Apply) =>
                    {
                        self.fwd.insert(Pc::new(pc.get()));
                    }
                    _ => self.ok = false,
                }
            } else {
                match op {
                    Arguments => {
                        self.saw = true;
                        self.on_stack = true;
                    }
                    ArgumentsLength => self.ok = false,
                    _ => {}
                }
            }
        }
        fn set_local(&mut self, n: u32) {
            if !self.ok {
                return;
            }
            if self.expect_set {
                match self.args_local {
                    None => self.args_local = Some(n),
                    Some(k) if k == n => {}
                    Some(_) => self.ok = false,
                }
            } else if self.args_local == Some(n) {
                // Overwriting the args local with another value.
                self.ok = false;
            }
        }
        fn init_lexical(&mut self, n: u32) {
            self.set_local(n);
        }
        fn get_local(&mut self, n: u32) {
            if !self.ok {
                return;
            }
            if self.args_local == Some(n) {
                self.on_stack = true;
            }
        }
    }
    let s = script.parser().visit(Scan {
        apply_sites,
        sid: source_id,
        args_local: None,
        on_stack: false,
        expect_set: false,
        ok: true,
        saw: false,
        fwd: HashSet::default(),
    });
    if s.ok && s.saw && !s.fwd.is_empty() {
        Some(s.fwd)
    } else {
        None
    }
}

/// The pcs of the `.length` reads and `GetElem`s that consume `script`'s
/// arguments object, when those are its only uses, so the object need
/// never be made (MIR's arguments elision; `sc_list`, `sc_append`). The
/// object is unobservable when:
///   - the script is not a generator, and its formals, if it has any, are
///     `formals_pinned`: never written (no `SetArg`) and none closed over
///     (which the caller, holding the scope, decides), so a mapped object
///     would only ever read the actuals and an unmapped one reads them
///     anyway;
///   - every value an `Arguments` op pushes, or a `GetLocal` of a local it
///     is stored into (the `arguments` binding, `var a = arguments`: each
///     stored once, before any branch), is consumed by a `GetProp` of
///     `length` (the object on top), a `GetElem` (the object under the
///     index), a `Pop`, or such a store;
///   - none is on the operand stack at a block leader (so the model stays
///     straight-line), and those locals are written by nothing else.
/// `is_length` says whether a `GetProp`'s name index is `length`.
pub(crate) fn compute_args_reads(
    script: &Script,
    is_length: &dyn Fn(u32) -> bool,
    formals_closed_over: bool,
) -> Option<HashSet<Pc>> {
    use crate::wasm::baseline::layout::{leaders, StackDepths};
    let formals_pinned = script.nargs == 0
        || (!formals_closed_over
            && !script
                .parser()
                .opcodes()
                .any(|op| matches!(op, JSOp::SetArg)));
    if !formals_pinned || script.is_generator_or_async || !uses_arguments(script) {
        return None;
    }
    let depths = StackDepths::compute(script).ok()?;
    let leaders = leaders(script);
    let first_branch = leaders
        .iter()
        .copied()
        .find(|p| p.get() > 0)
        .map_or(u32::MAX, |p| p.get());
    struct Scan<'a> {
        depths: &'a StackDepths,
        leaders: &'a std::collections::BTreeSet<Pc>,
        first_branch: u32,
        is_length: &'a dyn Fn(u32) -> bool,
        /// Per operand-stack slot: whether it holds the arguments object.
        stack: Vec<bool>,
        args_locals: HashSet<u32>,
        pc: u32,
        /// The current op's pending check, resolved by its hook.
        pending: Pending,
        reads: HashSet<Pc>,
        ok: bool,
    }
    #[derive(PartialEq)]
    enum Pending {
        None,
        /// A `GetProp` of the object: its name must be `length`.
        Length,
        /// A `SetLocal` of the object (the value stays on top).
        Store,
        /// A `SetLocal` of something else: it must not be the args local.
        Other,
    }
    impl OpcodeVisitor for Scan<'_> {
        fn before_op(&mut self, pc: Pc, op: JSOp, nuses: usize, ndefs: usize) {
            use JSOp::*;
            if !self.ok {
                return;
            }
            self.pc = pc.get();
            self.pending = Pending::None;
            let depth = self.depths.at(pc).map(|d| d as usize);
            if self.leaders.contains(&pc) || depth.is_some_and(|d| d != self.stack.len()) {
                if self.stack.iter().any(|&b| b) {
                    self.ok = false;
                    return;
                }
                self.stack = vec![false; depth.unwrap_or(0)];
            }
            if nuses > self.stack.len() {
                self.ok = false;
                return;
            }
            let popped = self.stack.split_off(self.stack.len() - nuses);
            let args_in = popped.iter().any(|&b| b);
            match op {
                Arguments => self.stack.push(true),
                GetProp if args_in => {
                    self.pending = Pending::Length;
                    self.reads.insert(pc);
                    self.stack.push(false);
                }
                GetElem if args_in => {
                    if popped != [true, false] {
                        self.ok = false;
                        return;
                    }
                    self.reads.insert(pc);
                    self.stack.push(false);
                }
                Pop => {}
                SetLocal => {
                    self.pending = if args_in {
                        Pending::Store
                    } else {
                        Pending::Other
                    };
                    self.stack.push(args_in);
                }
                // A `GetLocal`'s value is pushed by its hook.
                GetLocal => {}
                _ if args_in => self.ok = false,
                _ => self.stack.extend(std::iter::repeat_n(false, ndefs)),
            }
        }
        fn get_prop(&mut self, n: u32) {
            if self.pending == Pending::Length && !(self.is_length)(n) {
                self.ok = false;
            }
        }
        fn set_local(&mut self, n: u32) {
            if !self.ok {
                return;
            }
            match self.pending {
                Pending::Store => {
                    if self.pc >= self.first_branch || !self.args_locals.insert(n) {
                        self.ok = false;
                    }
                }
                Pending::Other if self.args_locals.contains(&n) => self.ok = false,
                _ => {}
            }
        }
        fn init_lexical(&mut self, _n: u32) {
            // `let a = arguments`: not modelled.
            if self.stack.last() == Some(&true) {
                self.ok = false;
            }
        }
        fn get_local(&mut self, n: u32) {
            if self.ok {
                self.stack.push(self.args_locals.contains(&n));
            }
        }
    }
    let s = script.parser().visit(Scan {
        depths: &depths,
        leaders: &leaders,
        first_branch,
        is_length,
        stack: vec![],
        args_locals: HashSet::default(),
        pc: 0,
        pending: Pending::None,
        reads: HashSet::default(),
        ok: true,
    });
    (s.ok && !s.reads.is_empty()).then_some(s.reads)
}

/// The stable per-module translation context threaded into every script's
/// translation: the resolved helpers, the shared source, the module-wide
/// switches (inline budget, night_compiler/bigint gates), and the read-only analysis
/// tables (likely-class / call / apply / layout / gname-fuse maps). Built once
/// per `translate_all` run and passed by reference; the genuinely per-script
/// inputs (`m`, `atoms`, `source_id`, `script`, `is_global`) stay positional.
pub struct TranslateCtx<'a> {
    pub helpers: Helpers,
    pub source: &'a Source,
    pub opts: &'a Options,
    pub syn_gnames: &'a HashMap<NameId, u32>,
    /// Per binding row, its predicted function's script and address
    /// (`EnvLayout::binding_preds`).
    pub binding_preds: &'a HashMap<u32, (ScriptId, u32)>,
    /// The analysis output. Tables the translator reads unchanged are read
    /// straight off this; the `*_in` fields below are the ones the env
    /// layout DERIVES (address-bearing descriptors, merged views).
    pub facts: &'a LikelyFacts,
    pub this_layouts_in: &'a HashMap<ScriptId, ThisLayoutIn>,
    pub stamp_ctors_in: &'a HashMap<ScriptId, StampCtorIn>,
    /// Per property name: every layout that predicts it, and where. The
    /// unknown-receiver add arms compare the receiver's runtime stamp key
    /// against these instead of clearing SLOTS on any in-prefix add.
    pub layout_addpred_in: &'a HashMap<NameId, Vec<AddPred>>,
    /// Per ctor script: the slot count `this` must be allocated with to hold
    /// the ctor's full layout in fixed slots.
    pub ctor_nslots_in: &'a HashMap<ScriptId, u32>,
    /// Per this-forwarded init delegate: the stamp its exit advances to.
    pub deleg_restamps_in: &'a HashMap<ScriptId, StampCtorIn>,
    /// Per formal-receiver fill script: (formal index, the stamp its
    /// returns advance the formal's object to).
    pub arg_restamps_in: &'a HashMap<ScriptId, (u32, StampCtorIn)>,
    /// Per post-construction fill site: (local index, the stamp the
    /// sequence's last add advances the local's object to).
    pub local_restamps_in: &'a HashMap<Site, (u32, StampCtorIn)>,
    /// Shared-generated-ctor construct sites (`construct_site_keys`):
    /// per-site stamp descriptors, consulted where the script-keyed
    /// stamp/nslots maps miss (one ctor script, many classes).
    pub construct_sites_in: &'a HashMap<Site, StampCtorIn>,
    /// Object-literal stamp sites: site -> stamped layout id (rows whose
    /// fields all sit in fixed slots). The allocation stores the idx +
    /// SLOTS word so the literal-born population's class-fact guards hit.
    pub lit_stamps_in: &'a HashMap<Site, u32>,
    /// Object-literal sites -> their layout row's length (at most the
    /// engine's 16 fixed slots): the allocation's fixed-slot count, so
    /// every predicted field is a fixed slot, as the add check wants.
    pub lit_nslots_in: &'a HashMap<Site, u32>,
    pub prop_sites_in: &'a HashMap<Site, PropSiteIn>,
    pub method_sites_in: &'a HashMap<Site, MethodSiteIn>,
    /// The layout ids a stamp may make CLOSED (`closed_layouts`).
    pub closed_layouts_in: &'a HashSet<u32>,
    /// Same keying, each field's full predicted type (`ClassFieldFacts::
    /// types`): what MIR's TYPES bit asserts, for any type.
    pub layout_field_types_in: &'a HashMap<StampKey, HashMap<NameId, Claim>>,
    /// Array alloc site -> the whole class word a compiled allocation
    /// writes: the array's stamp key plus the validity bits that seed with
    /// it (`CLASS_WORD_*`), not a bare key.
    pub array_stamp_in: &'a HashMap<Site, u32>,
    /// Element site -> what the read fold may assume and what the write
    /// owes.
    pub array_elem_in: &'a HashMap<Site, ArrayElemIn>,
    /// Intersection of every array claim (see `EnvLayout`).
    pub array_any_claim: Option<ValueRange>,
    /// Global names whose binding is fused to a constant.
    pub fused_gnames: &'a HashMap<NameId, FusedGname>,
    /// Source ids of the scripts this batch leaves interpreted (the caller's
    /// `skip`): no body of theirs exists, so nothing may inline them, since
    /// an inlined frame's exit finishes in the callee's own body.
    pub not_translated: &'a HashSet<u32>,
}

/// One layout's prediction for a property name: the stamp key a receiver
/// must carry, and the byte offset that layout puts the name at. The
/// unknown-receiver add arm keeps SLOTS when the receiver's live key matches
/// a pair whose offset is the one being assigned.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct AddPred {
    pub key: StampKey,
    pub offset: u32,
}

/// What the analysis predicts about one element site's receiver: the stamp
/// key that identifies its array population, and the value mask and range
/// every element of that population is claimed to hold.
#[derive(Clone, Copy)]
pub struct ArrayElemIn {
    pub key: StampKey,
    pub mask: Prims,
    pub range: ValueRange,
}

/// A global binding proven to hold one constant: the address of the fuse
/// word that invalidates the claim, and the boxed value to fold in while it
/// reads zero.
#[derive(Clone, Copy)]
pub struct FusedGname {
    pub fuse_addr: u32,
    pub boxed: u64,
}

/// The value-boxing forms of the synthetic helper bodies here, which the
/// compiled tiers' inline boxing must agree with: a NaN reaching the boxed
/// representation has to be canonical (a raw NaN payload aliases the nunbox
/// tag space), and a double that is exactly an int32 -- but not -0 -- re-tags
/// as int32.
pub(super) trait BoxEmit {
    fn emit_un(&mut self, op: Operator, a: Value, result: Type) -> Value;
    fn emit_bin(&mut self, op: Operator, a: Value, b: Value, result: Type) -> Value;
    fn emit_i64c(&mut self, value: u64) -> Value;
    fn emit_sel(&mut self, ty: Type, a: Value, b: Value, cond: Value) -> Value;
}

pub(super) fn box_int32<E: BoxEmit>(e: &mut E, v: Value) -> Value {
    let payload = e.emit_un(Operator::I64ExtendI32U, v, Type::I64);
    let tag = e.emit_i64c(TAG_INT32 << 32);
    e.emit_bin(Operator::I64Or, payload, tag, Type::I64)
}

pub(super) fn canon_nan_f64<E: BoxEmit>(e: &mut E, f: Value) -> Value {
    let selfeq = e.emit_bin(Operator::F64Eq, f, f, Type::I32);
    let canon_bits = e.emit_i64c(0x7FF8_0000_0000_0000);
    let canon = e.emit_un(Operator::F64ReinterpretI64, canon_bits, Type::F64);
    e.emit_sel(Type::F64, f, canon, selfeq)
}

pub(super) fn box_f64_canonical<E: BoxEmit>(e: &mut E, f: Value) -> Value {
    let i = e.emit_un(Operator::I32TruncSatF64S, f, Type::I32);
    let back = e.emit_un(Operator::F64ConvertI32S, i, Type::F64);
    let eq = e.emit_bin(Operator::F64Eq, back, f, Type::I32);
    let bits = e.emit_un(Operator::I64ReinterpretF64, f, Type::I64);
    let negzero = e.emit_i64c(0x8000_0000_0000_0000);
    let is_negzero = e.emit_bin(Operator::I64Eq, bits, negzero, Type::I32);
    let not_negzero = e.emit_un(Operator::I32Eqz, is_negzero, Type::I32);
    let is_int32 = e.emit_bin(Operator::I32And, eq, not_negzero, Type::I32);
    let payload = e.emit_un(Operator::I64ExtendI32U, i, Type::I64);
    let tag = e.emit_i64c(TAG_INT32 << 32);
    let boxed_int = e.emit_bin(Operator::I64Or, payload, tag, Type::I64);
    e.emit_sel(Type::I64, boxed_int, bits, is_int32)
}

/// Minimal IR emitter for synthetic in-module helper bodies (no operand
/// stack / script state -- just blocks, ops, terminators): the ones that
/// are emitted once per module and called, rather than inlined at every
/// site (`night_ta_get`, `night_ic_get`, `night_call_classify`). No
/// context, no facts, no version identity: a helper body is the same code
/// every time.
pub(super) struct RawEmit {
    pub(super) body: FunctionBody,
    pub(super) cur: Block,
    mem: Memory,
}

impl RawEmit {
    pub(super) fn new(m: &Module, sig: Signature, mem: Memory) -> Self {
        let body = FunctionBody::new(m, sig);
        let cur = body.entry;
        RawEmit { body, cur, mem }
    }

    pub(super) fn param(&self, i: usize) -> Value {
        self.body.blocks[self.body.entry].params[i].1
    }

    pub(super) fn i32c(&mut self, value: u32) -> Value {
        let ty = self.body.single_type_list(Type::I32);
        let v = self.body.add_value(ValueDef::Operator(
            Operator::I32Const { value },
            Default::default(),
            ty,
        ));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn i64c(&mut self, value: u64) -> Value {
        let ty = self.body.single_type_list(Type::I64);
        let v = self.body.add_value(ValueDef::Operator(
            Operator::I64Const { value },
            Default::default(),
            ty,
        ));
        self.body.append_to_block(self.cur, v);
        v
    }

    fn f64c(&mut self, value: f64) -> Value {
        let ty = self.body.single_type_list(Type::F64);
        let v = self.body.add_value(ValueDef::Operator(
            Operator::F64Const {
                value: value.to_bits(),
            },
            Default::default(),
            ty,
        ));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn un(&mut self, op: Operator, a: Value, result: Type) -> Value {
        let args = self.body.arg_pool.single(a);
        let ty = self.body.single_type_list(result);
        let v = self.body.add_value(ValueDef::Operator(op, args, ty));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn bin(&mut self, op: Operator, a: Value, b: Value, result: Type) -> Value {
        let args = self.body.arg_pool.double(a, b);
        let ty = self.body.single_type_list(result);
        let v = self.body.add_value(ValueDef::Operator(op, args, ty));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn sel(&mut self, ty: Type, a: Value, b: Value, cond: Value) -> Value {
        let args = self.body.arg_pool.from_iter([a, b, cond].into_iter());
        let tys = self.body.single_type_list(ty);
        let v = self
            .body
            .add_value(ValueDef::Operator(Operator::TypedSelect { ty }, args, tys));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn load(&mut self, op: Operator, addr: Value, result: Type) -> Value {
        let args = self.body.arg_pool.single(addr);
        let ty = self.body.single_type_list(result);
        let v = self.body.add_value(ValueDef::Operator(op, args, ty));
        self.body.append_to_block(self.cur, v);
        v
    }

    pub(super) fn ld32(&mut self, addr: Value, offset: u32) -> Value {
        let memory = MemoryArg {
            align: 2,
            offset,
            memory: self.mem,
        };
        self.load(Operator::I32Load { memory }, addr, Type::I32)
    }

    pub(super) fn store(&mut self, op: Operator, addr: Value, value: Value) {
        let args = self.body.arg_pool.double(addr, value);
        let v = self
            .body
            .add_value(ValueDef::Operator(op, args, Default::default()));
        self.body.append_to_block(self.cur, v);
    }

    pub(super) fn marg(&self, align: u8, offset: u32) -> MemoryArg {
        MemoryArg {
            align: align.into(),
            offset,
            memory: self.mem,
        }
    }

    pub(super) fn condbr(&mut self, cond: Value, if_true: Block, if_false: Block) {
        self.body.set_terminator(
            self.cur,
            Terminator::CondBr {
                cond,
                if_true: BlockTarget {
                    block: if_true,
                    args: vec![],
                },
                if_false: BlockTarget {
                    block: if_false,
                    args: vec![],
                },
            },
        );
    }

    pub(super) fn ret(&mut self, values: Vec<Value>) {
        self.body
            .set_terminator(self.cur, Terminator::Return { values });
    }

    fn box_int32(&mut self, v: Value) -> Value {
        box_int32(self, v)
    }

    fn canon_nan_f64(&mut self, f: Value) -> Value {
        canon_nan_f64(self, f)
    }

    fn box_f64_canonical(&mut self, f: Value) -> Value {
        box_f64_canonical(self, f)
    }

    /// The clasp-classify chain shared by both helpers: load the receiver's
    /// clasp, compare against the 9 fixed-length TA classes (most-frequent
    /// kinds first), branch to the matching arm or `miss`. Returns the arm
    /// blocks in `ORDER_TA_KINDS` order; `self.cur` ends at `miss`.
    fn ta_classify(&mut self, obj: Value, ta_class_base: u32, miss: Block) -> Vec<Block> {
        let shape = self.ld32(obj, SHAPE_OFFSET);
        let base = self.ld32(shape, SHAPE_BASESHAPE_OFFSET);
        let clasp = self.ld32(base, BASESHAPE_CLASP_OFFSET);
        let arms: Vec<Block> = ORDER_TA_KINDS
            .iter()
            .map(|_| self.body.add_block())
            .collect();
        for (i, &k) in ORDER_TA_KINDS.iter().enumerate() {
            let cslot = self.i32c(ta_class_base + 4 * (u32::from(k.code()) - 1));
            let want = self.ld32(cslot, 0);
            let is_k = self.bin(Operator::I32Eq, clasp, want, Type::I32);
            let next = if i + 1 == ORDER_TA_KINDS.len() {
                miss
            } else {
                self.body.add_block()
            };
            self.condbr(is_k, arms[i], next);
            self.cur = next;
        }
        arms
    }

    /// Bounds-check `idx` against the TA's element count; in-bounds returns
    /// the element address for `kind`, OOB branches to `miss`.
    fn ta_elem_addr(&mut self, obj: Value, idx: Value, kind: TaKind, miss: Block) -> Value {
        let len = self.ld32(obj, TA_LENGTH_PAYLOAD_OFFSET);
        let inb = self.bin(Operator::I32LtU, idx, len, Type::I32);
        let ldb = self.body.add_block();
        self.condbr(inb, ldb, miss);
        self.cur = ldb;
        let data = self.ld32(obj, TA_DATA_PAYLOAD_OFFSET);
        let shift = kind.log2_bytes();
        if shift == 0 {
            self.bin(Operator::I32Add, data, idx, Type::I32)
        } else {
            let s = self.i32c(shift);
            let off = self.bin(Operator::I32Shl, idx, s, Type::I32);
            self.bin(Operator::I32Add, data, off, Type::I32)
        }
    }

    /// Kind-specific store of an unboxed int32 (no terminator). Mirrors
    /// Translator::emit_ta_store_int.
    fn ta_store_int(&mut self, addr: Value, kind: TaKind, v: Value) {
        match kind {
            TaKind::Int8 | TaKind::Uint8 => {
                let memory = self.marg(0, 0);
                self.store(Operator::I32Store8 { memory }, addr, v);
            }
            TaKind::Uint8Clamped => {
                let zero = self.i32c(0);
                let cap = self.i32c(255);
                let is_neg = self.bin(Operator::I32LtS, v, zero, Type::I32);
                let lo = self.sel(Type::I32, zero, v, is_neg);
                let over = self.bin(Operator::I32GtS, lo, cap, Type::I32);
                let c = self.sel(Type::I32, cap, lo, over);
                let memory = self.marg(0, 0);
                self.store(Operator::I32Store8 { memory }, addr, c);
            }
            TaKind::Int16 | TaKind::Uint16 => {
                let memory = self.marg(1, 0);
                self.store(Operator::I32Store16 { memory }, addr, v);
            }
            TaKind::Int32 | TaKind::Uint32 => {
                let memory = self.marg(2, 0);
                self.store(Operator::I32Store { memory }, addr, v);
            }
            TaKind::Float32 => {
                let f = self.un(Operator::F32ConvertI32S, v, Type::F32);
                let memory = self.marg(2, 0);
                self.store(Operator::F32Store { memory }, addr, f);
            }
            TaKind::Float64 => {
                let d = self.un(Operator::F64ConvertI32S, v, Type::F64);
                let memory = self.marg(3, 0);
                self.store(Operator::F64Store { memory }, addr, d);
            }
        }
    }
}

impl BoxEmit for RawEmit {
    fn emit_un(&mut self, op: Operator, a: Value, result: Type) -> Value {
        self.un(op, a, result)
    }
    fn emit_bin(&mut self, op: Operator, a: Value, b: Value, result: Type) -> Value {
        self.bin(op, a, b, result)
    }
    fn emit_i64c(&mut self, value: u64) -> Value {
        self.i64c(value)
    }
    fn emit_sel(&mut self, ty: Type, a: Value, b: Value, cond: Value) -> Value {
        self.sel(ty, a, b, cond)
    }
}

/// Classify-chain order for the polymorphic TA helpers: byte views first
/// (asm.js-style heaps), then the int/float word kinds.
const ORDER_TA_KINDS: [TaKind; 9] = [
    TaKind::Uint8,
    TaKind::Int32,
    TaKind::Float64,
    TaKind::Uint32,
    TaKind::Uint8Clamped,
    TaKind::Float32,
    TaKind::Int8,
    TaKind::Int16,
    TaKind::Uint16,
];

// Inline-IC way field offsets and the mega-table key/payload offsets, mirrored
// from the layout note above (and from `mir::abi`, which spells the same bytes
// for the inlined arms).
const IC_WAY_RECVSHAPE: u32 = 0;
const IC_WAY_MONO_OFF: u32 = 4;
const IC_WAY_HOLDERPTR: u32 = 8;
const MEGA_SHAPE: u32 = 0;
const MEGA_ATOM: u32 = 4;
const MEGA_HOLDERPTR: u32 = 8;
/// `NativeObject::slots_`, the out-of-line slot vector (mirrors `mir::abi`).
const NATIVE_SLOTS_OFFSET: u32 = 8;

impl RawEmit {
    /// Boxed-value tag test: the high word against `tag`.
    pub(crate) fn tag_is(&mut self, boxed: Value, tag: u64) -> Value {
        let shift = self.i64c(32);
        let hi64 = self.bin(Operator::I64ShrU, boxed, shift, Type::I64);
        let hi = self.un(Operator::I32WrapI64, hi64, Type::I32);
        let t = self.i32c(tag as u32);
        self.bin(Operator::I32Eq, hi, t, Type::I32)
    }

    /// Load an object slot from a cache row's coordinate (`NightSlotEnc`:
    /// byte offset | is-dynamic bit).
    fn slot_load(&mut self, obj: Value, slot_enc: Value) -> Value {
        let one = self.i32c(1);
        let is_dynamic = self.bin(Operator::I32And, slot_enc, one, Type::I32);
        let mask = self.i32c(!1);
        let off = self.bin(Operator::I32And, slot_enc, mask, Type::I32);
        let slots_ptr = self.ld32(obj, NATIVE_SLOTS_OFFSET);
        let slot_base = self.sel(Type::I32, slots_ptr, obj, is_dynamic);
        let addr = self.bin(Operator::I32Add, slot_base, off, Type::I32);
        let memory = self.marg(3, 0);
        self.load(Operator::I64Load { memory }, addr, Type::I64)
    }

    /// The shared hit tail: validate the holder's live shape, then read the
    /// slot, or return `undefined` for a proven absence. `entry_base +
    /// hp_off` is `[holderPtr, holderShape, slotEnc]` in both the per-site
    /// way and the mega row, which is what lets one tail serve both probes.
    /// Returns from the function.
    pub(crate) fn ic_hit_tail(
        &mut self,
        objptr: Value,
        entry_base: Value,
        hp_off: u32,
        miss: Block,
    ) {
        let hp = self.ld32(entry_base, hp_off);
        let chs = self.ld32(entry_base, hp_off + 4);
        let slot_enc = self.ld32(entry_base, hp_off + 8);
        let zero = self.i32c(0);
        let hp_is_own = self.bin(Operator::I32Eq, hp, zero, Type::I32);
        let base = self.sel(Type::I32, objptr, hp, hp_is_own);
        let live_hs = self.ld32(base, SHAPE_OFFSET);
        let ok = self.bin(Operator::I32Eq, live_hs, chs, Type::I32);
        let load_blk = self.body.add_block();
        self.condbr(ok, load_blk, miss);
        self.cur = load_blk;
        self.slot_or_absent(base, slot_enc);
    }

    /// Return `undefined` for the absent `slot_enc`, else the slot it names
    /// off `base`.
    fn slot_or_absent(&mut self, base: Value, slot_enc: Value) {
        let absent = self.i32c(IC_SLOT_ENC_ABSENT);
        let is_absent = self.bin(Operator::I32Eq, slot_enc, absent, Type::I32);
        let (abs_blk, ld_blk) = (self.body.add_block(), self.body.add_block());
        self.condbr(is_absent, abs_blk, ld_blk);
        self.cur = abs_blk;
        let undef = self.i64c(TAG_UNDEFINED << 32);
        self.ret(vec![undef]);
        self.cur = ld_blk;
        let v = self.slot_load(base, slot_enc);
        self.ret(vec![v]);
    }
}

/// In-module generic property-get IC probe: `night_ic_get(recvBoxed, atomId,
/// wayBase) -> boxed` with magic bits signalling a miss.
///
/// This is the fact-free property read -- the arm a site takes when the
/// analysis knows no layout for it. It is the same code at every such site,
/// varying only in the per-site way address and the atom id, so it is emitted
/// once and called rather than inlined 43,000 times. A monomorphic site pays
/// one direct call; the alternative it replaces is ~290 bytes of holder tail,
/// poly sentinel, mega hash and a duplicate hit tail at every site.
///
/// A primitive receiver (a string, number or boolean) is keyed by its pseudo
/// shape, its rows naming a holder on its prototype chain.
///
/// Pure leaf: linear-memory reads only, no GC, no engine crossing, so the
/// caller keeps its facts and its track across the call.
pub fn build_ic_get_helper(
    m: &mut Module,
    mem: Memory,
    mega_get_base: u32,
    strlit_slot: u32,
) -> Func {
    let sig = m.signatures.push(SignatureData {
        params: vec![Type::I64, Type::I32, Type::I32],
        returns: vec![Type::I64],
    });
    let mut e = RawEmit::new(m, sig, mem);
    let recv_boxed = e.param(0);
    let atom_v = e.param(1);
    let way_base = e.param(2);

    let miss = e.body.add_block();
    let way0 = e.body.add_block();
    let shape = e.body.add_blockparam(way0, Type::I32);
    let (obj_blk, prim_blk) = (e.body.add_block(), e.body.add_block());
    let objptr = e.un(Operator::I32WrapI64, recv_boxed, Type::I32);
    let is_obj = e.tag_is(recv_boxed, TAG_OBJECT);
    e.condbr(is_obj, obj_blk, prim_blk);

    e.cur = miss;
    let magic = e.i64c(TAG_MAGIC << 32);
    e.ret(vec![magic]);

    e.cur = obj_blk;
    let oshape = e.ld32(objptr, SHAPE_OFFSET);
    e.body.set_terminator(
        e.cur,
        Terminator::Br {
            target: BlockTarget {
                block: way0,
                args: vec![oshape],
            },
        },
    );
    // A primitive's pseudo shape (its rows always name a holder, so the
    // own-slot arms below never read off the non-pointer `objptr`).
    e.cur = prim_blk;
    let sh32 = e.i64c(32);
    let hi = e.bin(Operator::I64ShrU, recv_boxed, sh32, Type::I64);
    let tag = e.un(Operator::I32WrapI64, hi, Type::I32);
    let mut pseudo = e.i32c(0);
    for (t, ps) in [
        (TAG_INT32 as u32, IC_PRIM_NUMBER_SHAPE),
        (TAG_BOOLEAN as u32, IC_PRIM_BOOLEAN_SHAPE),
        (TAG_STRING as u32, IC_PRIM_STRING_SHAPE),
    ] {
        let k = e.i32c(t);
        let is = e.bin(Operator::I32Eq, tag, k, Type::I32);
        let v = e.i32c(ps);
        pseudo = e.sel(Type::I32, v, pseudo, is);
    }
    let clear = e.i32c(TAG_CLEAR);
    let is_dbl = e.bin(Operator::I32LtU, tag, clear, Type::I32);
    let num = e.i32c(IC_PRIM_NUMBER_SHAPE);
    let pseudo = e.sel(Type::I32, num, pseudo, is_dbl);
    let keyed = e.body.add_block();
    e.condbr(pseudo, keyed, miss);
    e.cur = keyed;
    e.body.set_terminator(
        e.cur,
        Terminator::Br {
            target: BlockTarget {
                block: way0,
                args: vec![pseudo],
            },
        },
    );

    e.cur = way0;
    // The way chain, sharing one hit block (the inline arm's twin): the
    // matched way's address is the block parameter.
    let hit_blk = e.body.add_block();
    let way = e.body.add_blockparam(hit_blk, Type::I32);
    let poly_blk = e.body.add_block();
    for w in 0..INLINE_IC_WAYS {
        let wb = if w == 0 {
            way_base
        } else {
            let off = e.i32c(w * INLINE_IC_WAY_BYTES);
            e.bin(Operator::I32Add, way_base, off, Type::I32)
        };
        let wshape = e.ld32(wb, IC_WAY_RECVSHAPE);
        let m = e.bin(Operator::I32Eq, shape, wshape, Type::I32);
        let next = if w + 1 < INLINE_IC_WAYS {
            e.body.add_block()
        } else {
            poly_blk
        };
        e.body.set_terminator(
            e.cur,
            Terminator::CondBr {
                cond: m,
                if_true: BlockTarget {
                    block: hit_blk,
                    args: vec![wb],
                },
                if_false: BlockTarget {
                    block: next,
                    args: vec![],
                },
            },
        );
        e.cur = next;
    }

    // The hit: the pre-decoded own fixed-slot byte offset, else the holder
    // tail.
    e.cur = hit_blk;
    let moff = e.ld32(way, IC_WAY_MONO_OFF);
    let zero = e.i32c(0);
    let is_fast = e.bin(Operator::I32Ne, moff, zero, Type::I32);
    let fastw_blk = e.body.add_block();
    let tail_blk = e.body.add_block();
    e.condbr(is_fast, fastw_blk, tail_blk);
    e.cur = fastw_blk;
    let addr = e.bin(Operator::I32Add, objptr, moff, Type::I32);
    let memory = e.marg(3, 0);
    let fast = e.load(Operator::I64Load { memory }, addr, Type::I64);
    e.ret(vec![fast]);
    e.cur = tail_blk;
    e.ic_hit_tail(objptr, way, IC_WAY_HOLDERPTR, miss);

    // Past the ways. A site with a free way (the fill is in order, so the
    // last way empty means one is free) skips the mega table, so the C++
    // helper's populate fills the way: the mega table is keyed by (shape,
    // atom) alone and another site may already have seeded this pair, which
    // would otherwise serve this site from the hash forever with its ways
    // empty. A full site probes the mega table for its extra shapes. Both
    // then probe the guarded chain, whose rows no way can hold.
    e.cur = poly_blk;
    // The hash mirrors NightRuntime.cpp's CacheHash (the mega table's and
    // the guarded chain's). Inlined, the atom half folds into an
    // immediate; here the atom is a parameter, so it costs one multiply on
    // a path that is never hot.
    let three = e.i32c(3);
    let sh = e.bin(Operator::I32ShrU, shape, three, Type::I32);
    let k1 = e.i32c(2654435761);
    let h1 = e.bin(Operator::I32Mul, sh, k1, Type::I32);
    let k2c = e.i32c(0x9e37_79b9);
    let k2 = e.bin(Operator::I32Mul, atom_v, k2c, Type::I32);
    let h = e.bin(Operator::I32Xor, h1, k2, Type::I32);
    let last_off = e.i32c((INLINE_IC_WAYS - 1) * INLINE_IC_WAY_BYTES);
    let last_way = e.bin(Operator::I32Add, way_base, last_off, Type::I32);
    let last_shape = e.ld32(last_way, IC_WAY_RECVSHAPE);
    let last_empty = e.un(Operator::I32Eqz, last_shape, Type::I32);
    let mega_blk = e.body.add_block();
    let gchain_blk = e.body.add_block();
    e.condbr(last_empty, gchain_blk, mega_blk);
    e.cur = mega_blk;
    let mask = e.i32c(MEGA_GET_SIZE - 1);
    let idx = e.bin(Operator::I32And, h, mask, Type::I32);
    let stride = e.i32c(MEGA_GET_ENTRY_BYTES);
    let off = e.bin(Operator::I32Mul, idx, stride, Type::I32);
    let mbase = e.i32c(mega_get_base);
    let entry = e.bin(Operator::I32Add, mbase, off, Type::I32);
    let eshape = e.ld32(entry, MEGA_SHAPE);
    let eatom = e.ld32(entry, MEGA_ATOM);
    let m_shape = e.bin(Operator::I32Eq, eshape, shape, Type::I32);
    let m_atom = e.bin(Operator::I32Eq, eatom, atom_v, Type::I32);
    let m_hit = e.bin(Operator::I32And, m_shape, m_atom, Type::I32);
    let mega_hit_blk = e.body.add_block();
    e.condbr(m_hit, mega_hit_blk, gchain_blk);
    e.cur = mega_hit_blk;
    e.ic_hit_tail(objptr, entry, MEGA_HOLDERPTR, gchain_blk);

    // The guarded chain: the rows the ways and the mega table cannot hold
    // (a chain longer than one holder guard proves: deep absences, a
    // primitive's absences, chains through an invalidated-teleporting
    // prototype). Every hop's live shape, then the last hop's slot or
    // `undefined`.
    e.cur = gchain_blk;
    let gslot = e.i32c(strlit_slot + STRLIT_GCHAIN_ADDR_OFF);
    let gbase = e.ld32(gslot, 0);
    let gmask = e.i32c(GCHAIN_SIZE - 1);
    let gidx = e.bin(Operator::I32And, h, gmask, Type::I32);
    let gstride = e.i32c(GCHAIN_ENTRY_BYTES);
    let goff = e.bin(Operator::I32Mul, gidx, gstride, Type::I32);
    let g = e.bin(Operator::I32Add, gbase, goff, Type::I32);
    let gshape = e.ld32(g, MEGA_SHAPE);
    let gatom = e.ld32(g, MEGA_ATOM);
    let g_shape = e.bin(Operator::I32Eq, gshape, shape, Type::I32);
    let g_atom = e.bin(Operator::I32Eq, gatom, atom_v, Type::I32);
    let g_hit = e.bin(Operator::I32And, g_shape, g_atom, Type::I32);
    let hops_blk = e.body.add_block();
    e.condbr(g_hit, hops_blk, miss);
    e.cur = hops_blk;
    let nhops = e.ld32(g, GCHAIN_NHOPS_OFF);
    let done = e.body.add_block();
    let holder = e.body.add_blockparam(done, Type::I32);
    let mut prev = e.i32c(0);
    for hop in 0..GCHAIN_MAX_HOPS {
        // Past the row's last hop: the previous hop is the holder.
        if hop > 0 {
            let k = e.i32c(hop);
            let past = e.bin(Operator::I32GeU, k, nhops, Type::I32);
            let next = e.body.add_block();
            e.body.set_terminator(
                e.cur,
                Terminator::CondBr {
                    cond: past,
                    if_true: BlockTarget {
                        block: done,
                        args: vec![prev],
                    },
                    if_false: BlockTarget {
                        block: next,
                        args: vec![],
                    },
                },
            );
            e.cur = next;
        }
        let p = e.ld32(g, GCHAIN_PROTO_PTR_OFF + 4 * hop);
        let ps = e.ld32(g, GCHAIN_PROTO_SHAPE_OFF + 4 * hop);
        let live = e.ld32(p, SHAPE_OFFSET);
        let same = e.bin(Operator::I32Eq, live, ps, Type::I32);
        let next = e.body.add_block();
        e.condbr(same, next, miss);
        e.cur = next;
        prev = p;
    }
    e.body.set_terminator(
        e.cur,
        Terminator::Br {
            target: BlockTarget {
                block: done,
                args: vec![prev],
            },
        },
    );
    e.cur = done;
    let genc = e.ld32(g, GCHAIN_SLOT_ENC_OFF);
    e.slot_or_absent(holder, genc);

    m.funcs
        .push(FuncDecl::Body(sig, "night_ic_get".to_string(), e.body))
}

/// Build the two in-module polymorphic typed-array element helpers, used by
/// elem sites with no (or a wrong) compile-time kind prediction. Both are
/// pure leaves (no GC, no engine crossing, no rooting):
///   - `night_ta_get(objptr, idx) -> boxed` -- magic-tagged bits signal a miss
///     (a real TA element is always a number, never magic);
///   - `night_ta_set(objptr, idx, val) -> stored?` -- 0 on any miss (not a TA,
///     OOB, non-number value, non-int32-exact double into an integer kind).
/// The caller reaches them only with an object receiver and int32 key (the
/// dense-arm precondition), so the clasp chain dereference is safe.
pub fn build_ta_poly_helpers(m: &mut Module, mem: Memory, ta_class_base: u32) -> (Func, Func) {
    let get_sig = m.signatures.push(SignatureData {
        params: vec![Type::I32, Type::I32],
        returns: vec![Type::I64],
    });
    let ta_get = {
        let mut e = RawEmit::new(m, get_sig, mem);
        let obj = e.param(0);
        let idx = e.param(1);
        let miss = e.body.add_block();
        let arms = e.ta_classify(obj, ta_class_base, miss);
        e.cur = miss;
        let magic = e.i64c(TAG_MAGIC << 32);
        e.ret(vec![magic]);
        for (i, &k) in ORDER_TA_KINDS.iter().enumerate() {
            e.cur = arms[i];
            let addr = e.ta_elem_addr(obj, idx, k, miss);
            let boxed = match k {
                TaKind::Int8 => {
                    let memory = e.marg(0, 0);
                    let u = e.load(Operator::I32Load8U { memory }, addr, Type::I32);
                    let v = e.un(Operator::I32Extend8S, u, Type::I32);
                    e.box_int32(v)
                }
                TaKind::Uint8 | TaKind::Uint8Clamped => {
                    let memory = e.marg(0, 0);
                    let v = e.load(Operator::I32Load8U { memory }, addr, Type::I32);
                    e.box_int32(v)
                }
                TaKind::Int16 => {
                    let memory = e.marg(1, 0);
                    let u = e.load(Operator::I32Load16U { memory }, addr, Type::I32);
                    let v = e.un(Operator::I32Extend16S, u, Type::I32);
                    e.box_int32(v)
                }
                TaKind::Uint16 => {
                    let memory = e.marg(1, 0);
                    let v = e.load(Operator::I32Load16U { memory }, addr, Type::I32);
                    e.box_int32(v)
                }
                TaKind::Int32 => {
                    let memory = e.marg(2, 0);
                    let v = e.load(Operator::I32Load { memory }, addr, Type::I32);
                    e.box_int32(v)
                }
                TaKind::Uint32 => {
                    let memory = e.marg(2, 0);
                    let v = e.load(Operator::I32Load { memory }, addr, Type::I32);
                    let f = e.un(Operator::F64ConvertI32U, v, Type::F64);
                    let boxed_dbl = e.box_f64_canonical(f);
                    let boxed_int = e.box_int32(v);
                    let zero = e.i32c(0);
                    let is_small = e.bin(Operator::I32GeS, v, zero, Type::I32);
                    e.sel(Type::I64, boxed_int, boxed_dbl, is_small)
                }
                TaKind::Float32 => {
                    let memory = e.marg(2, 0);
                    let f = e.load(Operator::F32Load { memory }, addr, Type::F32);
                    let d = e.un(Operator::F64PromoteF32, f, Type::F64);
                    let d = e.canon_nan_f64(d);
                    e.box_f64_canonical(d)
                }
                TaKind::Float64 => {
                    let memory = e.marg(3, 0);
                    let d = e.load(Operator::F64Load { memory }, addr, Type::F64);
                    let d = e.canon_nan_f64(d);
                    e.box_f64_canonical(d)
                }
            };
            e.ret(vec![boxed]);
        }
        m.funcs
            .push(FuncDecl::Body(get_sig, "night_ta_get".to_string(), e.body))
    };

    let set_sig = m.signatures.push(SignatureData {
        params: vec![Type::I32, Type::I32, Type::I64],
        returns: vec![Type::I32],
    });
    let ta_set = {
        let mut e = RawEmit::new(m, set_sig, mem);
        let obj = e.param(0);
        let idx = e.param(1);
        let val = e.param(2);
        let miss = e.body.add_block();
        let arms = e.ta_classify(obj, ta_class_base, miss);
        e.cur = miss;
        let zero = e.i32c(0);
        e.ret(vec![zero]);
        for (i, &k) in ORDER_TA_KINDS.iter().enumerate() {
            e.cur = arms[i];
            let addr = e.ta_elem_addr(obj, idx, k, miss);
            let shift32 = e.i64c(32);
            let hi64 = e.bin(Operator::I64ShrU, val, shift32, Type::I64);
            let hi = e.un(Operator::I32WrapI64, hi64, Type::I32);
            let int_tag = e.i32c(TAG_INT32 as u32);
            let is_int = e.bin(Operator::I32Eq, hi, int_tag, Type::I32);
            let int_blk = e.body.add_block();
            let chk_dbl = e.body.add_block();
            e.condbr(is_int, int_blk, chk_dbl);
            e.cur = int_blk;
            let v = e.un(Operator::I32WrapI64, val, Type::I32);
            e.ta_store_int(addr, k, v);
            let one = e.i32c(1);
            e.ret(vec![one]);
            e.cur = chk_dbl;
            let clear = e.i32c(0xFFFF_FF80);
            let is_dbl = e.bin(Operator::I32LeU, hi, clear, Type::I32);
            let dbl_blk = e.body.add_block();
            e.condbr(is_dbl, dbl_blk, miss);
            e.cur = dbl_blk;
            let f = e.un(Operator::F64ReinterpretI64, val, Type::F64);
            match k {
                TaKind::Int8
                | TaKind::Uint8
                | TaKind::Int16
                | TaKind::Uint16
                | TaKind::Int32
                | TaKind::Uint32 => {
                    let i32v = e.un(Operator::I32TruncSatF64S, f, Type::I32);
                    let back = e.un(Operator::F64ConvertI32S, i32v, Type::F64);
                    let exact = e.bin(Operator::F64Eq, back, f, Type::I32);
                    let ok_blk = e.body.add_block();
                    e.condbr(exact, ok_blk, miss);
                    e.cur = ok_blk;
                    e.ta_store_int(addr, k, i32v);
                }
                TaKind::Uint8Clamped => {
                    let z = e.f64c(0.0);
                    let cap = e.f64c(255.0);
                    let lo = e.bin(Operator::F64Max, f, z, Type::F64);
                    let c = e.bin(Operator::F64Min, lo, cap, Type::F64);
                    let r = e.un(Operator::F64Nearest, c, Type::F64);
                    let i32v = e.un(Operator::I32TruncSatF64S, r, Type::I32);
                    let memory = e.marg(0, 0);
                    e.store(Operator::I32Store8 { memory }, addr, i32v);
                }
                TaKind::Float32 => {
                    let g = e.un(Operator::F32DemoteF64, f, Type::F32);
                    let memory = e.marg(2, 0);
                    e.store(Operator::F32Store { memory }, addr, g);
                }
                TaKind::Float64 => {
                    let memory = e.marg(3, 0);
                    e.store(Operator::F64Store { memory }, addr, f);
                }
            }
            let one2 = e.i32c(1);
            e.ret(vec![one2]);
        }
        m.funcs
            .push(FuncDecl::Body(set_sig, "night_ta_set".to_string(), e.body))
    };

    (ta_get, ta_set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{ScopeData, SourceObject, SourceObjectId};
    use waffle::entity::EntityRef;
    use waffle::SignatureData;
    use waffle::{MemoryData, Module};

    /// A `TranslateCtx` with every analysis table empty -- the shape a
    /// script gets when there is no likely-type input at all. The engine
    /// builds its ctx in `wasm/mod.rs`; tests that need one table filled in
    /// use struct-update syntax over this.
    fn empty_ctx<'a>(helpers: Helpers, source: &'a Source, opts: &'a Options) -> TranslateCtx<'a> {
        TranslateCtx {
            helpers,
            source,
            opts,
            syn_gnames: empty_syn_gnames(),
            binding_preds: empty_binding_preds(),
            facts: empty_facts(),
            this_layouts_in: empty_this_layouts(),
            stamp_ctors_in: empty_stamp_ctors(),
            layout_addpred_in: empty_layout_addpred(),
            ctor_nslots_in: empty_ctor_nslots(),
            deleg_restamps_in: empty_stamp_ctors(),
            arg_restamps_in: empty_arg_restamps(),
            local_restamps_in: empty_local_restamps(),
            construct_sites_in: empty_construct_sites(),
            lit_stamps_in: empty_lit_stamps(),
            lit_nslots_in: empty_lit_stamps(),
            prop_sites_in: empty_prop_sites(),
            method_sites_in: empty_method_sites(),
            closed_layouts_in: empty_closed_layouts(),
            layout_field_types_in: empty_layout_field_types(),
            array_stamp_in: empty_array_stamp(),
            array_elem_in: empty_array_elem(),
            array_any_claim: None,
            fused_gnames: empty_fused_gnames(),
            not_translated: empty_not_translated(),
        }
    }

    fn empty_not_translated() -> &'static HashSet<u32> {
        static EMPTY: std::sync::OnceLock<HashSet<u32>> = std::sync::OnceLock::new();
        EMPTY.get_or_init(HashSet::default)
    }

    /// Translate one script with no analysis input with the baseline tier,
    /// through its production entry point.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn translate_script(
        m: &mut Module,
        helpers: Helpers,
        source: &Source,
        atoms: &mut AtomTable,
        source_id: u32,
        script: &Script,
        opts: &Options,
    ) -> Result<Outcome, String> {
        let ctx = empty_ctx(helpers, source, opts);
        crate::wasm::baseline::translate_script(
            &ctx,
            m,
            atoms,
            ScriptId::new(source_id),
            script,
            false,
        )
    }

    /// Define a `fn $name() -> &'static $ty` returning a process-shared
    /// empty (`Default`) analysis table: what a script sees when it is
    /// translated without whole-module analysis input.
    macro_rules! empty_table {
        ($name:ident, $ty:ty) => {
            fn $name() -> &'static $ty {
                static EMPTY: std::sync::OnceLock<$ty> = std::sync::OnceLock::new();
                EMPTY.get_or_init(<$ty>::default)
            }
        };
    }

    empty_table!(empty_facts, LikelyFacts);

    empty_table!(empty_construct_sites, HashMap<Site, StampCtorIn>);
    empty_table!(empty_lit_stamps, HashMap<Site, u32>);
    empty_table!(empty_fused_gnames, HashMap<NameId, FusedGname>);
    empty_table!(empty_prop_sites, HashMap<Site, PropSiteIn>);
    empty_table!(empty_method_sites, HashMap<Site, MethodSiteIn>);
    empty_table!(empty_closed_layouts, HashSet<u32>);
    empty_table!(empty_this_layouts, HashMap<ScriptId, ThisLayoutIn>);
    empty_table!(empty_stamp_ctors, HashMap<ScriptId, StampCtorIn>);
    empty_table!(empty_arg_restamps, HashMap<ScriptId, (u32, StampCtorIn)>);
    empty_table!(empty_local_restamps, HashMap<Site, (u32, StampCtorIn)>);
    empty_table!(empty_layout_addpred, HashMap<NameId, Vec<AddPred>>);
    empty_table!(empty_ctor_nslots, HashMap<ScriptId, u32>);
    empty_table!(empty_layout_field_types, HashMap<StampKey, HashMap<NameId, Claim>>);
    empty_table!(empty_array_stamp, HashMap<Site, u32>);
    empty_table!(empty_array_elem, HashMap<Site, ArrayElemIn>);
    empty_table!(empty_syn_gnames, HashMap<NameId, u32>);
    empty_table!(empty_binding_preds, HashMap<u32, (ScriptId, u32)>);
    fn op_byte(o: JSOp) -> u8 {
        o as u16 as u8
    }

    fn stub(m: &mut Module, sig: Signature, ret_i32: bool, name: &str) -> Func {
        let mut body = FunctionBody::new(m, sig);
        let entry = body.entry;
        let values = if ret_i32 {
            let ty = body.single_type_list(Type::I32);
            let z = body.add_value(ValueDef::Operator(
                Operator::I32Const { value: 0 },
                Default::default(),
                ty,
            ));
            body.append_to_block(entry, z);
            vec![z]
        } else {
            vec![]
        };
        body.set_terminator(entry, Terminator::Return { values });
        m.funcs
            .push(waffle::FuncDecl::Body(sig, name.to_string(), body))
    }

    fn stub_i64(m: &mut Module, sig: Signature, name: &str) -> Func {
        let mut body = FunctionBody::new(m, sig);
        let entry = body.entry;
        let ty = body.single_type_list(Type::I64);
        let z = body.add_value(ValueDef::Operator(
            Operator::I64Const { value: 0 },
            Default::default(),
            ty,
        ));
        body.append_to_block(entry, z);
        body.set_terminator(entry, Terminator::Return { values: vec![z] });
        m.funcs
            .push(waffle::FuncDecl::Body(sig, name.to_string(), body))
    }

    fn stub_f64(m: &mut Module, sig: Signature, name: &str) -> Func {
        let mut body = FunctionBody::new(m, sig);
        let entry = body.entry;
        let ty = body.single_type_list(Type::F64);
        let z = body.add_value(ValueDef::Operator(
            Operator::F64Const { value: 0 },
            Default::default(),
            ty,
        ));
        body.append_to_block(entry, z);
        body.set_terminator(entry, Terminator::Return { values: vec![z] });
        m.funcs
            .push(waffle::FuncDecl::Body(sig, name.to_string(), body))
    }

    fn module_with_helpers() -> (Module<'static>, Helpers) {
        // Where the builtin cells start in the host-constant block (the
        // helpers' base, `prop_ic_gen_base`, is 0).
        use crate::region_shape::HOST_BUILTIN_CELLS_OFF as CELLS;
        let mut m = Module::empty();
        let mem = m.memories.push(MemoryData {
            initial_pages: 1,
            maximum_pages: None,
            segments: Vec::new(),
        });
        // The compiled-body ABI signature + a funcref table, for
        // specialized-call `call_indirect`.
        let night_abi_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I64,
            ],
            returns: vec![Type::I32],
        });
        let indirect_table = m.tables.push(waffle::TableData {
            ty: Type::FuncRef,
            initial: 1,
            max: None,
            func_elements: Some(vec![waffle::Func::invalid()]),
        });
        let direct_call_stub = stub(&mut m, night_abi_sig, true, "night_direct_stub");
        let night_abi_sig2 = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I64,
            ],
            returns: vec![Type::I32, Type::I32],
        });
        let regex_matcher_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32; 6],
            returns: vec![Type::I32],
        });
        let direct_call_stub2 = {
            let mut body = FunctionBody::new(&m, night_abi_sig2);
            let entry = body.entry;
            let ty = body.single_type_list(Type::I32);
            let one = body.add_value(ValueDef::Operator(
                Operator::I32Const { value: 1 },
                Default::default(),
                ty,
            ));
            body.append_to_block(entry, one);
            // Flags word (thread C polarity): all-set = effects happened;
            // the inert stub must never read as a clean return.
            let z = body.add_value(ValueDef::Operator(
                Operator::I32Const { value: 3 },
                Default::default(),
                ty,
            ));
            body.append_to_block(entry, z);
            body.set_terminator(
                entry,
                Terminator::Return {
                    values: vec![one, z],
                },
            );
            m.funcs.push(waffle::FuncDecl::Body(
                night_abi_sig2,
                "night_direct_stub2".to_string(),
                body,
            ))
        };
        // All may-GC helpers take `(cx, top, ...args)` -> i32 (top is the GC scan
        // limit + the scratch out-slot; helpers write any result there).
        let add_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![Type::I32],
        });
        // call / call_iter / native_dispatch: (cx, top, frame, argc, callerSp)
        // -> ok. `callerSp` is the calling compiled frame's base (0: none),
        // which the helper records for the engine's scripted-caller queries.
        let call_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32; 5],
            returns: vec![Type::I32],
        });
        let getp_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let setp_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let getg_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let gete_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![Type::I32],
        });
        let sete_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let add = stub(&mut m, add_sig, true, "night_runtime_add");
        let concat = stub(&mut m, add_sig, true, "night_runtime_concat");
        let call = stub(&mut m, call_sig, true, "night_runtime_call");
        let call_iter = stub(&mut m, call_sig, true, "night_runtime_call_iter");
        let native_dispatch = stub(&mut m, call_sig, true, "night_runtime_native_dispatch");
        // apply_fwd: (cx i32, top i32, applyFn i64, target i64, this i64,
        // callerSp i32, callerArgc i32) -> i32.
        let apply_fwd_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let apply_fwd = stub(&mut m, apply_fwd_sig, true, "night_runtime_apply_fwd");
        // construct: (cx i32, top i32, frame i32, argc i32, nSlots i32,
        // stampWord i32, callerSp i32) -> i32.
        let construct_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32; 7],
            returns: vec![Type::I32],
        });
        let construct = stub(&mut m, construct_sig, true, "night_runtime_construct");
        let rest_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32; 5],
            returns: vec![Type::I32],
        });
        let set_property = stub(&mut m, setp_sig, true, "night_runtime_set_property");
        // IC get: (cx i32, top i32, recv i64, atomId i32, cacheIdx i32) -> i32.
        let getic_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let get_prop_ic_miss = stub(&mut m, getic_sig, true, "night_runtime_get_prop_ic_miss");
        // IC set: (cx, top, recv i64, atomId i32, val i64, cacheIdx i32,
        // strict i32) -> i32.
        let setic_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let set_prop_ic_miss = stub(&mut m, setic_sig, true, "night_runtime_set_prop_ic_miss");
        let binop_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![Type::I32],
        });
        // get_gname: (cx i32, top i32, atomId i32, forTypeof i32) -> i32.
        let getg2_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let get_gname = stub(&mut m, getg2_sig, true, "night_runtime_get_gname");
        let get_element = stub(&mut m, gete_sig, true, "night_runtime_get_element");
        let set_element = stub(&mut m, sete_sig, true, "night_runtime_set_element");
        let tonum_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let binop = stub(&mut m, binop_sig, true, "night_runtime_binop");
        let compare = stub(&mut m, binop_sig, true, "night_runtime_compare");
        let string = stub(&mut m, getg_sig, true, "night_runtime_string");
        let get_intrinsic = stub(&mut m, getg_sig, true, "night_runtime_get_intrinsic");
        // get_intrinsic_cell: (cx, top, atomId, cellAddr) -> i32.
        let gic_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let get_intrinsic_cell = stub(&mut m, gic_sig, true, "night_runtime_get_intrinsic_cell");
        let chars_eq_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let str_chars_eq = stub(&mut m, chars_eq_sig, true, "night_runtime_str_chars_eq");
        let tonumeric = stub(&mut m, tonum_sig, true, "night_runtime_tonumeric");
        let pos = stub(&mut m, tonum_sig, true, "night_runtime_pos");
        let neg = stub(&mut m, tonum_sig, true, "night_runtime_neg");
        // instanceof: (cx, top, l i64, r i64, cellAddr i32) -> ok.
        let iof_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let instanceof_ = stub(&mut m, iof_sig, true, "night_runtime_instanceof");
        // del_prop: (cx, top, val i64, atomId i32, strict i32) -> ok.
        let delp_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let del_prop = stub(&mut m, delp_sig, true, "night_runtime_del_prop");
        // arguments: (cx, top, sp i32, argc i32) -> ok.
        let args_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let arguments_ = stub(&mut m, args_sig, true, "night_runtime_arguments");
        // arguments_env: (cx, top, sp i32, argc i32, env i64) -> ok.
        let args_env_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let arguments_env = stub(&mut m, args_env_sig, true, "night_runtime_arguments_env");
        // in/has_own: (cx, top, id i64, val i64) -> ok (= gete_sig shape).
        let in_ = stub(&mut m, gete_sig, true, "night_runtime_in");
        let has_own = stub(&mut m, gete_sig, true, "night_runtime_has_own");
        let to_property_key = stub(&mut m, tonum_sig, true, "night_runtime_to_property_key");
        // mutate_proto: (cx, top, obj i64, proto i64) -> ok (= gete_sig shape).
        let mutate_proto = stub(&mut m, gete_sig, true, "night_runtime_mutate_proto");
        // init_home_object: (cx, top, fn i64, homeObj i64) -> ok (= gete_sig).
        let init_home_object = stub(&mut m, gete_sig, true, "night_runtime_init_home_object");
        // super_base / super_fun: (cx, top, callee i64) -> ok (= tonum_sig shape).
        let super_base = stub(&mut m, tonum_sig, true, "night_runtime_super_base");
        let super_fun = stub(&mut m, tonum_sig, true, "night_runtime_super_fun");
        // get_prop_super: (cx, top, recv i64, superBase i64, atomId i32) -> ok
        // (= iof_sig shape).
        let get_prop_super = stub(&mut m, iof_sig, true, "night_runtime_get_prop_super");
        // get_elem_super: (cx, top, recv i64, key i64, superBase i64) -> ok
        // (= sete_sig shape).
        let get_elem_super = stub(&mut m, sete_sig, true, "night_runtime_get_elem_super");
        // set_prop_super: (cx, top, recv i64, superBase i64, atomId i32, val i64,
        // strict i32) -> ok.
        let sps_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let set_prop_super = stub(&mut m, sps_sig, true, "night_runtime_set_prop_super");
        // set_elem_super: (cx, top, recv i64, key i64, superBase i64, val i64,
        // strict i32) -> ok.
        let ses_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let set_elem_super = stub(&mut m, ses_sig, true, "night_runtime_set_elem_super");
        // tostring: (cx, top, v i64) -> ok (= tonum_sig shape).
        let tostring = stub(&mut m, tonum_sig, true, "night_runtime_tostring");
        // pow: (cx, top, a i64, b i64) -> ok (= gete_sig shape).
        let pow = stub(&mut m, gete_sig, true, "night_runtime_pow");
        // check_obj_coercible / check_this: (cx, top, v i64) -> ok (= tonum_sig).
        let check_obj_coercible =
            stub(&mut m, tonum_sig, true, "night_runtime_check_obj_coercible");
        let check_class_heritage = stub(
            &mut m,
            tonum_sig,
            true,
            "night_runtime_check_class_heritage",
        );
        // create_generator: (cx, top, callee i64, env i64) -> ok (= gete_sig).
        let create_generator = stub(&mut m, gete_sig, true, "night_runtime_create_generator");
        // gen_suspend: (cx, gen i64, k i32, locals i32, nlocals i32, ops i32,
        // nops i32, env i64) -> i32. Leaf (no top).
        let gen_suspend_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I64,
            ],
            returns: vec![Type::I32],
        });
        let gen_suspend = stub(&mut m, gen_suspend_sig, true, "night_runtime_gen_suspend");
        // gen_restore: (cx, gen i64, locals i32, nlocals i32, env i32,
        // ops i32) -> i32. Leaf (no top).
        let gen_restore_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let gen_restore = stub(&mut m, gen_restore_sig, true, "night_runtime_gen_restore");
        // gen_check_resume: (cx, top, gen i64, val i64, kind i32,
        // rval_addr i32) -> ok.
        let gen_check_resume_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let gen_check_resume = stub(
            &mut m,
            gen_check_resume_sig,
            true,
            "night_runtime_gen_check_resume",
        );
        // gen_closing: (cx) -> i32. Leaf.
        let gen_closing_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32],
            returns: vec![Type::I32],
        });
        let gen_closing = stub(&mut m, gen_closing_sig, true, "night_runtime_gen_closing");
        // gen_final: (cx, top, gen i64) -> ok (= tonum_sig shape).
        let gen_final = stub(&mut m, tonum_sig, true, "night_runtime_gen_final");
        // async_await / async_resolve: (cx, top, gen i64, val i64) -> ok
        // (= gete_sig shape).
        let async_await = stub(&mut m, gete_sig, true, "night_runtime_async_await");
        let async_resolve = stub(&mut m, gete_sig, true, "night_runtime_async_resolve");
        // async_reject: (cx, top, gen i64, reason i64, stack i64) -> ok
        // (= sete_sig shape).
        let async_reject = stub(&mut m, sete_sig, true, "night_runtime_async_reject");
        // can_skip_await: (cx, top, val i64) -> ok (= tonum_sig shape).
        let can_skip_await = stub(&mut m, tonum_sig, true, "night_runtime_can_skip_await");
        // maybe_extract_await: (cx, top, val i64, canSkip i32) -> ok.
        let maybe_extract_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let maybe_extract_await = stub(
            &mut m,
            maybe_extract_sig,
            true,
            "night_runtime_maybe_extract_await",
        );
        let check_this = stub(&mut m, tonum_sig, true, "night_runtime_check_this");
        // check_is_obj: (cx, top, v i64, kind i32) -> ok.
        let check_is_obj_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let check_is_obj = stub(&mut m, check_is_obj_sig, true, "night_runtime_check_is_obj");
        // check_lexical: (cx, top, v i64, script i32, pc i32) -> ok (= delp_sig).
        let check_lexical = stub(&mut m, delp_sig, true, "night_runtime_check_lexical");
        // throw_set_const: (cx, top, script i32, pc i32) -> void.
        let tsc_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![],
        });
        let throw_set_const = stub(&mut m, tsc_sig, false, "night_runtime_throw_set_const");
        // push_lexical_env / push_class_body_env: (cx, top, env i64, script i32,
        // pc i32) -> ok (= delp_sig shape).
        let push_lexical_env = stub(&mut m, delp_sig, true, "night_runtime_push_lexical_env");
        let push_class_body_env = stub(&mut m, delp_sig, true, "night_runtime_push_class_body_env");
        // freshen_lexical_env / recreate_lexical_env: (cx, top, env i64) -> ok
        // (= tonum_sig shape).
        let freshen_lexical_env =
            stub(&mut m, tonum_sig, true, "night_runtime_freshen_lexical_env");
        let recreate_lexical_env = stub(
            &mut m,
            tonum_sig,
            true,
            "night_runtime_recreate_lexical_env",
        );
        // init_glexical / push_var_env: (cx, top, i64, script i32, pc i32) -> ok
        // (= delp_sig shape).
        let init_glexical = stub(&mut m, delp_sig, true, "night_runtime_init_glexical");
        let push_var_env = stub(&mut m, delp_sig, true, "night_runtime_push_var_env");
        // get_name: (cx, top, env i64, atomId i32, forTypeof i32) -> ok
        // (= delp_sig shape).
        let get_name = stub(&mut m, delp_sig, true, "night_runtime_get_name");
        // bind_name / get_bound_name / bind_unqualified_name / del_name:
        // (cx, top, env i64, atomId i32) -> ok (= getp_sig shape).
        let bind_name = stub(&mut m, getp_sig, true, "night_runtime_bind_name");
        let get_bound_name = stub(&mut m, getp_sig, true, "night_runtime_get_bound_name");
        let bind_unqualified_name = stub(
            &mut m,
            getp_sig,
            true,
            "night_runtime_bind_unqualified_name",
        );
        let del_name = stub(&mut m, getp_sig, true, "night_runtime_del_name");
        // bind_var: (cx, top, env i64) -> ok (= tonum_sig shape).
        let bind_var = stub(&mut m, tonum_sig, true, "night_runtime_bind_var");
        // enter_with: (cx, top, env i64, val i64, script i32, pc i32) -> ok.
        let enter_with_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let enter_with = stub(&mut m, enter_with_sig, true, "night_runtime_enter_with");
        // throw_msg: (cx, top, kind i32) -> void.
        let tmsg_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32],
            returns: vec![],
        });
        let throw_msg = stub(&mut m, tmsg_sig, false, "night_runtime_throw_msg");
        // builtin_object: (cx, top, kind i32) -> ok (= getg_sig shape).
        let builtin_object = stub(&mut m, getg_sig, true, "night_runtime_builtin_object");
        // builtin_object_cell: (cx, top, kind, cellAddr) -> ok (= gic_sig shape).
        let builtin_object_cell = stub(&mut m, gic_sig, true, "night_runtime_builtin_object_cell");
        // del_elem: (cx, top, val i64, key i64, strict i32) -> ok.
        let del_elem_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let del_elem = stub(&mut m, del_elem_sig, true, "night_runtime_del_elem");
        // global_this: (cx, top) -> ok.
        let gthis_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let global_this = stub(&mut m, gthis_sig, true, "night_runtime_global_this");
        // regexp: (cx, top, script i32, index i32) -> ok (= args_sig shape).
        let regexp = stub(&mut m, args_sig, true, "night_runtime_regexp");
        // init_prop_getset: (cx, top, obj i64, atomId i32, fn i64, kind i32) -> ok.
        let ipgs_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let init_prop_getset = stub(&mut m, ipgs_sig, true, "night_runtime_init_prop_getset");
        let to_bool_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let to_boolean = stub(&mut m, to_bool_sig, true, "night_runtime_to_boolean");
        // typeof: (cx i32, val i64) -> i64 (boxed string).
        let typeof_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![Type::I64],
        });
        let typeof_ = stub_i64(&mut m, typeof_sig, "night_runtime_typeof");
        // typeof_eq / constant_strict_eq: (cx i32, val i64, operand i32) -> i32.
        let typeof_eq_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64, Type::I32],
            returns: vec![Type::I32],
        });
        let typeof_eq = stub(&mut m, typeof_eq_sig, true, "night_runtime_typeof_eq");
        let constant_strict_eq = stub(
            &mut m,
            typeof_eq_sig,
            true,
            "night_runtime_constant_strict_eq",
        );
        let regexp_leaf_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64, Type::I64, Type::I32],
            returns: vec![Type::I64],
        });
        let regexp_leaf = stub_i64(&mut m, regexp_leaf_sig, "night_runtime_regexp_leaf");
        // bind_unqualified_gname: (cx i32, top i32, atomId i32) -> i32 (= getg_sig).
        let bind_unqualified_gname = stub(
            &mut m,
            getg_sig,
            true,
            "night_runtime_bind_unqualified_gname",
        );
        // set_name: (cx i32, top i32, env i64, atomId i32, val i64, strict i32) -> i32.
        let set_name_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let set_name = stub(&mut m, set_name_sig, true, "night_runtime_set_name");
        let new_obj_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let new_object = stub(&mut m, new_obj_sig, true, "night_runtime_new_object");
        let new_arr_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let new_array = stub(&mut m, new_arr_sig, true, "night_runtime_new_array");
        let init_prop_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let init_prop = stub(&mut m, init_prop_sig, true, "night_runtime_init_prop");
        let init_elem_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let init_elem = stub(&mut m, init_elem_sig, true, "night_runtime_init_elem");
        // init_elem_getset: (cx, top, obj i64, key i64, fn i64, kind i32) -> ok.
        let init_elem_getset_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let init_elem_getset = stub(
            &mut m,
            init_elem_getset_sig,
            true,
            "night_runtime_init_elem_getset",
        );
        // check_private_field: (cx, top, obj i64, key i64, cond i32, kind i32) -> ok.
        let cpf_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let check_private_field = stub(&mut m, cpf_sig, true, "night_runtime_check_private_field");
        // new_private_name: (cx, top, atomId i32) -> ok (= new_obj_sig shape).
        let new_private_name = stub(&mut m, new_obj_sig, true, "night_runtime_new_private_name");
        // env_setup: (cx i32, top i32, sp i32, script i32) -> i32.
        let env_setup_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let env_setup = stub(&mut m, env_setup_sig, true, "night_runtime_env_setup");
        // global_decl_instantiation: (cx i32, top i32, script i32, idx i32) -> i32.
        let global_decl_instantiation = stub(
            &mut m,
            env_setup_sig,
            true,
            "night_runtime_global_decl_instantiation",
        );
        // object: (cx i32, script i32, idx i32) -> i64.
        let object_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I64],
        });
        let object = stub_i64(&mut m, object_sig, "night_runtime_object");
        let get_aliased_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64, Type::I32, Type::I32],
            returns: vec![Type::I64],
        });
        let get_aliased = stub_i64(&mut m, get_aliased_sig, "night_runtime_get_aliased");
        let set_aliased_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64, Type::I32, Type::I32, Type::I64],
            returns: vec![],
        });
        let set_aliased = stub(&mut m, set_aliased_sig, false, "night_runtime_set_aliased");
        let lambda_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let lambda = stub(&mut m, lambda_sig, true, "night_runtime_lambda");
        let exception_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let exception = stub(&mut m, exception_sig, true, "night_runtime_exception");
        let throw_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64],
            returns: vec![],
        });
        let throw = stub(&mut m, throw_sig, false, "night_runtime_throw");
        let tws_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![],
        });
        let throw_with_stack = stub(&mut m, tws_sig, false, "night_runtime_throw_with_stack");
        let gef_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let get_exception_for_finally = stub(
            &mut m,
            gef_sig,
            true,
            "night_runtime_get_exception_for_finally",
        );
        // night_runtime_post_write_barrier(ownerBits: i64, slot: i32, valBits: i64) -> void
        let pwb_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32, Type::I64],
            returns: vec![],
        });
        let post_write_barrier = stub(&mut m, pwb_sig, false, "night_runtime_post_write_barrier");
        // night_runtime_post_write_barrier_elem(ownerBits: i64, index: i32, valBits: i64) -> void
        let pwbe_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32, Type::I64],
            returns: vec![],
        });
        let post_write_barrier_elem = stub(
            &mut m,
            pwbe_sig,
            false,
            "night_runtime_post_write_barrier_elem",
        );
        // night_runtime_pre_write_barrier(valBits: i64) -> void
        let prewb_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64],
            returns: vec![],
        });
        let pre_write_barrier = stub(&mut m, prewb_sig, false, "night_runtime_pre_write_barrier");
        // resolve_global_slot: (cx i32, bindingId i32) -> i32.
        let rgs_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let resolve_global_slot_guarded = stub(
            &mut m,
            rgs_sig,
            true,
            "night_runtime_resolve_global_slot_guarded",
        );
        let bw_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32],
            returns: vec![],
        });
        let binding_written = stub(&mut m, bw_sig, false, "night_runtime_binding_written");
        // create_this: (cx i32, top i32, calleeBits i64, newTargetBits i64,
        // nSlots i32, cellAddr i32, stampWord i32) -> i32.
        let create_this_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let create_this = stub(&mut m, create_this_sig, true, "night_runtime_create_this");
        // rest: (cx, top, sp i32, argc i32, nformal i32) -> ok.
        let rest = stub(&mut m, rest_sig, true, "night_runtime_rest");
        // implicit_this / check_this_reinit / obj_with_proto: (cx, top, v i64) ->
        // ok (= tonum_sig shape).
        let implicit_this = stub(&mut m, tonum_sig, true, "night_runtime_implicit_this");
        let check_this_reinit = stub(&mut m, tonum_sig, true, "night_runtime_check_this_reinit");
        let obj_with_proto = stub(&mut m, tonum_sig, true, "night_runtime_obj_with_proto");
        // check_return: (cx, top, thisv i64, rval i64) -> ok (= gete_sig shape).
        let check_return = stub(&mut m, gete_sig, true, "night_runtime_check_return");
        // set_fun_name: (cx, top, fun i64, name i64, prefixKind i32) -> ok
        // (= iof_sig shape).
        let set_fun_name = stub(&mut m, iof_sig, true, "night_runtime_set_fun_name");
        // Baseline-tier helpers, with their real signatures (the module
        // must validate the calls baseline bodies make).
        let sig = |m: &mut Module, params: &[Type], ret: Type| {
            m.signatures.push(SignatureData {
                params: params.to_vec(),
                returns: vec![ret],
            })
        };
        use Type::{I32 as W, I64 as J};
        let s = sig(&mut m, &[W, W, W, W], W);
        let bigint = stub(&mut m, s, true, "night_runtime_bigint");
        let s = sig(&mut m, &[W, W, J], W);
        let non_syntactic_global_this =
            stub(&mut m, s, true, "night_runtime_non_syntactic_global_this");
        let take_dispose_capability =
            stub(&mut m, s, true, "night_runtime_take_dispose_capability");
        let s = sig(&mut m, &[W, W, W, W, J], W);
        let set_intrinsic = stub(&mut m, s, true, "night_runtime_set_intrinsic");
        let s = sig(&mut m, &[W, J, W], J);
        let env_callee = stub_i64(&mut m, s, "night_runtime_env_callee");
        let s = sig(&mut m, &[W, W, W, W, J, W, W], W);
        let eval = stub(&mut m, s, true, "night_runtime_eval");
        let s = sig(&mut m, &[W, W, J, J, J, J, W, W], W);
        let spread_eval = stub(&mut m, s, true, "night_runtime_spread_eval");
        let s = sig(&mut m, &[W, W, W, J, J], W);
        let dynamic_import = stub(&mut m, s, true, "night_runtime_dynamic_import");
        let s = sig(&mut m, &[W, W, W], W);
        let import_meta = stub(&mut m, s, true, "night_runtime_import_meta");
        let s = sig(&mut m, &[W, W, J, W, W], W);
        let get_import = stub(&mut m, s, true, "night_runtime_get_import");
        let s = sig(&mut m, &[W, W, J, J, J, J, W], W);
        let add_disposable = stub(&mut m, s, true, "night_runtime_add_disposable");
        let s = sig(&mut m, &[W, W, J, J], W);
        let create_suppressed_error =
            stub(&mut m, s, true, "night_runtime_create_suppressed_error");
        let s = sig(&mut m, &[W, W, J, J, J], W);
        let resume = stub(&mut m, s, true, "night_runtime_resume");
        // fun_with_proto: (cx, top, env i64, proto i64, script i32, funcIndex i32)
        // -> ok.
        let fwp_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let fun_with_proto = stub(&mut m, fwp_sig, true, "night_runtime_fun_with_proto");
        // no_extra_indexed: (obj i32) -> i32 (leaf); gen_is_closing: (cx) -> i32.
        let nei_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32],
            returns: vec![Type::I32],
        });
        let gen_is_closing = stub(&mut m, nei_sig, true, "night_runtime_gen_is_closing");
        let mir_stress = stub(&mut m, nei_sig, true, "night_runtime_mir_stress");
        // slots_covered: (obj i32, n i32) -> i32 (leaf).
        let sc_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let slots_covered = stub(&mut m, sc_sig, true, "night_runtime_slots_covered");
        let cs_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32, Type::I32, Type::I32],
            returns: vec![],
        });
        let ctor_stamp = stub(&mut m, cs_sig, false, "night_runtime_ctor_stamp");
        let crs_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![],
        });
        let ctor_restamp = stub(&mut m, crs_sig, false, "night_runtime_ctor_restamp");
        let initf_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let init_field = stub(&mut m, initf_sig, true, "night_runtime_init_field");
        let grow_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let elem_grow = stub(&mut m, grow_sig, true, "night_runtime_elem_grow");
        let gpp_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64, Type::I32, Type::I32],
            returns: vec![Type::I64],
        });
        let get_prop_pure = stub_i64(&mut m, gpp_sig, "night_runtime_get_prop_pure");
        let spp_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let set_prop_pure = stub(&mut m, spp_sig, true, "night_runtime_set_prop_pure");
        let tpp_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let to_primitive_pure = stub(&mut m, tpp_sig, true, "night_runtime_to_primitive_pure");
        let gep_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![Type::I32],
        });
        let get_elem_pure = stub(&mut m, gep_sig, true, "night_runtime_get_elem_pure");
        let sep_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64, Type::I64],
            returns: vec![Type::I32],
        });
        let set_elem_pure = stub(&mut m, sep_sig, true, "night_runtime_set_elem_pure");
        let nt_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let new_this = stub(&mut m, nt_sig, true, "night_runtime_new_this");
        let nti_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let new_this_init = stub(&mut m, nti_sig, true, "night_runtime_new_this_init");
        let ma_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32, Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let method_arm = stub(&mut m, ma_sig, true, "night_runtime_method_arm");
        // math_unary: (kind i32, x f64) -> f64; math_pow: (x f64, y f64) -> f64.
        let mu_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::F64],
            returns: vec![Type::F64],
        });
        let math_unary = stub_f64(&mut m, mu_sig, "night_runtime_math_unary");
        let mp_sig = m.signatures.push(SignatureData {
            params: vec![Type::F64, Type::F64],
            returns: vec![Type::F64],
        });
        let math_pow = stub_f64(&mut m, mp_sig, "night_runtime_math_pow");
        let fmod = stub_f64(&mut m, mp_sig, "night_runtime_fmod");
        // box_nonstrict_this: (cx, top, this i64) -> i32.
        let bnt_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let box_nonstrict_this = stub(&mut m, bnt_sig, true, "night_runtime_box_nonstrict_this");
        // get_mapped_arg: (argsobj i64, i i32) -> i64.
        let gma_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32],
            returns: vec![Type::I64],
        });
        let get_mapped_arg = stub_i64(&mut m, gma_sig, "night_runtime_get_mapped_arg");
        // set_mapped_arg: (argsobj i64, i i32, val i64) -> ().
        let sma_sig = m.signatures.push(SignatureData {
            params: vec![Type::I64, Type::I32, Type::I64],
            returns: vec![],
        });
        let set_mapped_arg = stub(&mut m, sma_sig, false, "night_runtime_set_mapped_arg");
        // iter: (cx, top, val i64) -> i32; more_iter: (cx, iter i64) -> i64;
        // end_iter: (cx, iter i64) -> ().
        let iter_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let iter_ = stub(&mut m, iter_sig, true, "night_runtime_iter");
        let mi_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![Type::I64],
        });
        let more_iter = stub_i64(&mut m, mi_sig, "night_runtime_more_iter");
        let ei_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![],
        });
        let end_iter = stub(&mut m, ei_sig, false, "night_runtime_end_iter");
        let pwc_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![],
        });
        let post_whole_cell = stub(&mut m, pwc_sig, false, "night_runtime_post_whole_cell");
        // close_iter_for_exception: (cx, top, done i64, iter i64) -> ().
        let cife_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32, Type::I64, Type::I64],
            returns: vec![],
        });
        let close_iter_for_exception = stub(
            &mut m,
            cife_sig,
            false,
            "night_runtime_close_iter_for_exception",
        );
        // symbol: (cx i32, code i32) -> i64.
        let symbol_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I64],
        });
        let symbol = stub_i64(&mut m, symbol_sig, "night_runtime_symbol");
        // optimize_get_iterator: (cx i32, v i64) -> i32.
        let ogi_sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I64],
            returns: vec![Type::I32],
        });
        let optimize_get_iterator =
            stub(&mut m, ogi_sig, true, "night_runtime_optimize_get_iterator");
        // close_iter: (cx, top, iter i64, kind i32) -> ok (= check_is_obj shape).
        let close_iter = stub(&mut m, check_is_obj_sig, true, "night_runtime_close_iter");
        // to_async_iter: (cx, top, iter i64, next i64) -> ok (= gete_sig shape).
        let to_async_iter = stub(&mut m, gete_sig, true, "night_runtime_to_async_iter");
        // spread_call: (cx, top, callee i64, this i64, arr i64, newTarget i64,
        // constructing i32, callerSp i32) -> ok.
        let spread_sig = m.signatures.push(SignatureData {
            params: vec![
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32,
                Type::I32,
            ],
            returns: vec![Type::I32],
        });
        let spread_call = stub(&mut m, spread_sig, true, "night_runtime_spread_call");
        // optimize_spread_call: (cx, top, v i64) -> ok (= tonum_sig shape).
        let optimize_spread_call = stub(
            &mut m,
            tonum_sig,
            true,
            "night_runtime_optimize_spread_call",
        );
        let (ta_get_poly, ta_set_poly) = build_ta_poly_helpers(&mut m, mem, CELLS + 8 * BC_COUNT);
        let ic_get_poly = build_ic_get_helper(
            &mut m,
            mem,
            CELLS + 8 * BC_COUNT,
            CELLS + 8 * BC_COUNT + 40 + 16,
        );
        let ic_set_cold = crate::wasm::build_ic_set_cold_helper(
            &mut m,
            mem,
            CELLS + 8 * BC_COUNT + MEGA_GET_SIZE * MEGA_GET_ENTRY_BYTES,
        );
        let call_classify =
            crate::wasm::build_call_classify_helper(&mut m, mem, CELLS + 8 * BC_COUNT);
        let elem_append_check =
            crate::wasm::build_elem_append_helper(&mut m, mem, CELLS + 8 * BC_COUNT, false);
        let (elem_mega_get, elem_mega_set_probe) = crate::wasm::build_elem_mega_helpers(
            &mut m,
            mem,
            CELLS + 8 * BC_COUNT,
            CELLS + 8 * BC_COUNT + MEGA_GET_SIZE * MEGA_GET_ENTRY_BYTES,
        );
        (
            m,
            Helpers {
                mem,
                census: None,
                ta_get_poly,
                ta_set_poly,
                ic_get_poly,
                ic_set_cold,
                elem_mega_get,
                elem_mega_set_probe,
                call_classify,
                elem_append_check,
                night_abi_sig,
                indirect_table,
                direct_call_stub,
                night_abi_sig2,
                regex_matcher_sig,
                direct_call_stub2,
                add,
                concat,
                call,
                call_iter,
                native_dispatch,
                apply_fwd,
                construct,
                set_property,
                get_prop_ic_miss,
                set_prop_ic_miss,
                get_gname,
                get_element,
                set_element,
                binop,
                compare,
                string,
                get_intrinsic,
                get_intrinsic_cell,
                str_chars_eq,
                tonumeric,
                pos,
                neg,
                instanceof_,
                del_prop,
                arguments_,
                arguments_env,
                box_nonstrict_this,
                get_mapped_arg,
                set_mapped_arg,
                iter_,
                more_iter,
                end_iter,
                post_whole_cell,
                close_iter_for_exception,
                symbol,
                optimize_get_iterator,
                close_iter,
                to_async_iter,
                spread_call,
                optimize_spread_call,
                in_,
                has_own,
                to_property_key,
                mutate_proto,
                init_home_object,
                super_base,
                super_fun,
                get_prop_super,
                get_elem_super,
                set_prop_super,
                set_elem_super,
                tostring,
                pow,
                check_obj_coercible,
                check_class_heritage,
                create_generator,
                gen_suspend,
                gen_restore,
                gen_check_resume,
                gen_closing,
                gen_final,
                async_await,
                async_resolve,
                async_reject,
                can_skip_await,
                maybe_extract_await,
                check_is_obj,
                check_this,
                check_lexical,
                throw_set_const,
                push_lexical_env,
                push_class_body_env,
                freshen_lexical_env,
                recreate_lexical_env,
                init_glexical,
                get_name,
                bind_name,
                get_bound_name,
                bind_unqualified_name,
                bind_var,
                del_name,
                push_var_env,
                enter_with,
                throw_msg,
                builtin_object,
                builtin_object_cell,
                del_elem,
                global_this,
                regexp,
                init_prop_getset,
                to_boolean,
                typeof_,
                typeof_eq,
                regexp_leaf,
                constant_strict_eq,
                bind_unqualified_gname,
                set_name,
                new_object,
                new_array,
                init_prop,
                init_elem,
                init_elem_getset,
                check_private_field,
                new_private_name,
                env_setup,
                get_aliased,
                set_aliased,
                lambda,
                exception,
                throw,
                throw_with_stack,
                get_exception_for_finally,
                global_decl_instantiation,
                object,
                post_write_barrier,
                post_write_barrier_elem,
                pre_write_barrier,
                resolve_global_slot_guarded,
                binding_written,
                global_slots_base: 0,
                prop_ic_base: 0,
                prop_ic_gen_base: 0,
                this_cells_base: 0,
                this_slots_base: 0,
                mega_get_base: 0,
                mega_set_base: 0,
                append_cache_base: 0,
                accessor_cache_base: 0,
                fn_class_slot: 8,
                static_strings_slot: 16,
                atom_table_slot: 20,
                nursery_pos_slot: 24,
                nursery_end_slot: 28,
                str_ccat_cell: 32,
                str_cat_cell: 40,
                str_fcc_cell: 48,
                str_fuse_addr_slot: 56,
                dda_fuse_addr_slot: 57,
                array_class_slot: 60,
                args_class_base: CELLS + 8 * BC_COUNT + 40,
                strlit_slot: CELLS + 8 * BC_COUNT + 40 + 16,
                builtin_cells_base: CELLS,
                math_natives_base: 4096,
                ta_class_base: CELLS + 8 * BC_COUNT,
                math_unary,
                math_pow,
                fmod,
                global_vals_base: 0,
                create_this,
                rest,
                implicit_this,
                check_this_reinit,
                check_return,
                obj_with_proto,
                fun_with_proto,
                set_fun_name,
                bigint,
                non_syntactic_global_this,
                set_intrinsic,
                env_callee,
                eval,
                spread_eval,
                dynamic_import,
                import_meta,
                get_import,
                add_disposable,
                take_dispose_capability,
                create_suppressed_error,
                resume,
                gen_is_closing,
                mir_stress,
                slots_covered,
                ctor_stamp,
                ctor_restamp,
                init_field,
                elem_grow,
                get_prop_pure,
                set_prop_pure,
                to_primitive_pure,
                get_elem_pure,
                set_elem_pure,
                new_this,
                new_this_init,
                method_arm,
            },
        )
    }

    fn script(bytecode: Vec<u8>, nargs: u16) -> Script {
        Script {
            bytecode,
            addr: 0,
            gcthings: Vec::new(),
            resume_offsets: Vec::new(),
            try_notes: Vec::new(),
            scope_notes: Vec::new(),
            body_scope: None,
            nargs,
            is_generator_or_async: false,
            is_class_ctor: false,
            strict: true,
            has_mapped_args: false,
            pos: None,
        }
    }

    /// `function leaf(x) { return x + 1; }` with x proven Int32. Asserts
    /// it compiles and the emitted module validates (which checks the
    /// box/unbox Wasm types end to end).
    #[test]
    fn leaf_add_one_compiles_and_validates() {
        // GetArg 0; One; Add; Return
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::One),
            op_byte(JSOp::Add),
            op_byte(JSOp::Return),
        ];
        let s = script(code, 1);
        // def_types: arg0 (pc 0) Int32, Add result (pc 4) Int32.
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());

        let outcome = translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            7,
            &s,
            &Options::default(),
        )
        .expect("translate");
        let (sig, body) = match outcome {
            Outcome::Compiled { sig, body, .. } => (sig, body),
            Outcome::Skipped(op) => panic!("unexpectedly skipped on {op:?}"),
        };
        m.funcs
            .push(waffle::FuncDecl::Body(sig, "leaf".to_string(), body));

        let bytes = m.to_wasm_bytes().expect("serialize");
        if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
            let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
        }
        waffle::wasmparser::validate(&bytes).expect("emitted module validates");
    }

    /// Translate `s` with an empty analysis.
    fn translate_plain(s: &Script) -> Outcome {
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        let outcome = translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            0,
            s,
            &Options::default(),
        )
        .expect("translate");
        if let Outcome::Compiled { sig, body, .. } = &outcome {
            m.funcs
                .push(waffle::FuncDecl::Body(*sig, "f".to_string(), body.clone()));
            let bytes = m.to_wasm_bytes().expect("serialize");
            waffle::wasmparser::validate(&bytes).expect("emitted module validates");
        }
        outcome
    }

    /// A resumed generator finds exactly the values its suspending op
    /// defines pushed at the landing (147: value, generator, resume kind;
    /// 159: value, resume kind): the resume protocol the lowerings stage
    /// and the engine's table agree.
    #[test]
    fn resume_pushes_what_the_suspend_ops_define() {
        for op in [JSOp::InitialYield, JSOp::Yield, JSOp::Await] {
            assert_eq!(op.ndefs(), RESUME_VALUES, "{op:?}");
        }
    }

    /// `function* g() {}`: the generator prologue, its initial yield and
    /// what follows a resume compile and validate.
    #[test]
    fn generator_initial_yield_compiles_and_validates() {
        // Generator; Dup; InitialYield 0; AfterYield 0
        let mut code = vec![
            op_byte(JSOp::Generator),
            op_byte(JSOp::Dup),
            op_byte(JSOp::InitialYield),
            0,
            0,
            0,
            op_byte(JSOp::AfterYield),
            0,
            0,
            0,
            0,
        ];
        // 147: [gen, rval, gen, kind] -> CheckResumeKind -> [gen, rval].
        #[cfg(feature = "ff147")]
        code.push(op_byte(JSOp::CheckResumeKind));
        // 159: [gen, rval, kind]; the bytecode itself tests the kind.
        #[cfg(feature = "ff159")]
        code.push(op_byte(JSOp::Pop));
        // Pop; FinalYieldRval
        code.extend([op_byte(JSOp::Pop), op_byte(JSOp::FinalYieldRval)]);
        let mut s = script(code, 0);
        s.is_generator_or_async = true;
        s.resume_offsets = vec![Pc::new(6)];
        match translate_plain(&s) {
            Outcome::Compiled { .. } => {}
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// `function* g() {}` as the 159 emitter writes it: after the initial
    /// yield the bytecode itself tests the resume kind
    /// (`emitCheckYieldResumeKind`): Next goes on, Throw throws the sent
    /// value, Return stores it as the frame's rval and returns.
    #[cfg(feature = "ff159")]
    fn ff159_initial_yield_script() -> Script {
        let jump = |op: JSOp, off: i32| {
            let mut v = vec![op_byte(op)];
            v.extend(off.to_le_bytes());
            v
        };
        let mut code = vec![];
        code.push(op_byte(JSOp::Generator)); // 0: [gen]
        code.push(op_byte(JSOp::Dup)); // 1: [gen gen]
        code.extend([op_byte(JSOp::InitialYield), 0, 0, 0]); // 2: [gen rval kind]
        code.extend(jump(JSOp::AfterYield, 0)); // 6
        code.push(op_byte(JSOp::Dup)); // 11: [gen rval kind kind]
        code.extend(jump(JSOp::JumpIfFalse, 33 - 12)); // 12: Next -> 33
        code.extend([op_byte(JSOp::ResumeKind), 1]); // 17: [gen rval kind Throw]
        code.push(op_byte(JSOp::StrictEq)); // 19: [gen rval isThrow]
        code.extend(jump(JSOp::JumpIfFalse, 26 - 20)); // 20: Return -> 26
        code.push(op_byte(JSOp::Throw)); // 25: throw rval
        code.extend(jump(JSOp::JumpTarget, 0)); // 26: [gen rval]
        code.push(op_byte(JSOp::SetRval)); // 31: [gen]
        code.push(op_byte(JSOp::FinalYieldRval)); // 32
        code.extend(jump(JSOp::JumpTarget, 0)); // 33: [gen rval kind]
        code.extend([op_byte(JSOp::Pop), op_byte(JSOp::Pop)]); // 38: [gen]
        code.push(op_byte(JSOp::FinalYieldRval)); // 40
        let mut s = script(code, 0);
        s.is_generator_or_async = true;
        s.resume_offsets = vec![Pc::new(6)];
        s
    }

    /// Where a generator resume dispatch in `body` stores the sent value
    /// and the resume kind it reads from `EnterNightResume`'s descriptor
    /// ([index i32, kind i32, gen, arg]): the frame offsets of the stores
    /// of `i64.load offset=16 D` (the value) and of the boxed
    /// `i32.load offset=4 D` (the kind), for each descriptor address `D`.
    #[cfg(feature = "ff159")]
    fn resume_value_stores(body: &waffle::FunctionBody) -> Vec<(u32, u32)> {
        use waffle::ValueDef;
        let def = |v: Value| body.values[body.resolve_alias(v)].clone();
        let load_of = |v: Value, want_i64: bool, off: u32| match def(v) {
            ValueDef::Operator(Operator::I64Load { memory }, args, _)
                if want_i64 && memory.offset == off =>
            {
                Some(body.resolve_alias(body.arg_pool[args][0]))
            }
            ValueDef::Operator(Operator::I32Load { memory }, args, _)
                if !want_i64 && memory.offset == off =>
            {
                Some(body.resolve_alias(body.arg_pool[args][0]))
            }
            _ => None,
        };
        // The descriptor address a boxed int32 of `i32.load offset=4 D` is of.
        let kind_desc = |v: Value| {
            let ValueDef::Operator(Operator::I64Or, args, _) = def(v) else {
                return None;
            };
            body.arg_pool[args].iter().find_map(|&x| match def(x) {
                ValueDef::Operator(Operator::I64ExtendI32U, a, _) => {
                    load_of(body.arg_pool[a][0], false, 4)
                }
                _ => None,
            })
        };
        let (mut args, mut kinds) = (vec![], vec![]);
        for (_, bd) in body.blocks.entries() {
            for &v in &bd.insts {
                let ValueDef::Operator(Operator::I64Store { memory }, a, _) = def(v) else {
                    continue;
                };
                let stored = body.arg_pool[a][1];
                if let Some(d) = load_of(stored, true, 16) {
                    args.push((d, memory.offset));
                }
                if let Some(d) = kind_desc(stored) {
                    kinds.push((d, memory.offset));
                }
            }
        }
        let mut out: Vec<(u32, u32)> = args
            .iter()
            .flat_map(|&(d, ao)| {
                kinds
                    .iter()
                    .filter(move |k| k.0 == d)
                    .map(move |k| (ao, k.1))
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// A resumed initial yield's landing gets the sent value in the slot
    /// above the saved generator and the resume kind above it (159:
    /// `[gen] -> [gen, rval, kind]`), in baseline's resume dispatch and in
    /// MIR's lowered one.
    #[cfg(feature = "ff159")]
    #[test]
    fn ff159_resume_values_land_in_order() {
        use crate::wasm::baseline::layout::FrameLayout;
        let s = ff159_initial_yield_script();
        let l = FrameLayout::of(&s);
        let expected = vec![(l.operand(1), l.operand(2))];
        // Baseline.
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        let body = match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            0,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Compiled { body, .. } => body,
            Outcome::Skipped(r) => panic!("skipped: {r}"),
        };
        assert_eq!(resume_value_stores(&body), expected, "baseline");
        // MIR.
        let opts = Options::default();
        let ctx = empty_ctx(helpers, &source, &opts);
        let names = Names::default();
        let (mm, f) = super::super::mir::build::build(&ctx, &names, ScriptId::new(0), &s, false)
            .expect("MIR build");
        let mut atoms = AtomTable::new(Names::default());
        let lowered = crate::wasm::mir::lower::lower(
            &mut m,
            helpers,
            &mm,
            &mut atoms,
            &f,
            l,
            crate::wasm::mir::lower::LowerOpts {
                is_gen: true,
                ..Default::default()
            },
            Default::default(),
            Default::default(),
            Default::default(),
        )
        .expect("lower");
        assert_eq!(resume_value_stores(&lowered.body), expected, "MIR");
    }

    /// The 159 sequence compiles in baseline, whose stack layout puts the
    /// landing at the yield's depth plus the two values it defines.
    #[cfg(feature = "ff159")]
    #[test]
    fn ff159_resume_kind_check_compiles() {
        let s = ff159_initial_yield_script();
        let depths = super::super::baseline::layout::StackDepths::compute(&s).expect("depths");
        assert_eq!(depths.at(Pc::new(6)), Some(1 + RESUME_VALUES));
        match translate_plain(&s) {
            Outcome::Compiled { .. } => {}
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// MIR builds the 159 sequence: its resume root takes exactly the
    /// values the resumed `InitialYield` defines ([sent value, resume
    /// kind]) above the saved generator, and the kind test, the throw and
    /// the return path consume them; a resume protocol pushing 147's three
    /// values is refused at the root ("resume landing ... at depth").
    #[cfg(feature = "ff159")]
    #[test]
    fn ff159_resume_kind_check_builds_in_mir() {
        let s = ff159_initial_yield_script();
        let (_m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        let ctx = empty_ctx(helpers, &source, &opts);
        let names = Names::default();
        if let Err(e) = super::super::mir::build::build(&ctx, &names, ScriptId::new(0), &s, false) {
            assert!(!e.contains("resume landing"), "{e}");
            panic!("MIR declined the 159 sequence: {e}");
        }
    }

    /// `import(x)`: 159's DynamicImport carries an import phase operand
    /// (`ImportPhase::Evaluation` is 1); an evaluation-phase import
    /// compiles, consuming the operand.
    #[test]
    fn dynamic_import_compiles_and_validates() {
        // GetArg 0; Undefined; DynamicImport [phase]; Return
        let mut code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::Undefined),
            op_byte(JSOp::DynamicImport),
        ];
        #[cfg(feature = "ff159")]
        code.push(1);
        code.push(op_byte(JSOp::Return));
        match translate_plain(&script(code, 1)) {
            Outcome::Compiled { .. } => {}
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// `import.source(x)` / `import.defer(x)` (phases 0 and 2): the
    /// runtime implements only the evaluation phase, so the script is
    /// interpreted.
    #[cfg(feature = "ff159")]
    #[test]
    fn dynamic_import_of_another_phase_is_skipped() {
        for phase in [0, 2] {
            let code = vec![
                op_byte(JSOp::GetArg),
                0,
                0,
                op_byte(JSOp::Undefined),
                op_byte(JSOp::DynamicImport),
                phase,
                op_byte(JSOp::Return),
            ];
            match translate_plain(&script(code, 1)) {
                Outcome::Skipped(reason) => {
                    assert!(
                        reason.contains(crate::wasm::baseline::UNSUPPORTED_OP),
                        "{reason}"
                    )
                }
                Outcome::Compiled { .. } => panic!("phase {phase} should not compile"),
            }
        }
    }

    /// MIR declines a non-evaluation import phase itself (an inlined
    /// callee's import is never seen by its own baseline body), and builds
    /// an evaluation-phase one.
    #[cfg(feature = "ff159")]
    #[test]
    fn mir_declines_other_import_phases() {
        let (_m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        let ctx = empty_ctx(helpers, &source, &opts);
        let names = Names::default();
        for phase in [0u8, 1, 2] {
            let code = vec![
                op_byte(JSOp::GetArg),
                0,
                0,
                op_byte(JSOp::Undefined),
                op_byte(JSOp::DynamicImport),
                phase,
                op_byte(JSOp::Return),
            ];
            let s = script(code, 1);
            let built = super::super::mir::build::build(&ctx, &names, ScriptId::new(0), &s, false);
            match (phase, built) {
                (IMPORT_PHASE_EVALUATION, Ok(_)) => {}
                (IMPORT_PHASE_EVALUATION, Err(e)) => panic!("phase 1 declined: {e}"),
                (_, Err(e)) => assert!(e.contains("DynamicImport phase"), "{e}"),
                (_, Ok(_)) => panic!("phase {phase} built"),
            }
        }
    }

    /// The table this build targets is the one generated from the engine
    /// it names, with that engine's semantics version.
    #[test]
    fn opcode_table_is_the_selected_engine_version() {
        #[cfg(feature = "ff147")]
        let expected = ("ff147", 1);
        #[cfg(all(feature = "ff159", not(feature = "ff160")))]
        let expected = ("ff159", 2);
        #[cfg(all(feature = "ff160", not(feature = "ff161")))]
        let expected = ("ff160", 2);
        #[cfg(feature = "ff161")]
        let expected = ("ff161", 3);
        assert_eq!(
            (
                crate::opcodes::ENGINE_VERSION,
                crate::opcodes::JSOP_SEMANTICS_VERSION
            ),
            expected
        );
    }

    /// The engine's nunbox32 value types (js/public/Value.h `JSValueType`,
    /// tag = `JSVAL_TAG_CLEAR | type`), as the patched engine of each
    /// version defines them, with whether each is a GC thing. Written out
    /// independently of the compiler's constants.
    fn reference_value_types() -> [(&'static str, u32, bool); 10] {
        #[cfg(feature = "ff147")]
        let types = [
            ("INT32", 0x01, false),
            ("BOOLEAN", 0x02, false),
            ("UNDEFINED", 0x03, false),
            ("NULL", 0x04, false),
            ("MAGIC", 0x05, false),
            ("STRING", 0x06, true),
            ("SYMBOL", 0x07, true),
            ("PRIVATE_GCTHING", 0x08, true),
            ("BIGINT", 0x09, true),
            ("OBJECT", 0x0c, true),
        ];
        #[cfg(all(feature = "ff159", not(feature = "ff160")))]
        let types = [
            ("INT32", 0x01, false),
            ("BOOLEAN", 0x02, false),
            ("UNDEFINED", 0x03, false),
            ("NULL", 0x04, false),
            ("MAGIC", 0x05, false),
            ("PRIVATE_GCTHING", 0x07, true),
            ("SYMBOL", 0x08, true),
            ("BIGINT", 0x09, true),
            ("OBJECT", 0x0c, true),
            ("STRING", 0x0e, true),
        ];
        // 160 (js/public/Value.h): every non-GC, non-double type has an even
        // code; the odd codes below the GC things are unused.
        #[cfg(feature = "ff160")]
        let types = [
            ("INT32", 0x02, false),
            ("NULL", 0x04, false),
            ("UNDEFINED", 0x06, false),
            ("BOOLEAN", 0x08, false),
            ("MAGIC", 0x0a, false),
            ("PRIVATE_GCTHING", 0x0b, true),
            ("OBJECT", 0x0c, true),
            ("BIGINT", 0x0d, true),
            ("STRING", 0x0e, true),
            ("SYMBOL", 0x0f, true),
        ];
        types.map(|(name, ty, gc)| (name, 0xFFFF_FF80 | ty, gc))
    }

    /// The resume sentinel staged as a generator frame's `this` must be a
    /// magic nothing else can put there: not one `this` legitimately holds
    /// (`JS_UNINITIALIZED_LEXICAL` in a derived constructor,
    /// `JS_IS_CONSTRUCTING` for `new`) and not `JS_GENERIC_MAGIC`, which
    /// the runtime returns as a failure value. 159 has no
    /// `JS_GENERATOR_CLOSING`; `JS_ION_BAILOUT` is created only by Ion,
    /// which the wasm32 engine does not have.
    #[cfg(feature = "ff159")]
    #[test]
    fn resume_sentinel_is_a_magic_no_value_carries() {
        // 159's JSWhyMagic, in order (js/public/Value.h).
        let why = [
            "UNINITIALIZED_LEXICAL",
            "ELEMENTS_HOLE",
            "NO_ITER_VALUE",
            "ARG_POISON",
            "SERIALIZE_NO_NODE",
            "IS_CONSTRUCTING",
            "HASH_KEY_EMPTY",
            "ION_ERROR",
            "ION_BAILOUT",
            "OPTIMIZED_OUT",
            "MISSING_ARGUMENTS",
            "INTERRUPT_REGEXP",
            "GENERIC_MAGIC",
        ];
        assert_eq!(why[MAGIC_RESUME_THIS as usize], "ION_BAILOUT");
    }

    /// Each tag the compiler emits is the engine's.
    #[test]
    fn value_tags_are_the_engines() {
        let tag = |name: &str| {
            reference_value_types()
                .iter()
                .find(|t| t.0 == name)
                .unwrap()
                .1
        };
        for (name, ours) in [
            ("INT32", TAG_INT32 as u32),
            ("BOOLEAN", TAG_BOOLEAN as u32),
            ("UNDEFINED", TAG_UNDEFINED as u32),
            ("NULL", TAG_NULL as u32),
            ("MAGIC", TAG_MAGIC as u32),
            ("STRING", TAG_STRING as u32),
            ("SYMBOL", TAG_SYMBOL as u32),
            ("BIGINT", TAG_BIGINT_HI),
            ("OBJECT", TAG_OBJECT as u32),
        ] {
            assert_eq!(ours, tag(name), "TAG_{name}");
        }
    }

    /// The tag-range predicates the lowerings emit, over every tag, against
    /// the engine's meaning of each tag:
    /// a double is below `TAG_CLEAR`; a number is at or below `TAG_INT32`;
    /// int32, boolean, undefined and null are the four tags from
    /// `TAG_INT32` (ToBoolean's and strict equality's inline cases); a GC
    /// thing is at or above `VAL_GCTHING_TAG_MIN` (the post-barriers).
    #[test]
    fn value_tag_predicates_match_the_engine() {
        use crate::wasm::mir::abi::VAL_GCTHING_TAG_MIN;
        let types = reference_value_types();
        // The engine's ValueLowerInclGCThingTag: its lowest GC-thing tag.
        let lowest_gc = types.iter().filter(|t| t.2).map(|t| t.1).min();
        assert_eq!(Some(VAL_GCTHING_TAG_MIN), lowest_gc);
        for (name, tag, gc) in types {
            assert!(tag >= TAG_CLEAR, "{name} is not a double");
            assert_eq!(tag >= VAL_GCTHING_TAG_MIN, gc, "{name}: is a GC thing");
            assert_eq!(
                tag <= TAG_INT32 as u32,
                name == "INT32",
                "{name}: is a number"
            );
            assert_eq!(
                tag.wrapping_sub(TAG_INT32 as u32) <= TAG_IMMEDIATE_SPAN,
                matches!(name, "INT32" | "BOOLEAN" | "UNDEFINED" | "NULL"),
                "{name}: is an immediate with a ToBoolean inline case"
            );
            // The lowerings that no longer rely on the tags being consecutive
            // (ToBoolean's payload test, equality's undefined/null case) test
            // these four constants for equality.
            assert_eq!(
                [TAG_INT32, TAG_BOOLEAN].contains(&(tag as u64)),
                matches!(name, "INT32" | "BOOLEAN"),
                "{name}: carries a payload that decides its truthiness"
            );
            assert_eq!(
                [TAG_UNDEFINED, TAG_NULL].contains(&(tag as u64)),
                matches!(name, "UNDEFINED" | "NULL"),
                "{name}: has a single value, whatever its payload"
            );
        }
    }

    /// 159's renumbering: the three removed ops (CheckResumeKind,
    /// IsGenClosing, ForceInterpreter) shift every op after them.
    #[cfg(feature = "ff159")]
    #[test]
    fn ff159_numbering() {
        // 161's header is 160's with the semantics version (and its comment)
        // bumped, so the digest differs and the table does not.
        #[cfg(feature = "ff161")]
        let digest = "e309f0ff84a0c36c5b0f65504c611384a894f0c1e50e4958f9cd4d658601efb4";
        #[cfg(not(feature = "ff161"))]
        let digest = "ace0a53d231375492c36142be7c64043de38a17b1752ad2dc32644715ea84c0b";
        assert_eq!(crate::opcodes::OPCODES_H_SHA256, digest);
        let ops: Vec<JSOp> = (0..=255u8).filter_map(JSOp::from_byte).collect();
        assert_eq!(ops.len(), 239);
        for removed in ["CheckResumeKind", "IsGenClosing", "ForceInterpreter"] {
            assert!(
                ops.iter().all(|op| format!("{op:?}") != removed),
                "{removed}"
            );
        }
        // Before the first removal: unchanged from 147.
        assert_eq!(JSOp::from_byte(56), Some(JSOp::DynamicImport));
        assert_eq!(JSOp::from_byte(142), Some(JSOp::Yield));
        // Past IsGenClosing (147: 143) and CheckResumeKind (147: 151).
        assert_eq!(JSOp::from_byte(146), Some(JSOp::Await));
        assert_eq!(JSOp::from_byte(149), Some(JSOp::ResumeKind));
        assert_eq!(JSOp::from_byte(150), Some(JSOp::Resume));
        // Past ForceInterpreter (147: 239), the last op.
        assert_eq!(JSOp::from_byte(238), Some(JSOp::Debugger));
        assert_eq!(JSOp::from_byte(239), None);
    }

    /// A script containing an op in the bail set is skipped (left interpreted),
    /// never partially compiled. `Pow` has no compiled form yet.
    #[cfg(feature = "ff147")]
    #[test]
    fn unsupported_op_is_skipped() {
        // GetArg 0; ForceInterpreter; Return -- ForceInterpreter is a permanent
        // member of the bail set (it exists to force interpretation and is never
        // compilable), so this test is stable as op coverage grows.
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::ForceInterpreter),
            op_byte(JSOp::Return),
        ];
        let s = script(code, 1);
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            0,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Skipped(reason) => assert!(reason.contains("ForceInterpreter"), "{reason}"),
            Outcome::Compiled { .. } => panic!("should not compile a bail-set op"),
        }
    }

    /// A constant compare is inline for the four operand types the compiler knows; any other type
    /// asks the engine, in both tiers, with the whole operand.
    #[test]
    fn constant_compare_of_an_unknown_type_asks_the_engine() {
        let known: Vec<u32> = reference_value_types()
            .iter()
            .filter(|(name, ..)| ["INT32", "BOOLEAN", "UNDEFINED", "NULL"].contains(name))
            .map(|(_, tag, _)| tag & 0x7F)
            .collect();
        assert_eq!(known.len(), 4);
        for ty in 0..=0x0Fu8 {
            let calls = usize::from(!known.contains(&u32::from(ty)));
            let (get, eq, ret) = (JSOp::GetArg, JSOp::StrictConstantEq, JSOp::Return);
            let code = vec![op_byte(get), 0, 0, op_byte(eq), 1, ty, op_byte(ret)];
            let s = script(code, 1);
            let (mut m, helpers) = module_with_helpers();
            let source = Source {
                objects: vec![],
                global_object: None,
                selfhosted: Vec::new(),
                regex_programs: Vec::new(),
            };
            let opts = Options::default();
            let ctx = empty_ctx(helpers, &source, &opts);
            let sid = ScriptId::new(0);
            let pre = super::super::mir::prebuild(&ctx, &Names::default(), sid, &s, false);
            let mut atoms = AtomTable::new(Names::default());
            let out =
                super::super::mir::translate_script(&ctx, &mut m, &mut atoms, sid, &s, false, pre);
            let Ok(Ok(Outcome::Compiled {
                body, extra_bodies, ..
            })) = out
            else {
                panic!("type {ty:#04x} did not compile");
            };
            for (tier, body) in [("MIR", &body), ("baseline", &extra_bodies[0].body)] {
                let mut operands = vec![];
                for (_, d) in body.values.entries() {
                    let waffle::ValueDef::Operator(op, args, _) = d else {
                        continue;
                    };
                    let waffle::Operator::Call { function_index } = op else {
                        continue;
                    };
                    if *function_index == helpers.constant_strict_eq {
                        operands.push(body.resolve_alias(body.arg_pool[*args][2]));
                    }
                }
                assert_eq!(
                    operands.len(),
                    calls,
                    "helper calls, {tier}, type {ty:#04x}"
                );
                for v in operands {
                    let waffle::ValueDef::Operator(waffle::Operator::I32Const { value }, ..) =
                        &body.values[v]
                    else {
                        panic!("{tier}: the operand is not a constant");
                    };
                    assert_eq!(*value, u32::from(ty) << 8 | 1, "{tier}");
                }
            }
        }
    }

    /// `typeof`, `TypeofEq`, and `StrictConstantEq/Ne` compile to leaf-helper
    /// calls and the emitted module validates (box/unbox types end to end).
    #[test]
    fn typeof_and_constant_compares_validate() {
        // GetArg 0; Typeof; Pop; GetArg 0; TypeofEq 0x83; Pop;
        // GetArg 0; StrictConstantNe 0,0; Return
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::Typeof),
            op_byte(JSOp::Pop),
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::TypeofEq),
            0x83,
            op_byte(JSOp::Pop),
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::StrictConstantNe),
            0,
            0,
            op_byte(JSOp::Return),
        ];
        let s = script(code, 1);
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        let outcome = translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            0,
            &s,
            &Options::default(),
        )
        .expect("translate");
        let (sig, body) = match outcome {
            Outcome::Compiled { sig, body, .. } => (sig, body),
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        };
        m.funcs
            .push(waffle::FuncDecl::Body(sig, "tf".to_string(), body));
        let bytes = m.to_wasm_bytes().expect("serialize");
        if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
            let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
        }
        waffle::wasmparser::validate(&bytes).expect("emitted module validates");
    }

    /// Like `compile_and_validate` but for a pre-built `Script` (e.g. with
    /// try-notes), with no proven types.
    fn compile_and_validate_script(s: Script, source_id: u32) {
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            source_id,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Compiled { sig, body, .. } => {
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let ir = format!("{}", body.display("", None));
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.ir"), ir);
                }
                m.funcs
                    .push(waffle::FuncDecl::Body(sig, "f".to_string(), body));
                let bytes = m.to_wasm_bytes().expect("serialize");
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
                }
                waffle::wasmparser::validate(&bytes).expect("emitted module validates");
            }
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// Compile `s` with the baseline tier and assert the emitted module
    /// validates.
    fn baseline_compile_and_validate(s: Script) {
        baseline_compile_and_validate_resumes(s, &[], &[]);
    }

    /// `baseline_compile_and_validate`, with MIR resume words (the
    /// `ARGC_RESUME_BIT` entry) and onramp headers. Baseline declines an
    /// irreducible body, so this also checks the resume routing and the
    /// onramps' DEOPT edges stay reducible.
    fn baseline_compile_and_validate_resumes(
        s: Script,
        resumes: &[crate::wasm::baseline::layout::ResumeWord],
        onramps: &[(Pc, Vec<crate::wasm::baseline::layout::ResumeWord>)],
    ) {
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        let opts = Options::default();
        let ctx = empty_ctx(helpers, &source, &opts);
        match crate::wasm::baseline::build_body(
            &ctx,
            &mut m,
            &mut atoms,
            ScriptId::new(1),
            &s,
            false,
            resumes,
            onramps,
        )
        .expect("translate")
        {
            Ok(b) => {
                let mut body = b.body;
                // The onramps' MIR body: the function itself stands in.
                let f = m.funcs.push(waffle::FuncDecl::None);
                for v in b.main_calls {
                    patch_call(&mut body, v, f);
                }
                m.funcs[f] = waffle::FuncDecl::Body(b.sig, "f".to_string(), body);
                let bytes = m.to_wasm_bytes().expect("serialize");
                waffle::wasmparser::validate(&bytes).expect("emitted module validates");
            }
            Err(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// Every op with an inline int32 or ToBoolean fast path
    /// (`docs/BASELINE.md` §3.1) compiles, fast and slow arms, into a valid
    /// module.
    #[test]
    fn baseline_fast_paths_validate() {
        use JSOp::*;
        let get_arg = |n: u8| [op_byte(GetArg), n, 0];
        // `return a0 OP a1` (`a0[a1]` for GetElem)
        for op in [
            Add, Sub, Mul, Div, Mod, BitAnd, BitOr, BitXor, Lsh, Rsh, Ursh, Lt, Gt, Le, Ge, Eq, Ne,
            StrictEq, StrictNe, GetElem,
        ] {
            let mut code = get_arg(0).to_vec();
            code.extend(get_arg(1));
            code.extend([op_byte(op), op_byte(Return)]);
            baseline_compile_and_validate(script(code, 2));
        }
        // `return OP a0`
        for op in [Inc, Dec, Neg, Pos, BitNot, Not, ToNumeric] {
            let mut code = get_arg(0).to_vec();
            code.extend([op_byte(op), op_byte(Return)]);
            baseline_compile_and_validate(script(code, 1));
        }
        // `if (a0) return a0; return a1;`, both polarities: @0 GetArg 0;
        // @3 JumpIf* +9 (-> @12); @8 GetArg 0; @11 Return; @12 GetArg 1 ...
        for op in [JumpIfFalse, JumpIfTrue] {
            let mut code = get_arg(0).to_vec();
            code.extend([op_byte(op), 9, 0, 0, 0]);
            code.extend(get_arg(0));
            code.push(op_byte(Return));
            code.extend(get_arg(1));
            code.push(op_byte(Return));
            baseline_compile_and_validate(script(code, 2));
        }
        // `return a0 && a1` / `a0 || a1`:
        // @0 GetArg 0; @3 And/Or +9 (-> @12); @8 Pop; @9 GetArg 1; @12 Return
        for op in [And, Or] {
            let mut code = get_arg(0).to_vec();
            code.extend([op_byte(op), 9, 0, 0, 0, op_byte(Pop)]);
            code.extend(get_arg(1));
            code.push(op_byte(Return));
            baseline_compile_and_validate(script(code, 2));
        }
    }

    /// Lower one MIR function (text) to its Wasm body.
    fn lower_mir_text(src: &str, push_atom: bool) -> (waffle::FunctionBody, Helpers) {
        lower_mir_text_atoms(src, if push_atom { &["push"] } else { &[] })
    }

    /// `lower_mir_text` with the function naming each of `names` (the push
    /// and pop arms are emitted only where it names `push` / `pop`).
    fn lower_mir_text_atoms(src: &str, names: &[&str]) -> (waffle::FunctionBody, Helpers) {
        use crate::wasm::baseline::layout::FrameLayout;
        let mut mm = crate::mir::parse(src).expect("parse");
        for name in names {
            mm.atoms.push(crate::ids::JsString::from_chars(
                name.encode_utf16().collect(),
            ));
        }
        let (mut m, helpers) = module_with_helpers();
        let f = &mm.funcs[0];
        let layout = FrameLayout::full(f.frame.formals, f.frame.locals);
        let mut atoms = AtomTable::new(Names::default());
        let lowered = crate::wasm::mir::lower::lower(
            &mut m,
            helpers,
            &mm,
            &mut atoms,
            f,
            layout,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        )
        .expect("lower");
        (lowered.body, helpers)
    }

    /// What [`element_safety`] found in a body.
    #[derive(Debug, Default)]
    struct ElementSafety {
        /// Elements loads not behind a native guard on their object, or of
        /// an object the oracle cannot identify, as (block, load).
        unguarded: Vec<(waffle::Block, Value)>,
        /// Elements loads of an identified object.
        loads: usize,
        /// Native guards (see below).
        guards: usize,
        /// Offset-12 loads from an exempt table address (see below).
        exempt: usize,
    }

    /// Every load of an object's elements pointer (`OBJ_ELEMENTS_OFFSET`)
    /// in `body` must be behind a native guard on that object. A
    /// non-native object (a proxy) keeps other data at that offset: 159's
    /// `ProxyDataLayout` has its often-null `expando` there, and the
    /// elements header read below it traps.
    ///
    /// Every `i32.load` is examined whose effective offset is
    /// `OBJ_ELEMENTS_OFFSET`: its immediate plus the constants its address
    /// adds through chains of `add(x, K)`, `sub(x, K)` and `mul(x, 1)`, of
    /// any depth. The address term those chains leave must be `i32.wrap_i64`
    /// of a boxed value (the object), or one of the exempt tables the
    /// lowerings read (`KnownCells`), else it is reported as unidentified:
    /// - the call cell's constant address (`CALL_CELL_ADDR_PLACEHOLDER`,
    ///   patched later): the push fixture's classify reads its word 12;
    /// - a hash-table row `add(base, mul(and(_, mask), stride))`, `mask`
    ///   and `stride` constants (`stride` nonzero, `mask` below 2^16, so the
    ///   row stays in the table whatever the hashed inputs), `base` a known
    ///   table base: `append_row`'s constant append-cache base (the push
    ///   fixture's proto word at row offset 12) or the word at
    ///   `strlit_slot + STRLIT_ELEM_ADD_OFF` (`elem_add_arm`'s element-add
    ///   transition row, whose key word the setelem fixture reads at 12).
    ///
    /// An address of that row shape with any other base, index or stride is
    /// examined as an object address, and fails unless it is one.
    ///
    /// A native guard is a block ending in `br_if` on a test of the
    /// object: its shape's native bit (`and(flags, SHAPE_IS_NATIVE_BIT)`,
    /// native when nonzero), or its class against one of the native class
    /// cells the lowering reads (`clasp == load(cell)`, for `class_cells`
    /// (address, offset) pairs: native when equal); or on `eqz` of such a
    /// test (polarity flipped; `eqz(eqz(t))` is `t`). Its success successor
    /// is the one taken when the object is native; a load is guarded when
    /// that successor has the guard block as its only predecessor and
    /// dominates the load's block, so every path to the load took the
    /// success edge.
    ///
    /// Covered: the elements loads in the lowerings the fixtures below
    /// exercise (`js.setelem`'s dense overwrite through `dense_slot` and its
    /// append arm, `js.getelem`'s dense read through `dense_slot`, the push
    /// arm, and the pop arm behind its array-class test). Not covered: no
    /// fixture lowers `init_elem_inline`, the arguments/array length arm
    /// (strings.rs; it does test the array class before its load), the
    /// for-in elements check (iteration.rs; the receiver's read follows its
    /// object-tag and iterator-cache checks, a prototype's only a non-null
    /// test) or the baseline tier's dense read (baseline/codegen.rs; it checks the
    /// native bit). `elem_addr` (LoadElem / StoreElem), `LengthArray` and
    /// `StoreElem`'s own read (inst_access.rs) are also uncovered, and their
    /// guard is a MIR-level type fact the oracle does not model.
    ///
    /// Mutation evidence (each turns the setelem and/or push test red; the
    /// pop test goes red with its class check deleted from `pop_arm`, moved
    /// after the load, inverted, compared to a constant, or testing the
    /// wrong object, and when the arm is not emitted; the getelem test with
    /// `check_native` deleted from or moved after the load in `dense_slot`,
    /// and when `dense_element` is skipped):
    /// `check_native` deleted from either arm or from `dense_slot`;
    /// computed without a branch;
    /// branched on `eqz` (inverted); moved after the elements load; deleted
    /// with the load's address rewritten as `or(obj, 0)` or `and(obj, -1)`;
    /// the class test against a constant, or against the object's own
    /// class; an extra elements read through `and(obj, 0xFFFFFFF8)` before
    /// the guard; an extra unguarded read through the prototype
    /// (`load(load(load(obj)))`); the real load moved before the guard
    /// through `and(obj, -1)` with a dead guarded load left in its place; an
    /// extra pre-guard `load(add(obj, 12), 0)`; pre-guard reads through
    /// `add(12, mul(obj, 1))`, `add(add(obj, 4), 8)`, `sub(obj, -12)` and
    /// `add(0, mul(obj, 1))` (with the push row's word moved to keep the
    /// count); the call cell read rewritten as a table row over
    /// `mul(sub(wrap(callee), base), 1)`.
    fn element_safety(body: &waffle::FunctionBody, known: &KnownCells) -> ElementSafety {
        use crate::wasm::mir::abi::{
            BASESHAPE_CLASP_OFFSET, CALL_CELL_ADDR_PLACEHOLDER, OBJ_ELEMENTS_OFFSET,
            SHAPE_BASESHAPE_OFFSET, SHAPE_IMMUTABLE_FLAGS_OFFSET, SHAPE_IS_NATIVE_BIT,
            SHAPE_OFFSET,
        };
        use waffle::{Terminator, ValueDef};
        let def = |v: Value| body.values[body.resolve_alias(v)].clone();
        let args_of = |v: Value| match def(v) {
            ValueDef::Operator(op, args, _) => Some((op, body.arg_pool[args].to_vec())),
            _ => None,
        };
        // The boxed value an object pointer was unboxed from.
        let root = |v: Value| match args_of(v) {
            Some((Operator::I32WrapI64, a)) => Some(body.resolve_alias(a[0])),
            _ => None,
        };
        let load_at = |v: Value, off: u32| match args_of(v) {
            Some((Operator::I32Load { memory }, a)) if memory.offset == off => Some(a[0]),
            _ => None,
        };
        let const_of = |v: Value| match args_of(v) {
            Some((Operator::I32Const { value }, _)) => Some(value),
            _ => None,
        };
        let is_const = |v: Value, k: u32| const_of(v) == Some(k);
        // An exempt table address (see above).
        let is_table = |v: Value| {
            if const_of(v) == Some(CALL_CELL_ADDR_PLACEHOLDER) {
                return true;
            }
            let Some((Operator::I32Add, x)) = args_of(v) else {
                return false;
            };
            let base_ok = |b: Value| match (const_of(b), args_of(b)) {
                (Some(c), _) => known.table_bases.contains(&c),
                (None, Some((Operator::I32Load { memory }, l))) => {
                    memory.offset == 0
                        && const_of(l[0]).is_some_and(|c| known.table_base_cells.contains(&c))
                }
                _ => false,
            };
            let row_ok = |r: Value| {
                let Some((Operator::I32Mul, m)) = args_of(r) else {
                    return false;
                };
                [(m[0], m[1]), (m[1], m[0])].into_iter().any(|(idx, stride)| {
                    const_of(stride).is_some_and(|k| k != 0)
                        && matches!(args_of(idx), Some((Operator::I32And, a))
                            if [a[0], a[1]].iter().any(|&k| const_of(k).is_some_and(|k| k < 1 << 16)))
                })
            };
            (base_ok(x[0]) && row_ok(x[1])) || (base_ok(x[1]) && row_ok(x[0]))
        };
        // An address as (term, K): the term its `add`/`sub` constant and
        // `mul(_, 1)` chains leave, and the constant they add.
        let split = |mut v: Value| {
            let mut k = 0u32;
            for _ in 0..64 {
                match args_of(v) {
                    Some((Operator::I32Add, x)) => match (const_of(x[0]), const_of(x[1])) {
                        (_, Some(c)) => (v, k) = (x[0], k.wrapping_add(c)),
                        (Some(c), _) => (v, k) = (x[1], k.wrapping_add(c)),
                        _ => break,
                    },
                    Some((Operator::I32Sub, x)) => match const_of(x[1]) {
                        Some(c) => (v, k) = (x[0], k.wrapping_sub(c)),
                        None => break,
                    },
                    Some((Operator::I32Mul, x)) => match (const_of(x[0]), const_of(x[1])) {
                        (_, Some(1)) => v = x[0],
                        (Some(1), _) => v = x[1],
                        _ => break,
                    },
                    _ => break,
                }
            }
            (v, k)
        };
        let clasp_of = |x: Value| {
            load_at(x, BASESHAPE_CLASP_OFFSET)
                .and_then(|base| load_at(base, SHAPE_BASESHAPE_OFFSET))
                .and_then(|shape| load_at(shape, SHAPE_OFFSET))
                .and_then(root)
        };
        let is_class_cell = |x: Value| match args_of(x) {
            Some((Operator::I32Load { memory }, a)) => known
                .class
                .iter()
                .any(|&(addr, off)| memory.offset == off && is_const(a[0], addr)),
            _ => false,
        };
        // The object `v` is true exactly when native for, if it is a
        // native-bit or class test.
        let native_test = |v: Value| -> Option<Value> {
            let (op, a) = args_of(v)?;
            match op {
                Operator::I32And if a.len() == 2 => {
                    [(a[0], a[1]), (a[1], a[0])].into_iter().find_map(|(x, k)| {
                        if !is_const(k, SHAPE_IS_NATIVE_BIT) {
                            return None;
                        }
                        load_at(x, SHAPE_IMMUTABLE_FLAGS_OFFSET)
                            .and_then(|shape| load_at(shape, SHAPE_OFFSET))
                            .and_then(root)
                    })
                }
                Operator::I32Eq if a.len() == 2 => [(a[0], a[1]), (a[1], a[0])]
                    .into_iter()
                    .find_map(|(x, cell)| clasp_of(x).filter(|_| is_class_cell(cell))),
                _ => None,
            }
        };
        // (object, native when the value is true) for a branch condition.
        let condition = |mut v: Value| {
            let mut native_if_true = true;
            loop {
                if let Some(o) = native_test(v) {
                    return Some((o, native_if_true));
                }
                match args_of(v) {
                    Some((Operator::I32Eqz, a)) => {
                        v = a[0];
                        native_if_true = !native_if_true;
                    }
                    _ => return None,
                }
            }
        };
        let mut out = ElementSafety::default();
        // (object, success successor) of each native guard.
        let mut guards = vec![];
        let mut loads = vec![];
        for (b, bd) in body.blocks.entries() {
            if let Terminator::CondBr {
                cond,
                if_true,
                if_false,
            } = &bd.terminator
            {
                if let Some((o, native_if_true)) = condition(*cond) {
                    let success = if native_if_true {
                        if_true.block
                    } else {
                        if_false.block
                    };
                    if if_true.block != if_false.block && body.blocks[success].preds == [b] {
                        guards.push((o, success));
                    }
                }
            }
            for &v in &bd.insts {
                let Some((Operator::I32Load { memory }, a)) = args_of(v) else {
                    continue;
                };
                // A table row is matched whole (its own address); anything
                // else through its constant chains.
                let (term, k) = if is_table(a[0]) {
                    (a[0], 0)
                } else {
                    split(a[0])
                };
                if memory.offset.wrapping_add(k) != OBJ_ELEMENTS_OFFSET {
                    continue;
                }
                match root(term) {
                    Some(o) => loads.push((b, v, o)),
                    None if is_table(term) => out.exempt += 1,
                    None => out.unguarded.push((b, v)),
                }
            }
        }
        let cfg = waffle::cfg::CFGInfo::new(body);
        out.loads = loads.len();
        out.guards = guards.len();
        out.unguarded.extend(
            loads
                .into_iter()
                .filter(|&(b, _, o)| {
                    !guards
                        .iter()
                        .any(|&(go, s)| go == o && (s == b || cfg.dominates(s, b)))
                })
                .map(|(b, v, _)| (b, v)),
        );
        out
    }

    /// The cells and tables of `h` the lowerings read (see
    /// [`element_safety`]).
    struct KnownCells {
        /// Native class cells, as (address, offset): the Array class and
        /// the arguments classes (`elements.rs`).
        class: Vec<(u32, u32)>,
        /// Constant table bases (`append_row`).
        table_bases: Vec<u32>,
        /// Constant addresses holding a table base (`elem_add_arm`).
        table_base_cells: Vec<u32>,
    }

    fn known_cells(h: &Helpers) -> KnownCells {
        KnownCells {
            class: vec![
                (h.array_class_slot, 0),
                (h.args_class_base, 0),
                (h.args_class_base, 4),
            ],
            table_bases: vec![h.append_cache_base],
            table_base_cells: vec![h.strlit_slot + crate::region_shape::STRLIT_ELEM_ADD_OFF],
        }
    }

    /// The oracle's class arm, on hand-built bodies: `load(obj.elements)`
    /// behind `br_if clasp(obj) == <comparand>`.
    #[test]
    fn element_safety_class_arm() {
        use crate::wasm::mir::abi::{
            BASESHAPE_CLASP_OFFSET, OBJ_ELEMENTS_OFFSET, SHAPE_BASESHAPE_OFFSET, SHAPE_OFFSET,
        };
        use waffle::{BlockTarget, Terminator};
        let (m, h) = module_with_helpers();
        let mem = h.mem;
        let ld = |b: &mut waffle::FunctionBody, blk, addr, off| {
            let memory = waffle::MemoryArg {
                align: 2,
                offset: off,
                memory: mem,
            };
            b.add_op(blk, Operator::I32Load { memory }, &[addr], &[Type::I32])
        };
        // `comparand` for the class test; `eqz` wraps the condition in that
        // many `eqz`s.
        let body_with = |comparand: &str, eqz: usize| {
            let mut b = waffle::FunctionBody::new(&m, h.night_abi_sig2);
            let entry = b.entry;
            let (ok, fail) = (b.add_block(), b.add_block());
            let boxed = b.add_op(entry, Operator::I64Const { value: 0 }, &[], &[Type::I64]);
            let obj = b.add_op(entry, Operator::I32WrapI64, &[boxed], &[Type::I32]);
            let shape = ld(&mut b, entry, obj, SHAPE_OFFSET);
            let base = ld(&mut b, entry, shape, SHAPE_BASESHAPE_OFFSET);
            let clasp = ld(&mut b, entry, base, BASESHAPE_CLASP_OFFSET);
            let other = match comparand {
                "cell" => {
                    let c = b.add_op(
                        entry,
                        Operator::I32Const {
                            value: h.array_class_slot,
                        },
                        &[],
                        &[Type::I32],
                    );
                    ld(&mut b, entry, c, 0)
                }
                "const" => b.add_op(
                    entry,
                    Operator::I32Const { value: 0x1234 },
                    &[],
                    &[Type::I32],
                ),
                _ => clasp,
            };
            let mut eq = b.add_op(entry, Operator::I32Eq, &[clasp, other], &[Type::I32]);
            for _ in 0..eqz {
                eq = b.add_op(entry, Operator::I32Eqz, &[eq], &[Type::I32]);
            }
            b.set_terminator(
                entry,
                Terminator::CondBr {
                    cond: eq,
                    if_true: BlockTarget {
                        block: ok,
                        args: vec![],
                    },
                    if_false: BlockTarget {
                        block: fail,
                        args: vec![],
                    },
                },
            );
            ld(&mut b, ok, obj, OBJ_ELEMENTS_OFFSET);
            b.set_terminator(ok, Terminator::Unreachable);
            b.set_terminator(fail, Terminator::Unreachable);
            b
        };
        let found = |r: ElementSafety| (r.unguarded.len(), r.loads, r.guards);
        let r = element_safety(&body_with("cell", 0), &known_cells(&h));
        assert_eq!(found(r), (0, 1, 1));
        for wrong in ["const", "self"] {
            let r = element_safety(&body_with(wrong, 0), &known_cells(&h));
            assert_eq!(found(r), (1, 1, 0), "{wrong}");
        }
        // `eqz(eqz(t))` is `t`: still a guard on the true edge. One `eqz`
        // flips it: the true edge (to the load) is then the failure edge.
        let r = element_safety(&body_with("cell", 2), &known_cells(&h));
        assert_eq!(found(r), (0, 1, 1));
        let r = element_safety(&body_with("cell", 1), &known_cells(&h));
        assert_eq!(found(r), (1, 1, 1));
    }

    /// `o[i] = v` (generic `js.setelem`): the dense overwrite and the
    /// append arm read `o`'s elements only behind its native check.
    #[test]
    fn setelem_reads_elements_only_of_native_objects() {
        let (body, h) = lower_mir_text(
            "func @s3 (formals=3, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s3)}, v1: val, v2: val, v3: val, v4: val):
  js.setelem v2, v3, v4 -> ok_clean b1, ok_dirty b1, err b9
b1:
  v5 = const.val undefined
  return v5
b9:
  v6 = const.val undefined
  exit.throw pc=0 this=v1 args=[v2, v3, v4] locals=[] rval=v6 stack=[]
}
",
            false,
        );
        let r = element_safety(&body, &known_cells(&h));
        assert_eq!(r.unguarded, vec![]);
        // The dense overwrite (dense_slot) and the append arm, each behind
        // its own native-bit guard: fewer means the oracle lost track.
        assert!(r.loads >= 2 && r.guards >= 2, "{r:?}");
        // `elem_add_arm`'s element-add transition row (its key word).
        assert_eq!(r.exempt, 1, "{r:?}");
    }

    /// `o.push(v)` (a `call` in a function naming `push`): the push arm
    /// reads `o`'s elements only behind its native check.
    #[test]
    fn push_reads_elements_only_of_native_objects() {
        let (body, h) = lower_mir_text(
            "func @s3 (formals=3, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s3)}, v1: val, v2: val, v3: val, v4: val):
  call v2, v3, v4 -> ok_clean b1(v5: val), ok_dirty b2(v8: val), err b9
b1(v5: val):
  return v5
b2(v8: val):
  return v8
b9:
  v7 = const.val undefined
  exit.throw pc=0 this=v1 args=[v2, v3, v4] locals=[] rval=v7 stack=[]
}
",
            true,
        );
        let r = element_safety(&body, &known_cells(&h));
        assert_eq!(r.unguarded, vec![]);
        // The push arm's load behind its native-bit guard.
        assert!(r.loads >= 1 && r.guards >= 1, "{r:?}");
        // The classify call cell and `append_row`'s proto word.
        assert_eq!(r.exempt, 2, "{r:?}");
    }

    /// `o[i]` (generic `js.getelem`): the dense read goes through
    /// `dense_slot`, which reads `o`'s elements only behind its native check.
    #[test]
    fn getelem_reads_elements_only_of_native_objects() {
        let (body, h) = lower_mir_text(
            "func @s3 (formals=2, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s3)}, v1: val, v2: val, v3: val):
  js.getelem v2, v3 -> ok_clean b1(v4: val), ok_dirty b2(v5: val), err b9
b1(v4: val):
  return v4
b2(v5: val):
  return v5
b9:
  v6 = const.val undefined
  exit.throw pc=0 this=v1 args=[v2, v3] locals=[] rval=v6 stack=[]
}
",
            false,
        );
        let r = element_safety(&body, &known_cells(&h));
        assert_eq!(r.unguarded, vec![]);
        // `dense_slot`'s one load behind its native-bit guard, no table read.
        assert_eq!((r.loads, r.guards, r.exempt), (1, 1, 0), "{r:?}");
    }

    /// `o.pop()` (a two-operand `call` in a function naming `pop`): the pop
    /// arm reads `o`'s elements only behind its array-class test.
    #[test]
    fn pop_reads_elements_only_of_arrays() {
        let (body, h) = lower_mir_text_atoms(
            "func @s2 (formals=2, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s2)}, v1: val, v2: val, v3: val):
  call v2, v3 -> ok_clean b1(v5: val), ok_dirty b2(v8: val), err b9
b1(v5: val):
  return v5
b2(v8: val):
  return v8
b9:
  v7 = const.val undefined
  exit.throw pc=0 this=v1 args=[v2, v3] locals=[] rval=v7 stack=[]
}
",
            &["pop"],
        );
        let r = element_safety(&body, &known_cells(&h));
        assert_eq!(r.unguarded, vec![]);
        // The pop arm's one load behind its array-class test; the exempt
        // read is the classify call cell's word.
        assert_eq!((r.loads, r.guards, r.exempt), (1, 1, 1), "{r:?}");
    }

    /// The MIR fixtures that use only lowered ops lower to a valid module:
    /// guards, overflow checks, generic ops with rooted live values and
    /// their clean/dirty/err edges, loops, returns, exits and throws.
    #[test]
    fn mir_fixtures_lower_and_validate() {
        use crate::wasm::baseline::layout::FrameLayout;
        for name in ["basic.mir", "lower.mir"] {
            let src = crate::mir::tests::FIXTURES
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap()
                .1;
            let mm = crate::mir::parse(src).expect("parse");
            let (mut m, helpers) = module_with_helpers();
            for f in &mm.funcs {
                let layout = FrameLayout::full(f.frame.formals, f.frame.locals);
                let mut atoms = AtomTable::new(Names::default());
                let lowered = crate::wasm::mir::lower::lower(
                    &mut m,
                    helpers,
                    &mm,
                    &mut atoms,
                    f,
                    layout,
                    crate::wasm::mir::lower::LowerOpts {
                        stress: 3,
                        ..Default::default()
                    },
                    Default::default(),
                    Default::default(),
                    Default::default(),
                )
                .unwrap_or_else(|e| panic!("{name}: {e}"));
                let mut body = lowered.body;
                // The exits' baseline body: the function itself stands in
                // (same signature).
                let fid = m.funcs.push(waffle::FuncDecl::None);
                for v in lowered.baseline_calls {
                    patch_call(&mut body, v, fid);
                }
                m.funcs[fid] = waffle::FuncDecl::Body(helpers.night_abi_sig2, name.into(), body);
            }
            let bytes = m.to_wasm_bytes().unwrap_or_else(|e| panic!("{name}: {e}"));
            waffle::wasmparser::validate(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    /// Resume words at the function start, a loop header, inside nested
    /// loops and inside a try, in both modes: the `ARGC_RESUME_BIT` entry
    /// routes through the loop headers' dispatch and stays reducible.
    #[test]
    fn baseline_resume_entry_validates() {
        use crate::wasm::baseline::layout::{ResumeMode, ResumeWord};
        use JSOp::*;
        let w = |pc: u32, throw: bool| ResumeWord {
            pc: Pc::new(pc),
            mode: if throw {
                ResumeMode::Throw
            } else {
                ResumeMode::Continue
            },
        };
        // for (;;) { for (;;) { if (!a0) break; } if (!a0) return; }
        // @0 LoopHead; @6 LoopHead; @12 GetArg 0; @15 JumpIfFalse +10 (-> @25);
        // @20 Goto -14 (-> @6); @25 GetArg 0; @28 JumpIfFalse +10 (-> @38);
        // @33 Goto -33 (-> @0); @38 RetRval
        let mut code = vec![op_byte(LoopHead), 0, 0, 0, 0, 0];
        code.extend([op_byte(LoopHead), 0, 0, 0, 0, 0]);
        code.extend([op_byte(GetArg), 0, 0, op_byte(JumpIfFalse), 10, 0, 0, 0]);
        code.extend([op_byte(Goto)]);
        code.extend((-14i32).to_le_bytes());
        code.extend([op_byte(GetArg), 0, 0, op_byte(JumpIfFalse), 10, 0, 0, 0]);
        code.extend([op_byte(Goto)]);
        code.extend((-33i32).to_le_bytes());
        code.push(op_byte(RetRval));
        let resumes = [
            w(0, false),
            w(0, true),
            w(6, false),
            w(12, false),
            w(15, true),
            w(25, false),
            w(28, true),
            w(38, false),
        ];
        baseline_compile_and_validate_resumes(script(code.clone(), 1), &resumes, &[]);
        // With onramps at both loop headers.
        // Each onramp's root reaches only pcs inside its loops or after.
        let outer = resumes.iter().copied().filter(|w| w.pc.get() > 0).collect();
        let inner = resumes
            .iter()
            .copied()
            .filter(|w| w.pc.get() >= 6)
            .collect();
        baseline_compile_and_validate_resumes(
            script(code, 1),
            &resumes,
            &[(Pc::new(0), outer), (Pc::new(6), inner)],
        );

        // try { a0(); } catch { return exception }, in a loop:
        // @0 LoopHead; @6 Try; @7 GetArg 0; @10 Undefined; @11 Call 0;
        // @14 Pop; @15 Goto -15 (-> @0); @20 Exception; @21 Return
        let mut code = vec![op_byte(LoopHead), 0, 0, 0, 0, 0, op_byte(Try)];
        code.extend([
            op_byte(GetArg),
            0,
            0,
            op_byte(Undefined),
            op_byte(Call),
            0,
            0,
        ]);
        code.extend([op_byte(Pop), op_byte(Goto)]);
        code.extend((-15i32).to_le_bytes());
        code.extend([op_byte(Exception), op_byte(Return)]);
        let mut s = script(code, 1);
        s.try_notes = vec![crate::bytecode::TryNote {
            kind: crate::bytecode::TryNoteKind::Catch,
            stack_depth: 0,
            start: Pc::new(7),
            length: 13,
        }];
        baseline_compile_and_validate_resumes(s, &[w(11, true), w(11, false), w(14, false)], &[]);
    }

    #[test]
    fn baseline_branches_calls_and_handlers_validate() {
        // `if (1) return 42; return 99;`
        let code = vec![
            op_byte(JSOp::One),
            op_byte(JSOp::JumpIfFalse),
            8,
            0,
            0,
            0,
            op_byte(JSOp::Int8),
            42,
            op_byte(JSOp::Return),
            op_byte(JSOp::Int8),
            99,
            op_byte(JSOp::Return),
        ];
        baseline_compile_and_validate(script(code, 0));

        // try { throw 0 } catch { return exception }
        let code = vec![
            op_byte(JSOp::Try),
            op_byte(JSOp::Zero),
            op_byte(JSOp::Throw),
            op_byte(JSOp::Nop),
            op_byte(JSOp::Exception),
            op_byte(JSOp::Return),
        ];
        let mut s = script(code, 0);
        s.try_notes = vec![crate::bytecode::TryNote {
            kind: crate::bytecode::TryNoteKind::Catch,
            stack_depth: 0,
            start: Pc::new(1),
            length: 3,
        }];
        baseline_compile_and_validate(s);

        // try { throw 0 } finally { ... }: the landing pushes three values.
        let code = vec![
            op_byte(JSOp::Try),
            op_byte(JSOp::Zero),
            op_byte(JSOp::Throw),
            op_byte(JSOp::Nop),
            op_byte(JSOp::PopN),
            3,
            0,
            op_byte(JSOp::RetRval),
        ];
        let mut s = script(code, 0);
        s.try_notes = vec![crate::bytecode::TryNote {
            kind: crate::bytecode::TryNoteKind::Finally,
            stack_depth: 0,
            start: Pc::new(1),
            length: 3,
        }];
        baseline_compile_and_validate(s);

        // A loop calling its argument: `for (;;) { if (!a0()) return; }`
        // @0 LoopHead; @6 GetArg 0; @9 Undefined; @10 Call 0;
        // @13 JumpIfFalse +10 (-> @23); @18 Goto -18 (-> @0); @23 RetRval
        let code = vec![
            op_byte(JSOp::LoopHead),
            0,
            0,
            0,
            0,
            0,
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::Undefined),
            op_byte(JSOp::Call),
            0,
            0,
            op_byte(JSOp::JumpIfFalse),
            10,
            0,
            0,
            0,
            op_byte(JSOp::Goto),
            (-18i32) as u8,
            0xff,
            0xff,
            0xff,
            op_byte(JSOp::RetRval),
        ];
        assert_eq!(JSOp::LoopHead.len(), 6);
        baseline_compile_and_validate(script(code, 1));
    }

    /// Compile `code` and assert the emitted module validates (exercises the
    /// CFG: blocks, terminators, blockparams).
    fn compile_and_validate(code: Vec<u8>, nargs: u16, source_id: u32) {
        let s = script(code, nargs);
        let (mut m, helpers) = module_with_helpers();
        let source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let mut atoms = AtomTable::new(Names::default());
        match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            source_id,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Compiled { sig, body, .. } => {
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let ir = format!("{}", body.display("", None));
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.ir"), ir);
                }
                m.funcs
                    .push(waffle::FuncDecl::Body(sig, "f".to_string(), body));
                let bytes = m.to_wasm_bytes().expect("serialize");
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
                }
                waffle::wasmparser::validate(&bytes).expect("emitted module validates");
            }
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// A `new`-site sequence compiles via the generic construct helper:
    /// `GetArg 0` (callee); `IsConstructing` (the magic `this` placeholder);
    /// `DupAt 1` (newTarget = the callee); `New 0`; `Return`. Exercises the
    /// construct frame `[callee, this_placeholder, newTarget]` and `DupAt`.
    #[test]
    fn new_op_compiles_and_validates() {
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::IsConstructing),
            op_byte(JSOp::DupAt),
            1,
            0,
            0,
            op_byte(JSOp::New),
            0,
            0,
            op_byte(JSOp::Return),
        ];
        compile_and_validate(code, 1, 31);
    }

    /// A property inline-cache site (a `GetProp` in production/no-TI mode)
    /// lowers to the inline hit path + `night_runtime_get_prop_ic_miss` with a per-site
    /// cache index, and the module validates. `GetArg 0` (the receiver);
    /// `GetProp "f"`; `Return`.
    #[test]
    fn property_ic_compiles_and_validates() {
        // gcthings[0] = the property-name string "f".
        let source = Source {
            objects: vec![SourceObject::String(JsString::from("f"))],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::GetProp),
            0,
            0,
            0,
            0,
            op_byte(JSOp::Return),
        ];
        let mut s = script(code, 1);
        s.gcthings = vec![SourceObjectId::new(0)];
        let (mut m, helpers) = module_with_helpers();
        let mut atoms = AtomTable::new(Names::default());
        // The generalized get IC fires at every `GetProp` site, claiming
        // one per-site cache index.
        match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            3,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Compiled { sig, body, .. } => {
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let ir = format!("{}", body.display("", None));
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.ir"), ir);
                }
                m.funcs
                    .push(waffle::FuncDecl::Body(sig, "f".to_string(), body));
                let bytes = m.to_wasm_bytes().expect("serialize");
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
                }
                waffle::wasmparser::validate(&bytes).expect("emitted module validates");
                // The IC site claimed cache index 0.
                assert_eq!(atoms.prop_cache_count(), 1);
            }
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// A compare on operands the analysis did not prove Int32 lowers to the
    /// generic boxed
    /// tag-guarded inline fast path (`call_indirect`-style diamond: runtime
    /// Int32-tag test -> inline i32 compare, else `night_runtime_compare`) and the
    /// module validates. `GetArg 0; GetArg 0; Lt; Return`.
    #[test]
    fn tag_guarded_compare_validates() {
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::Lt),
            op_byte(JSOp::Return),
        ];
        // No pc marked Int32: the operands are untyped -> the tag-guard fires.
        compile_and_validate(code, 1, 51);
    }

    /// Arithmetic on operands the analysis did not prove Int32 lowers to the
    /// generic boxed
    /// tag-guarded inline path (with the folded overflow guard for `Sub`) and
    /// the module validates. `GetArg 0; GetArg 0; Sub; Return`. (Overflow
    /// *behavior* is validated by `test-arith-overflow.js` end to end.)
    #[test]
    fn tag_guarded_arith_validates() {
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::Sub),
            op_byte(JSOp::Return),
        ];
        compile_and_validate(code, 1, 53);
    }

    /// A branch on a non-Int32/Bool condition uses the generic `night_runtime_to_boolean`
    /// helper instead of declining: `GetArg 0` (untyped) `JumpIfFalse`.
    #[test]
    fn generic_to_boolean_branch_validates() {
        // @0 GetArg 0; @3 JumpIfFalse +8 (-> @11); @8 Int8 1; @10 Return;
        // @11 Int8 2; @13 Return.  pc 0 has no proven type -> generic ToBoolean.
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::JumpIfFalse),
            8,
            0,
            0,
            0,
            op_byte(JSOp::Int8),
            1,
            op_byte(JSOp::Return),
            op_byte(JSOp::Int8),
            2,
            op_byte(JSOp::Return),
        ];
        // No pc marked Int32: the arg is untyped, forcing the generic path.
        compile_and_validate(code, 1, 41);
    }

    /// An array literal: `NewArray 2; One; InitElemArray 0; Zero; One;
    /// InitElemInc; Pop; Return` exercises new_array, init_elem (const key),
    /// and InitElemInc (index increment).
    #[test]
    fn array_literal_compiles_and_validates() {
        let code = vec![
            op_byte(JSOp::NewArray),
            2,
            0,
            0,
            0,
            op_byte(JSOp::One), // value for index 0
            op_byte(JSOp::InitElemArray),
            0,
            0,
            0,
            0,
            op_byte(JSOp::Zero), // index for InitElemInc
            op_byte(JSOp::One),  // value
            op_byte(JSOp::InitElemInc),
            op_byte(JSOp::Pop), // drop the incremented index
            op_byte(JSOp::Return),
        ];
        compile_and_validate(code, 0, 42);
    }

    /// A function using aliased-var ops compiles: it reserves an env-head slot,
    /// emits the prologue `env_setup`, and routes `GetAliasedVar`/`SetAliasedVar`
    /// through the env helpers. `GetArg 0; SetAliasedVar 0,2; GetAliasedVar 0,2;
    /// Return` under a Function body scope with an environment.
    #[test]
    fn aliased_var_compiles_and_validates() {
        let code = vec![
            op_byte(JSOp::GetArg),
            0,
            0,
            op_byte(JSOp::SetAliasedVar),
            0,
            0, // hops u16 = 0
            2,
            0,
            0, // slot u24 = 2
            op_byte(JSOp::GetAliasedVar),
            0,
            0,
            2,
            0,
            0,
            op_byte(JSOp::Return),
        ];
        let mut source = Source {
            objects: vec![],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let scope_id = source.push(SourceObject::Scope(ScopeData {
            kind: 0, // ScopeKind::Function
            has_environment: true,
            enclosing: None,
            bindings: vec![],
            is_named_lambda: false,
            env_nfixed: None,
            env_slot_values: vec![],
        }));
        let mut s = script(code, 1);
        s.body_scope = Some(scope_id);
        let (mut m, helpers) = module_with_helpers();
        let mut atoms = AtomTable::new(Names::default());
        match translate_script(
            &mut m,
            helpers,
            &source,
            &mut atoms,
            50,
            &s,
            &Options::default(),
        )
        .expect("translate")
        {
            Outcome::Compiled { sig, body, .. } => {
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let ir = format!("{}", body.display("", None));
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.ir"), ir);
                }
                m.funcs
                    .push(waffle::FuncDecl::Body(sig, "f".to_string(), body));
                let bytes = m.to_wasm_bytes().expect("serialize");
                if let Some(dir) = std::env::var_os("NIGHT_TEST_DUMP") {
                    let _ = std::fs::write(std::path::Path::new(&dir).join("test.wasm"), &bytes);
                }
                waffle::wasmparser::validate(&bytes).expect("emitted module validates");
            }
            Outcome::Skipped(reason) => panic!("unexpectedly skipped: {reason}"),
        }
    }

    /// A try/catch landing pad compiles: `Try; Zero; Throw` inside a Catch
    /// region routes the throw to the handler (`Exception; Return`), which is
    /// reached only via the exception edge. Exercises the exception routing.
    #[test]
    fn catch_landing_pad_compiles_and_validates() {
        let code = vec![
            op_byte(JSOp::Try),       // @0
            op_byte(JSOp::Zero),      // @1 (the value to throw)
            op_byte(JSOp::Throw),     // @2 (in the try region -> handler @4)
            op_byte(JSOp::Nop),       // @3 (padding so handler_pc = 1+3 = 4)
            op_byte(JSOp::Exception), // @4 (catch handler entry)
            op_byte(JSOp::Return),    // @5
        ];
        let mut s = script(code, 0);
        s.try_notes = vec![crate::bytecode::TryNote {
            kind: crate::bytecode::TryNoteKind::Catch,
            stack_depth: 0,
            start: Pc::new(1),
            length: 3,
        }];
        compile_and_validate_script(s, 60);
    }

    /// `if (1) return 42; return 99;` -> a CondBr with two return blocks. The
    /// condition is a truthy Int32 const used directly as the branch test.
    #[test]
    fn if_branch_compiles_and_validates() {
        // @0 One; @1 JumpIfFalse +8 (-> @9); @6 Int8 42; @8 Return;
        // @9 Int8 99; @11 Return
        let code = vec![
            op_byte(JSOp::One),
            op_byte(JSOp::JumpIfFalse),
            8,
            0,
            0,
            0,
            op_byte(JSOp::Int8),
            42,
            op_byte(JSOp::Return),
            op_byte(JSOp::Int8),
            99,
            op_byte(JSOp::Return),
        ];
        compile_and_validate(code, 0, 11);
    }

    /// A value live across an unconditional branch becomes a `Boxed`
    /// blockparam: `One; Goto L; L: Return` returns the carried 1.
    #[test]
    fn blockparam_across_goto_validates() {
        // @0 One; @1 Goto +5 (-> @6); @6 Return  (the [1] is carried to @6)
        let code = vec![
            op_byte(JSOp::One),
            op_byte(JSOp::Goto),
            5,
            0,
            0,
            0,
            op_byte(JSOp::Return),
        ];
        compile_and_validate(code, 0, 12);
    }

    /// A backward branch (a loop) to a non-entry leader: validates that a
    /// back-edge to an already-created block is wired without re-creating
    /// blockparams. (The loop head must not be the entry block, whose params
    /// are the ABI args.)
    #[test]
    fn backward_branch_loop_validates() {
        // @0 Zero; @1 Pop;            (entry, distinct from the loop head)
        // @2 LoopHead;                (loop head, 6 bytes)
        // @8 One; @9 JumpIfFalse -7 (back to @2); @14 Int8 7; @16 Return
        let code = vec![
            op_byte(JSOp::Zero),     // @0
            op_byte(JSOp::Pop),      // @1
            op_byte(JSOp::LoopHead), // @2
            0,
            0,
            0,
            0,
            0,                          // ic_index u32 + depth_hint u8 (@3..@7)
            op_byte(JSOp::One),         // @8
            op_byte(JSOp::JumpIfFalse), // @9
            0xF9,                       // off = -7 => target = 9 - 7 = @2
            0xFF,
            0xFF,
            0xFF,
            op_byte(JSOp::Int8), // @14 (fall-through, truthy)
            7,
            op_byte(JSOp::Return), // @16
        ];
        compile_and_validate(code, 0, 13);
    }

    // D10, representable early keys (#53): a layout id has an early key
    // (`id + 1` in the class word's 12-bit key field) only while that key
    // fits the field. `k` below is the early key, `id + 1`.

    /// The largest representable early key.
    const K_OK: u32 = 0x0FFF;
    /// Unrepresentable early keys: past the field (`0x1000`, `0x2000`,
    /// `0x2001`) and wrapping onto key 0 / key 1 (`0x4000`, `0x4001`).
    const K_BAD: [u32; 5] = [0x1000, 0x2000, 0x2001, 0x4000, 0x4001];
    /// The early-key field of a class word.
    const KEY_FIELD: u32 = 0x3FFC_0000;

    /// Lower `mm.funcs[0]` into `m` (shared across calls: a fresh module
    /// costs about 1 ms, a lowering 0.15 ms).
    fn lower_mir_into(
        m: &mut Module<'static>,
        helpers: Helpers,
        mm: &crate::mir::Module,
    ) -> Result<waffle::FunctionBody, String> {
        lower_mir_opts(m, helpers, mm, Default::default()).map(|l| l.body)
    }

    /// `lower_mir_into` with the lowering's options, and everything the
    /// lowering returns.
    fn lower_mir_opts(
        m: &mut Module<'static>,
        helpers: Helpers,
        mm: &crate::mir::Module,
        opts: crate::wasm::mir::lower::LowerOpts,
    ) -> Result<crate::wasm::mir::lower::Lowered, String> {
        use crate::wasm::baseline::layout::FrameLayout;
        let f = &mm.funcs[0];
        let layout = FrameLayout::full(f.frame.formals, f.frame.locals);
        let mut atoms = AtomTable::new(Names::default());
        crate::wasm::mir::lower::lower(
            m,
            helpers,
            mm,
            &mut atoms,
            f,
            layout,
            opts,
            Default::default(),
            Default::default(),
            Default::default(),
        )
    }

    fn i32_const(body: &waffle::FunctionBody, v: Value) -> Option<u32> {
        match &body.values[body.resolve_alias(v)] {
            waffle::ValueDef::Operator(Operator::I32Const { value }, ..) => Some(*value),
            _ => None,
        }
    }

    /// `c` of every `i32.eq(i32.and(_, mask), c)` in a body, sorted. A
    /// comparand that is not a constant is a test failure, not a skip.
    fn masked_eq_consts(body: &waffle::FunctionBody, mask: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for (_, def) in body.values.entries() {
            let waffle::ValueDef::Operator(Operator::I32Eq, args, _) = def else {
                continue;
            };
            let args = &body.arg_pool[*args];
            let lhs = body.resolve_alias(args[0]);
            let waffle::ValueDef::Operator(Operator::I32And, and_args, _) = &body.values[lhs]
            else {
                continue;
            };
            if i32_const(body, body.arg_pool[*and_args][1]) != Some(mask) {
                continue;
            }
            out.push(i32_const(body, args[1]).expect("a constant comparand"));
        }
        out.sort_unstable();
        out
    }

    /// How many `i32.store` a body has (the stamp's write of the class word).
    fn i32_stores(body: &waffle::FunctionBody) -> usize {
        body.values
            .entries()
            .filter(|(_, d)| matches!(d, waffle::ValueDef::Operator(Operator::I32Store { .. }, ..)))
            .count()
    }

    fn hex_list(v: &[u32]) -> String {
        let items: Vec<String> = v.iter().map(|x| format!("{x:x}")).collect();
        format!("[{}]", items.join(", "))
    }

    /// The parameters of a helper's stub.
    fn helper_params(m: &Module<'static>, f: Func) -> Vec<Type> {
        m.signatures[m.funcs[f].sig()].params.clone()
    }

    /// `night_runtime_init_elem` takes the site's index last
    /// (`cacheIdx`); `night_runtime_init_elem_getset` has a signature of
    /// its own, six parameters with no site.
    #[test]
    fn init_elem_signatures() {
        let (m, h) = module_with_helpers();
        let init_elem = helper_params(&m, h.init_elem);
        assert_eq!(init_elem.len(), 7);
        assert_eq!(init_elem.last(), Some(&Type::I32));
        let getset = helper_params(&m, h.init_elem_getset);
        assert_eq!(
            getset,
            [
                Type::I32,
                Type::I32,
                Type::I64,
                Type::I64,
                Type::I64,
                Type::I32
            ]
        );
    }

    /// The constant arguments `back` places from the end of every call of
    /// `f` in a body, in the body's value order. An argument that is not a
    /// constant is a test failure, not a skip.
    fn call_consts(body: &waffle::FunctionBody, f: Func, back: &[usize]) -> Vec<Vec<u32>> {
        let mut out = Vec::new();
        for (_, def) in body.values.entries() {
            let waffle::ValueDef::Operator(Operator::Call { function_index }, args, _) = def else {
                continue;
            };
            if *function_index != f {
                continue;
            }
            let args = &body.arg_pool[*args];
            out.push(
                back.iter()
                    .map(|&k| i32_const(body, args[args.len() - 1 - k]).expect("a constant"))
                    .collect(),
            );
        }
        out
    }

    /// Spec 5.1: every hidden define (`js.rt.initelem` with
    /// `INIT_ATTR_HIDDEN`) lowers with a site row of its own. Two defines on
    /// different keys, a third with the first one's operands (what a copied
    /// or inlined define is to the lowering: another instruction) and a
    /// named add have four distinct site indices; an enumerable `InitElem`
    /// has none. Each hidden define's arm has the first case of the
    /// class-word rule, `w & (SLOTS | CLOSED | RANGES) == 0`.
    #[test]
    fn hidden_defines_lower_to_distinct_site_rows() {
        use crate::wasm::mir::abi::{
            CLASS_WORD_CLOSED, CLASS_WORD_RANGES, CLASS_WORD_SLOTS, INIT_ATTR_ENUMERATE,
            INIT_ATTR_HIDDEN,
        };
        let (body, h) = lower_mir_text_atoms(
            "func @s1 (formals=3, locals=0, depths={0:0}) {
  root entry b0
b0(v0: obj{Function(s1)}, v1: val, v2: val, v3: val, v4: val):
  js.rt.initelem v1, v2, v4 1 -> ok_clean b1, ok_dirty b1, err b9
b1:
  js.rt.initelem v1, v3, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  js.rt.initelem v1, v2, v4 1 -> ok_clean b3, ok_dirty b3, err b9
b3:
  js.rt.initprop v1, v4 named, 0 -> ok_clean b4, ok_dirty b4, err b9
b4:
  js.rt.initelem v1, v2, v4 0 -> ok_clean b5, ok_dirty b5, err b9
b5:
  return v1
b9:
  v5 = const.val dead
  exit.throw pc=0 this=v5 args=[v5, v5, v5] locals=[] rval=v5 stack=[]
}
",
            &[],
        );
        // (attrs, cacheIdx) of every call of the two helpers.
        let elems = call_consts(&body, h.init_elem, &[1, 0]);
        let props = call_consts(&body, h.init_prop, &[1, 0]);
        let hidden: Vec<u32> = elems
            .iter()
            .filter(|c| c[0] == INIT_ATTR_HIDDEN)
            .map(|c| c[1])
            .collect();
        let plain: Vec<u32> = elems
            .iter()
            .filter(|c| c[0] == INIT_ATTR_ENUMERATE)
            .map(|c| c[1])
            .collect();
        assert_eq!(hidden.len(), 3, "three hidden defines: {elems:?}");
        assert_eq!(plain, [u32::MAX], "the enumerable InitElem has no site");
        assert_eq!(props.len(), 1, "one named add: {props:?}");
        let mut sites = hidden.clone();
        sites.push(props[0][1]);
        let distinct: std::collections::BTreeSet<u32> = sites.iter().copied().collect();
        assert_eq!(distinct.len(), 4, "four distinct site indices: {sites:?}");
        assert!(!sites.contains(&u32::MAX), "every one a site: {sites:?}");
        assert_eq!(
            masked_eq_consts(
                &body,
                CLASS_WORD_SLOTS | CLASS_WORD_CLOSED | CLASS_WORD_RANGES
            ),
            [0, 0, 0],
            "the first case of the class-word rule, once per hidden define"
        );
    }

    /// What the lowering of a function with private-field checks emitted,
    /// under `--mir-exit-census`.
    #[derive(Debug, PartialEq)]
    struct CheckLowering {
        /// Per block that calls `night_runtime_check_private_field`, the
        /// block's calls in order: `census K` (the census helper with the
        /// constant kind K), `check` and `define` (the two helpers).
        check_blocks: Vec<Vec<String>>,
        /// How many slow-call counts (`census 97`) the whole body has.
        slow_counts: usize,
        /// The site index (`cacheIdx`) of every call of
        /// `night_runtime_init_elem`, in the body's value order.
        define_sites: Vec<u32>,
        /// The site index of every site-row address the body takes
        /// (`ic_addr`, a patched constant: the only way to a row's words),
        /// sorted.
        row_sites: Vec<u32>,
        /// The calls of the two helpers (`check`, `define`) in the order the
        /// lowering emitted them: the order it lowered their instructions.
        helper_order: Vec<String>,
    }

    /// Lower the one function of `src` with a census helper and the exit
    /// census on (`module_with_helpers` has no census helper, and
    /// `slow_census` emits nothing without both).
    fn lower_checks(src: &str) -> CheckLowering {
        use crate::wasm::mir::lower::LowerOpts;
        let (mut m, mut h) = module_with_helpers();
        let sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let census = stub(&mut m, sig, true, "night_runtime_census");
        h.census = Some(census);
        let mm = crate::mir::parse(src).expect("parse");
        let opts = LowerOpts {
            exit_census: true,
            ..Default::default()
        };
        let l = lower_mir_opts(&mut m, h, &mm, opts).expect("the body lowers");
        let body = &l.body;
        let call = |v: Value| -> Option<String> {
            let waffle::ValueDef::Operator(Operator::Call { function_index }, args, _) =
                &body.values[v]
            else {
                return None;
            };
            let f = *function_index;
            if f == census {
                let kind = i32_const(body, body.arg_pool[*args][0]).expect("a constant kind");
                Some(format!("census {kind}"))
            } else if f == h.check_private_field {
                Some("check".into())
            } else if f == h.init_elem {
                Some("define".into())
            } else {
                None
            }
        };
        let mut check_blocks = Vec::new();
        let mut slow_counts = 0;
        for (_, data) in body.blocks.entries() {
            let calls: Vec<String> = data.insts.iter().filter_map(|&v| call(v)).collect();
            slow_counts += calls.iter().filter(|c| *c == "census 97").count();
            if calls.iter().any(|c| c == "check") {
                check_blocks.push(calls);
            }
        }
        let stride = crate::region_shape::INLINE_IC_STRIDE;
        let mut row_sites: Vec<u32> = (l.prop_ic_patches.iter())
            .map(|&(_, off)| {
                assert_eq!(off % stride, 0, "a site's address: {off}");
                off / stride
            })
            .collect();
        row_sites.sort_unstable();
        CheckLowering {
            check_blocks,
            slow_counts,
            define_sites: call_consts(body, h.init_elem, &[0])
                .into_iter()
                .map(|c| c[0])
                .collect(),
            row_sites,
            helper_order: (body.values.entries())
                .filter_map(|(v, _)| call(v))
                .filter(|c| !c.starts_with("census"))
                .collect(),
        }
    }

    /// A function whose blocks are `blocks`, on `this` (v1) and three
    /// formals (v2, v3, v4), with a throw block `b9`.
    fn check_mir(blocks: &str) -> String {
        format!(
            "func @s1 (formals=3, locals=0, depths={{0:0}}) {{
  root entry b0
b0(v0: obj{{Function(s1)}}, v1: val, v2: val, v3: val, v4: val):
{blocks}b9:
  v9 = const.val dead
  exit.throw pc=0 this=v9 args=[v9, v9, v9] locals=[] rval=v9 stack=[]
}}
"
        )
    }

    /// Spec 6.1, 8.3: a `ThrowHas` check (condition 0) whose success block
    /// does not end in a hidden define on the same receiver and key has no
    /// arm: it lowers to the helper's call, counted under the census (kind
    /// 97, `MIR_SLOW_CENSUS_KIND`) in the helper's own block, and takes no
    /// site row's address. The engine emits no such check, so no JavaScript
    /// reaches this.
    #[test]
    fn an_unpaired_throwhas_check_has_no_arm_and_is_counted() {
        let check = "  js.rt.checkprivatefield v1, v2 0, 3 -> ";
        let cases: [(&str, String, usize); 5] = [
            (
                "the success block returns",
                format!(
                    "{check}ok_clean b1(v5: val{{boolean}}), ok_dirty b1(v5: val{{boolean}}), err b9
b1(v5: val{{boolean}}):
  return v1
"
                ),
                0,
            ),
            (
                "the define is not hidden",
                format!(
                    "{check}ok_clean b1(v5: val{{boolean}}), ok_dirty b1(v5: val{{boolean}}), err b9
b1(v5: val{{boolean}}):
  js.rt.initelem v1, v2, v4 0 -> ok_clean b2, ok_dirty b2, err b9
b2:
  return v1
"
                ),
                0,
            ),
            (
                "the define has another key",
                format!(
                    "{check}ok_clean b1(v5: val{{boolean}}), ok_dirty b1(v5: val{{boolean}}), err b9
b1(v5: val{{boolean}}):
  js.rt.initelem v1, v3, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  return v1
"
                ),
                1,
            ),
            (
                "the define has another receiver",
                format!(
                    "{check}ok_clean b1(v5: val{{boolean}}), ok_dirty b1(v5: val{{boolean}}), err b9
b1(v5: val{{boolean}}):
  js.rt.initelem v3, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  return v1
"
                ),
                1,
            ),
            (
                "the two success edges lead to two blocks",
                format!(
                    "{check}ok_clean b1(v5: val{{boolean}}), ok_dirty b3(v6: val{{boolean}}), err b9
b1(v5: val{{boolean}}):
  js.rt.initelem v1, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b3(v6: val{{boolean}}):
  js.rt.initelem v1, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  return v1
"
                ),
                2,
            ),
        ];
        for (what, blocks, defines) in cases {
            let got = lower_checks(&check_mir(&blocks));
            assert_eq!(
                got.check_blocks,
                [["census 97", "check"]],
                "{what}: the helper's call is counted, in its block"
            );
            // Each hidden define counts its own helper call and takes its
            // own row; the check takes none.
            assert_eq!(got.slow_counts, 1 + defines, "{what}");
            assert_eq!(got.row_sites.len(), defines, "{what}: {:?}", got.row_sites);
        }
    }

    /// Spec 6.1: a paired `ThrowHas` check reads its define's row,
    /// whichever of the two is lowered first. Blocks are lowered in reverse
    /// postorder, and the check's success edges lead to the define's block,
    /// so the check comes first unless those edges are back edges: the
    /// second function is a loop that enters the define's block first (the
    /// engine emits no such loop; MIR text can). In both, with another
    /// hidden define `D0`, the body takes three row addresses: `D0`'s once
    /// and the paired define's twice (its own arm and the check's).
    #[test]
    fn a_paired_check_and_its_define_use_the_same_site_index() {
        let other = "js.rt.initelem v1, v3, v4 1 -> ok_clean b1, ok_dirty b1, err b9\n";
        let check = "js.rt.checkprivatefield v1, v2 0, 3 -> ok_clean b2(v5: val{boolean}), ok_dirty b2(v5: val{boolean}), err b9\n";
        let define = "js.rt.initelem v1, v2, v4 1 -> ok_clean b3, ok_dirty b3, err b9\n";
        let orders = [
            (
                ["define", "check", "define"],
                format!("  {other}b1:\n  {check}b2(v5: val{{boolean}}):\n  {define}b3:\n  return v1\n"),
            ),
            (
                ["define", "define", "check"],
                format!("  {other}b1:\n  v6 = const.bool true\n  v7 = box v6\n  jump b2(v7)\nb2(v5: val{{boolean}}):\n  {define}b3:\n  {check}"),
            ),
        ];
        for (order, blocks) in orders {
            let got = lower_checks(&check_mir(&blocks));
            assert_eq!(got.helper_order, order, "{blocks}");
            let [d0, paired] = got.define_sites[..] else {
                panic!("two defines: {got:?}");
            };
            assert_ne!(d0, paired, "{got:?}");
            let mut want = vec![d0, paired, paired];
            want.sort_unstable();
            assert_eq!(got.row_sites, want, "{blocks}");
        }
    }

    /// Spec 6.1: "the same receiver and key values" is about the values, not
    /// their ids. Where the receiver is typed, the builder gives the check
    /// and the define each a `box` and `weaken` copy of it (the inlined
    /// field form). The copies of one value pair; copies of two values do
    /// not.
    #[test]
    fn a_check_pairs_with_its_define_through_copies_of_one_value() {
        let copies = "  v6 = box v0
  v7: val{object} = weaken v6
  v8 = box v0
  v10: val{object} = weaken v8
";
        let check = "  js.rt.checkprivatefield v7, v2 0, 3 -> ok_clean b1(v5: val{boolean}), ok_dirty b1(v5: val{boolean}), err b9
";
        let tail = "b2:\n  return v1\n";
        let on = |recv: &str| {
            format!(
                "{copies}{check}b1(v5: val{{boolean}}):
  js.rt.initelem {recv}, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
{tail}"
            )
        };
        let same = lower_checks(&check_mir(&on("v10")));
        let [d] = same.define_sites[..] else {
            panic!("one define: {same:?}");
        };
        assert_eq!(same.row_sites, [d, d], "the other copy of v0: {same:?}");
        assert_eq!(same.slow_counts, 2, "the check and the define: {same:?}");
        let other = lower_checks(&check_mir(&on("v1")));
        let [d] = other.define_sites[..] else {
            panic!("one define: {other:?}");
        };
        assert_eq!(other.row_sites, [d], "another value: {other:?}");
        assert_eq!(other.slow_counts, 2, "the check and the define: {other:?}");
    }

    /// The guards of a paired `ThrowHas` check's inline arm, as the lowered
    /// body has them: the chain of conditional branches around the one that
    /// compares the engine's hook word with the engine's default, each as
    /// `CONDITION else MISS`, then `hit: ...`.
    /// - CONDITION is the branch's compare, spelled from its operands: a
    ///   constant as its number, `load+OFF(ADDRESS)` for an `i32.load`,
    ///   `site` for a site row's patched address, `ptr(V)` for the pointer
    ///   unboxed from the value V (`i32.wrap_i64`), `tag(V)` for V's tag. V
    ///   is `pK`, the K-th parameter of its block: the body's first block
    ///   passes on the callee, `this` and the formals in that order, so
    ///   `check_mir`'s receiver v1 is `p1` and its key v2 is `p2`.
    /// - MISS is what the false edge's one path does, block by block
    ///   through unconditional branches, up to the helper's call: its calls
    ///   (`census K`, `check`). A terminator of any other kind before the
    ///   call ends it with that kind's name.
    /// - The chain starts at the first branch whose true edge leads, branch
    ///   by branch, to the hook compare, and whose false edge is such a
    ///   miss; it ends where a true edge reaches a block that does not
    ///   branch on a compare: `hit: br` and the constants among the values
    ///   it passes on.
    /// - Every instruction of the chain's blocks and of the hit block that
    ///   does more than read memory (a store of any width, a call, a write
    ///   of a global) is an entry of its own before its block's, the
    ///   operator's name: the arm's way to its answer is all of them.
    /// Without a hook compare in the body the list is empty.
    fn check_arm_guards(src: &str) -> Vec<String> {
        use crate::region_shape::{HOST_PRIV_HOOK_ADDR_OFF, HOST_PRIV_HOOK_DEFAULT_OFF};
        use crate::wasm::mir::abi::IC_WAY_ADDR_PLACEHOLDER;
        use crate::wasm::mir::lower::LowerOpts;
        let (mut m, mut h) = module_with_helpers();
        let sig = m.signatures.push(SignatureData {
            params: vec![Type::I32, Type::I32],
            returns: vec![Type::I32],
        });
        let census = stub(&mut m, sig, true, "night_runtime_census");
        h.census = Some(census);
        let mm = crate::mir::parse(src).expect("parse");
        let opts = LowerOpts {
            exit_census: true,
            ..Default::default()
        };
        let body = lower_mir_opts(&mut m, h, &mm, opts)
            .expect("the body lowers")
            .body;
        fn spell(body: &waffle::FunctionBody, v: Value) -> String {
            let (op, args) = match &body.values[body.resolve_alias(v)] {
                waffle::ValueDef::Operator(op, args, _) => (op, &body.arg_pool[*args]),
                waffle::ValueDef::BlockParam(_, k, _) => return format!("p{k}"),
                _ => return "?".into(),
            };
            let a = |k: usize| spell(body, args[k]);
            match op {
                Operator::I32Const { value } if *value == IC_WAY_ADDR_PLACEHOLDER => "site".into(),
                Operator::I32Const { value } => value.to_string(),
                Operator::I64Const { value } => format!("{value:#x}"),
                Operator::I32Load { memory } => format!("load+{}({})", memory.offset, a(0)),
                Operator::I32WrapI64 => match &body.values[body.resolve_alias(args[0])] {
                    waffle::ValueDef::Operator(Operator::I64ShrU, hi, _) => {
                        format!("tag({})", spell(body, body.arg_pool[*hi][0]))
                    }
                    _ => format!("ptr({})", a(0)),
                },
                Operator::I32Add => format!("{} + {}", a(0), a(1)),
                Operator::I32Eq => format!("{} == {}", a(0), a(1)),
                _ => "?".into(),
            }
        }
        let calls = |b: Block| -> Vec<String> {
            let mut out = Vec::new();
            for &v in &body.blocks[b].insts {
                let waffle::ValueDef::Operator(Operator::Call { function_index }, args, _) =
                    &body.values[v]
                else {
                    continue;
                };
                if *function_index == census {
                    out.push(format!("census {}", spell(&body, body.arg_pool[*args][0])));
                } else if *function_index == h.check_private_field {
                    out.push("check".into());
                } else {
                    out.push("call".into());
                }
            }
            out
        };
        // What a block does besides reading memory.
        let writes = |b: Block| -> Vec<String> {
            let ops = body.blocks[b]
                .insts
                .iter()
                .filter_map(|&v| match &body.values[v] {
                    waffle::ValueDef::Operator(op, ..) => Some(op),
                    _ => None,
                });
            ops.filter(|op| {
                use waffle::SideEffect::{ReadMem, Trap};
                op.effects().iter().any(|e| !matches!(e, ReadMem | Trap))
            })
            .map(|op| op.to_string())
            .collect()
        };
        // A false edge's one path, up to the helper's call.
        let miss = |from: Block| -> String {
            let mut out = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            let mut at = from;
            loop {
                if !seen.insert(at) {
                    out.push("loop".to_string());
                    break;
                }
                let here = calls(at);
                let done = here.iter().any(|c| c == "check");
                out.extend(here);
                if done {
                    break;
                }
                match &body.blocks[at].terminator {
                    Terminator::Br { target } => at = target.block,
                    Terminator::CondBr { .. } => {
                        out.push("cond_br".to_string());
                        break;
                    }
                    _ => {
                        out.push("exit".to_string());
                        break;
                    }
                }
            }
            out.join(", ")
        };
        // (condition, true edge, false edge) of a block that branches on a
        // compare.
        let guard = |b: Block| -> Option<(String, Block, Block)> {
            let Terminator::CondBr {
                cond,
                if_true,
                if_false,
            } = &body.blocks[b].terminator
            else {
                return None;
            };
            let c = spell(&body, *cond);
            c.contains(" == ")
                .then_some((c, if_true.block, if_false.block))
        };
        let hook = format!(
            "load+0(load+0({HOST_PRIV_HOOK_ADDR_OFF})) == load+0({HOST_PRIV_HOOK_DEFAULT_OFF})"
        );
        let is_hook = |c: &str| {
            // Either order of either pair of offsets is a hook compare; the
            // test's expectation says which one is right.
            c.matches("load+0(load+0(").count() == 1 && c.matches("load+0(").count() == 3
        };
        let hooks: Vec<Block> = (body.blocks.iter())
            .filter(|&b| guard(b).is_some_and(|(c, ..)| is_hook(&c)))
            .collect();
        let [hook_block] = hooks[..] else {
            assert!(hooks.is_empty(), "one hook compare, {hook}: {hooks:?}");
            return Vec::new();
        };
        // Back from the hook compare: the branch whose true edge leads here
        // and whose false edge is a miss.
        let mut first = hook_block;
        'back: loop {
            for b in body.blocks.iter() {
                if let Some((_, t, f)) = guard(b) {
                    if t == first && b != first && miss(f).ends_with("check") {
                        first = b;
                        continue 'back;
                    }
                }
            }
            break;
        }
        let mut out = Vec::new();
        let mut at = first;
        while let Some((c, t, f)) = guard(at) {
            out.extend(writes(at));
            out.push(format!("{c} else {}", miss(f)));
            at = t;
        }
        out.extend(writes(at));
        let mut hit = Vec::new();
        match &body.blocks[at].terminator {
            Terminator::Br { target } => {
                hit.push("br".to_string());
                hit.extend(
                    (target.args.iter())
                        .map(|&v| spell(&body, v))
                        .filter(|s| !s.starts_with(['?', 'p'])),
                );
            }
            Terminator::CondBr { .. } => hit.push("cond_br".into()),
            _ => hit.push("exit".into()),
        }
        out.push(format!("hit: {}", hit.join(", ")));
        out
    }

    /// Spec 6.1, 6.2: the arm of a paired `ThrowHas` check. In this order,
    /// each with the counted helper call as its only way out on a miss:
    /// the receiver is an object and the key a symbol; the hook rule (the
    /// word at the address the runtime published at
    /// `HOST_PRIV_HOOK_ADDR_OFF` equals the default it published at
    /// `HOST_PRIV_HOOK_DEFAULT_OFF`; the helpers' base is 0, so the two
    /// offsets are the addresses); the row's old shape is the receiver's
    /// shape; the row's key is the key. Then `ok_clean` with the boxed
    /// `false`. The arm is read-only (6.2): from its first guard to that
    /// branch it stores nothing and calls nothing. An unpaired check has no
    /// hook compare.
    #[test]
    fn a_paired_check_answers_past_the_hook_and_row_guards() {
        use crate::region_shape::{HOST_PRIV_HOOK_ADDR_OFF, HOST_PRIV_HOOK_DEFAULT_OFF};
        use crate::wasm::mir::abi::{IC_TRANS_KEY, IC_TRANS_OLDSHAPE, IC_TRANS_ROW_OFF};
        let check = "  js.rt.checkprivatefield v1, v2 0, 3 -> ok_clean b1(v5: val{boolean}), ok_dirty b1(v5: val{boolean}), err b9\n";
        let paired = format!(
            "{check}b1(v5: val{{boolean}}):
  js.rt.initelem v1, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  return v1
"
        );
        let slow = "census 97, check";
        let row = format!("site + {IC_TRANS_ROW_OFF}");
        let want = [
            format!("tag(p1) == {TAG_OBJECT} else {slow}"),
            format!("tag(p2) == {TAG_SYMBOL} else {slow}"),
            format!(
                "load+0(load+0({HOST_PRIV_HOOK_ADDR_OFF})) == load+0({HOST_PRIV_HOOK_DEFAULT_OFF}) else {slow}"
            ),
            format!("load+{IC_TRANS_OLDSHAPE}({row}) == load+{SHAPE_OFFSET}(ptr(p1)) else {slow}"),
            format!("load+{IC_TRANS_KEY}({row}) == ptr(p2) else {slow}"),
            format!("hit: br, {:#x}", TAG_BOOLEAN << 32),
        ];
        assert_eq!(check_arm_guards(&check_mir(&paired)), want);
        let unpaired = format!("{check}b1(v5: val{{boolean}}):\n  return v1\n");
        assert_eq!(check_arm_guards(&check_mir(&unpaired)), [""; 0]);
    }

    /// `ThrowHasNot` (condition 1) and `OnlyCheckRhs` (condition 2) checks
    /// have no arm and no census record, also where a hidden define on the
    /// same receiver and key follows: the helper's call alone, and the only
    /// row addresses and slow-call counts are the two defines' own.
    #[test]
    fn other_private_checks_lower_to_the_helper_alone() {
        let blocks = "  js.rt.checkprivatefield v1, v2 1, 3 -> ok_clean b1(v5: val{boolean}), ok_dirty b1(v5: val{boolean}), err b9
b1(v5: val{boolean}):
  js.rt.initelem v1, v2, v4 1 -> ok_clean b2, ok_dirty b2, err b9
b2:
  js.rt.checkprivatefield v1, v3 2, 3 -> ok_clean b3(v6: val{boolean}), ok_dirty b3(v6: val{boolean}), err b9
b3(v6: val{boolean}):
  js.rt.initelem v1, v3, v4 1 -> ok_clean b4, ok_dirty b4, err b9
b4:
  return v1
";
        let got = lower_checks(&check_mir(blocks));
        assert_eq!(got.check_blocks, [["check"], ["check"]]);
        assert_eq!(got.slow_counts, 2, "the two defines' own");
        assert_eq!(got.define_sites.len(), 2);
        assert_eq!(got.row_sites, got.define_sites, "the two defines' own");
    }

    /// A hidden define with the immediates `imm` (its attrs, then its hint)
    /// in a module with the layouts `layouts`.
    fn hinted_define_mir(layouts: &str, imm: &str) -> crate::mir::Module {
        crate::mir::parse(&format!(
            "module {{
{layouts}
}}
func @s1 (formals=3, locals=0, depths={{0:0}}) {{
  root entry b0
b0(v0: obj{{Function(s1)}}, v1: val, v2: val, v3: val, v4: val):
  js.rt.initelem v1, v2, v4 {imm} -> ok_clean b1, ok_dirty b1, err b9
b1:
  return v1
b9:
  v5 = const.val dead
  exit.throw pc=0 this=v5 args=[v5, v5, v5] locals=[] rval=v5 stack=[]
}}
"
        ))
        .expect("the MIR parses")
    }

    /// Spec 5.2: the hint's fact about the module is checked by the
    /// lowering. A hint that names an entry of a row that is not a private
    /// name's slot, a layout the module lacks, an entry the class word has
    /// no bit for, or a layout with no early key is rejected, and so is any
    /// hint on a define that is not hidden (only a hidden define has the
    /// arm that checks one), whatever made the MIR.
    #[test]
    fn a_hint_the_module_does_not_bear_out_is_rejected() {
        let (mut m, h) = module_with_helpers();
        let rows = "  layout L3 = { a: val{int32}, priv, b: val{int32} }
  layout L4095 = { priv, a: val{int32} }";
        let mut failures = Vec::new();
        for (imm, why) in [
            ("1, entry L3, 0", "is not a private name's slot"),
            ("1, entry L9, 1", "names no layout"),
            ("1, entry L3, 16", "is past the class word's field bits"),
            ("1, entry L4095, 0", "has no early key"),
            // A hint the module bears out, on a define that is not hidden.
            ("0, entry L3, 1", "is not a hidden define"),
            ("2, entry L3, 1", "is not a hidden define"),
        ] {
            let mm = hinted_define_mir(rows, imm);
            match lower_mir_into(&mut m, h, &mm) {
                Ok(_) => failures.push(format!("`{imm}` was lowered")),
                Err(e) if !(e.contains("js.rt.initelem's hint") && e.contains(why)) => {
                    failures.push(format!("`{imm}` was rejected with: {e}"))
                }
                Err(_) => {}
            }
        }
        // The control: the same body with a hint the module bears out, and
        // with none.
        for imm in ["1, entry L3, 1", "1"] {
            if let Err(e) = lower_mir_into(&mut m, h, &hinted_define_mir(rows, imm)) {
                failures.push(format!("`{imm}` was rejected with: {e}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Where a body defines each value of the form `op(x, c)` with `x`
    /// matching `inner` and `c` the constant `konst`: positions in the
    /// body's value order, which is the order of emission.
    fn positions_of(
        body: &waffle::FunctionBody,
        op: Operator,
        inner: impl Fn(&waffle::ValueDef) -> bool,
        konst: u32,
    ) -> Vec<usize> {
        let mut out = Vec::new();
        for (at, (_, def)) in body.values.entries().enumerate() {
            let waffle::ValueDef::Operator(o, args, _) = def else {
                continue;
            };
            let args = &body.arg_pool[*args];
            if *o == op
                && args.len() == 2
                && inner(&body.values[body.resolve_alias(args[0])])
                && i32_const(body, args[1]) == Some(konst)
            {
                out.push(at);
            }
        }
        out
    }

    /// What the arm of a hidden define with the immediates `imm` holds, in
    /// a module whose layout L3 is `[a, priv, b]`: the constants its word is
    /// compared with under the second case's mask and under the first's;
    /// where it computes `(w & !RANGES) | 1 << 1`; where it forms the
    /// address of its value store (the object plus the row's slot offset).
    fn define_arm_shape(imm: &str) -> (Vec<u32>, Vec<u32>, [Vec<usize>; 2]) {
        use crate::wasm::mir::abi::{
            CLASS_WORD_CLOSED, CLASS_WORD_RANGES, CLASS_WORD_SENTINEL, CLASS_WORD_SLOTS,
            IC_TRANS_SLOTOFF,
        };
        let (mut m, h) = module_with_helpers();
        let rows = "  layout L3 = { a: val{int32}, priv, b: val{int32} }";
        let body =
            lower_mir_into(&mut m, h, &hinted_define_mir(rows, imm)).expect("the body lowers");
        let slot_load = |d: &waffle::ValueDef| {
            matches!(
                d,
                waffle::ValueDef::Operator(Operator::I32Load { memory }, ..)
                    if memory.offset == IC_TRANS_SLOTOFF
            )
        };
        let and_keep = |d: &waffle::ValueDef| {
            let waffle::ValueDef::Operator(Operator::I32And, args, _) = d else {
                return false;
            };
            i32_const(&body, body.arg_pool[*args][1]) == Some(!CLASS_WORD_RANGES)
        };
        let mut stores = Vec::new();
        for (at, (_, def)) in body.values.entries().enumerate() {
            if let waffle::ValueDef::Operator(Operator::I32Add, args, _) = def {
                if slot_load(&body.values[body.resolve_alias(body.arg_pool[*args][1])]) {
                    stores.push(at);
                }
            }
        }
        (
            masked_eq_consts(&body, CLASS_WORD_SENTINEL | KEY_FIELD | CLASS_WORD_SLOTS),
            masked_eq_consts(
                &body,
                CLASS_WORD_SLOTS | CLASS_WORD_CLOSED | CLASS_WORD_RANGES,
            ),
            [
                positions_of(&body, Operator::I32Or, and_keep, 1 << 1),
                stores,
            ],
        )
    }

    /// Spec 5.4, on a field that is not last (JavaScript cannot read the
    /// word between two inlined fields): a define hinted `(K, 1)` of a
    /// three-entry row has the second case of the class-word rule, with
    /// K's own key under the mask `SENTINEL | KEY_FIELD | SLOTS` and the
    /// update `(w & !RANGES) | 1 << 1`; a define without the hint has the
    /// first case only. Emitted constants, not behaviour.
    #[test]
    fn a_hinted_define_lowers_the_second_word_case() {
        use crate::wasm::mir::abi::{CLASS_WORD_SENTINEL, CLASS_WORD_SLOTS, EARLY_KEY_SHIFT};
        let key = crate::wasm::mir::stamp::early_key(3).unwrap();
        let (keyed, first, [update, stores]) = define_arm_shape("1, entry L3, 1");
        assert_eq!(
            hex_list(&keyed),
            hex_list(&[CLASS_WORD_SENTINEL | (key << EARLY_KEY_SHIFT) | CLASS_WORD_SLOTS]),
            "the second case compares the word with K's key and SLOTS"
        );
        assert_eq!(update.len(), 1, "one update `(w & !RANGES) | 1 << 1`");
        assert_eq!(first, [0], "the first case is still there");
        assert_eq!(stores.len(), 2, "a value store for each case");
        let (keyed, first, [update, stores]) = define_arm_shape("1");
        assert_eq!((keyed.len(), update.len()), (0, 0), "no hint, no case");
        assert_eq!((first, stores.len()), (vec![0], 1));
    }

    /// The stores and helper calls around the slot guard of a hidden define
    /// (`define_slot_guard`): each list names its instructions in block
    /// order, a store as `i64.store+OFFSET(ADDRESS)` or
    /// `i32.store+OFFSET(ADDRESS)`. Only the stores into a cell are
    /// listed: `ptr` is the pointer unboxed from a value (`i32.wrap_i64`:
    /// the receiver, or the key), `ptr + row.slot_off` that plus the row's
    /// slot offset. A store at any other address (the frame's slots) is
    /// not one the helper could see on the object.
    #[derive(Debug, PartialEq)]
    struct SlotGuard {
        /// Conditional branches on `row.slot_off == entry 1's offset`.
        guards: usize,
        /// In the guard's block and every block that can reach it.
        before: Vec<String>,
        /// In every block the equal edge reaches.
        equal: Vec<String>,
        /// On the one path from the unequal edge, up to the first call of
        /// the helper: block by block through unconditional branches. A
        /// terminator of any other kind before the call ends the list with
        /// its name (`cond_br`, `exit`), and a block seen twice with
        /// `loop`: from there some path could leave without the call.
        unequal: Vec<String>,
    }

    /// The control flow of the arm of a hidden define with the immediates
    /// `imm`, in a module whose layout L3 is `[a, priv, b]`, seen from the
    /// one block that branches on the compare of the row's slot offset with
    /// entry 1's. Reads the body's blocks, their `i64.store` and
    /// `i32.store` instructions into a cell and the terminators'
    /// successors; a call of `night_runtime_init_elem` is listed as
    /// `helper`.
    fn define_slot_guard(imm: &str) -> SlotGuard {
        use crate::wasm::mir::abi::{FIXED_SLOTS_BASE, IC_TRANS_SLOTOFF};
        let (mut m, h) = module_with_helpers();
        let rows = "  layout L3 = { a: val{int32}, priv, b: val{int32} }";
        let body =
            lower_mir_into(&mut m, h, &hinted_define_mir(rows, imm)).expect("the body lowers");
        let def = |v: Value| &body.values[body.resolve_alias(v)];
        let slot_load = |v: Value| {
            matches!(
                def(v),
                waffle::ValueDef::Operator(Operator::I32Load { memory }, ..)
                    if memory.offset == IC_TRANS_SLOTOFF
            )
        };
        let unboxed =
            |v: Value| matches!(def(v), waffle::ValueDef::Operator(Operator::I32WrapI64, ..));
        // A store's address, if it is in a cell.
        let cell = |v: Value| -> Option<&'static str> {
            match def(v) {
                _ if unboxed(v) => Some("ptr"),
                waffle::ValueDef::Operator(Operator::I32Add, a, _)
                    if unboxed(body.arg_pool[*a][0]) =>
                {
                    Some(match slot_load(body.arg_pool[*a][1]) {
                        true => "ptr + row.slot_off",
                        false => "ptr + ?",
                    })
                }
                _ => None,
            }
        };
        // One instruction of a block, if it is a store into a cell or the
        // helper's call.
        let event = |v: Value| -> Option<String> {
            let waffle::ValueDef::Operator(op, args, _) = &body.values[v] else {
                return None;
            };
            let args = &body.arg_pool[*args];
            match op {
                Operator::I64Store { memory } => {
                    cell(args[0]).map(|at| format!("i64.store+{}({at})", memory.offset))
                }
                Operator::I32Store { memory } => {
                    cell(args[0]).map(|at| format!("i32.store+{}({at})", memory.offset))
                }
                Operator::Call { function_index } if *function_index == h.init_elem => {
                    Some("helper".into())
                }
                _ => None,
            }
        };
        let succs = |b: Block| {
            let mut out = Vec::new();
            body.blocks[b].terminator.visit_successors(|s| out.push(s));
            out
        };
        // The blocks `from` reaches, itself included, in block order.
        let reach = |from: Block| {
            let mut seen = std::collections::BTreeSet::from([from]);
            let mut work = vec![from];
            while let Some(b) = work.pop() {
                for s in succs(b) {
                    if seen.insert(s) {
                        work.push(s);
                    }
                }
            }
            seen
        };
        let events = |blocks: &std::collections::BTreeSet<Block>| -> Vec<String> {
            (blocks.iter())
                .flat_map(|&b| body.blocks[b].insts.iter().filter_map(|&v| event(v)))
                .collect()
        };
        let mut guards = Vec::new();
        for (b, data) in body.blocks.entries() {
            let Terminator::CondBr {
                cond,
                if_true,
                if_false,
            } = &data.terminator
            else {
                continue;
            };
            let waffle::ValueDef::Operator(Operator::I32Eq, args, _) = def(*cond) else {
                continue;
            };
            let args = &body.arg_pool[*args];
            if slot_load(args[0]) && i32_const(&body, args[1]) == Some(FIXED_SLOTS_BASE + 8) {
                guards.push((b, if_true.block, if_false.block));
            }
        }
        let Some(&(guard, eq, ne)) = guards.first() else {
            return SlotGuard {
                guards: 0,
                before: Vec::new(),
                equal: Vec::new(),
                unequal: Vec::new(),
            };
        };
        let before: std::collections::BTreeSet<Block> = (body.blocks.iter())
            .filter(|&b| reach(b).contains(&guard))
            .collect();
        // The unequal edge: follow its one path to the helper's call and
        // stop there, inside the call's block. The set of blocks the edge
        // reaches would not do: a second way out of it, past the call,
        // adds no event to such a list.
        let mut unequal = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut at = ne;
        'path: loop {
            if !seen.insert(at) {
                unequal.push("loop".to_string());
                break;
            }
            for e in body.blocks[at].insts.iter().filter_map(|&v| event(v)) {
                let helper = e == "helper";
                unequal.push(e);
                if helper {
                    break 'path;
                }
            }
            match &body.blocks[at].terminator {
                Terminator::Br { target } => at = target.block,
                Terminator::CondBr { .. } => {
                    unequal.push("cond_br".to_string());
                    break;
                }
                _ => {
                    unequal.push("exit".to_string());
                    break;
                }
            }
        }
        SlotGuard {
            guards: guards.len(),
            before: events(&before),
            equal: events(&reach(eq)),
            unequal,
        }
    }

    /// Spec 5.4: the second case needs the slot. The hinted define compares
    /// the row's slot offset with entry 1's (`FIXED_SLOTS_BASE + 8 * 1`)
    /// and branches on it: the equal edge reaches the second case's three
    /// stores (the value at the row's slot, the shape, the class word) and
    /// never the helper; the unequal edge has one path, through
    /// unconditional branches only, and it reaches the helper's call with
    /// no store into a cell on the way (so a mismatch cannot finish without
    /// the define); and none comes before the branch. (No JavaScript
    /// reaches a slot that disagrees with a hint that was kept, so this is
    /// the only check of the mismatch path.)
    #[test]
    fn a_hinted_define_stores_only_past_the_slot_guards_equal_edge() {
        use crate::wasm::mir::abi::{OBJ_CLASS_IDX_OFFSET, SHAPE_OFFSET};
        let got = define_slot_guard("1, entry L3, 1");
        let want = SlotGuard {
            guards: 1,
            before: vec![],
            equal: vec![
                "i64.store+0(ptr + row.slot_off)".to_string(),
                format!("i32.store+{SHAPE_OFFSET}(ptr)"),
                format!("i32.store+{OBJ_CLASS_IDX_OFFSET}(ptr)"),
            ],
            unequal: vec!["helper".to_string()],
        };
        assert_eq!(got, want);
        assert_eq!(
            define_slot_guard("1").guards,
            0,
            "a define without the hint has no slot guard"
        );
    }

    /// Evidence for `tests/jit-test/night/private-define-word-range.js`,
    /// not a red test (it passes before the arm's second case exists): the
    /// word a `new` allocates for a `[P, a]` layout with a range claim on
    /// `a` has RANGES, which is what the private define's helper path
    /// clears and the arm must clear too; without the claim it has not.
    #[test]
    fn alloc_word_of_a_ranged_row_has_ranges() {
        use crate::wasm::mir::abi::{CLASS_WORD_RANGES, CLASS_WORD_SENTINEL, CLASS_WORD_SLOTS};
        let (_, helpers) = module_with_helpers();
        let claim = Some(crate::opsem::ValueRange::new(0, 7));
        let ranged = alloc_word_with(helpers, 3, vec![None, claim]);
        let plain = alloc_word_with(helpers, 3, vec![None, None]);
        assert_eq!(ranged, plain | CLASS_WORD_RANGES, "{ranged:x} {plain:x}");
        assert_eq!(plain & CLASS_WORD_RANGES, 0, "{plain:x}");
        let live = CLASS_WORD_SENTINEL | CLASS_WORD_SLOTS;
        assert_eq!(ranged & live, live, "{ranged:x}");
    }

    /// One MIR function whose body is `op` on `this`.
    fn one_op_mir(op: &str) -> crate::mir::Module {
        crate::mir::parse(&format!(
            "func @s1 (formals=0, locals=0, depths={{0:0}}) {{
  root entry b0
b0(v0: obj{{Function(s1)}}, v1: val):
  {op}
  return v1
}}
"
        ))
        .expect("parse")
    }

    /// `ctor.stamp` (or `ctor.publish` when `exact`) of the layout with
    /// early key `k`, lowered into `m`: its keyed arms and its stores.
    fn lowered_stamp(
        m: &mut Module<'static>,
        h: Helpers,
        exact: bool,
        k: u32,
    ) -> (Vec<u32>, usize) {
        let op = if exact { "ctor.publish" } else { "ctor.stamp" };
        let mm = one_op_mir(&format!("{op} v1 {}, 1, 131072", k - 1));
        let body = lower_mir_into(m, h, &mm).expect("lower");
        (masked_eq_consts(&body, KEY_FIELD), i32_stores(&body))
    }

    /// `restamp` of the layout with early key `target` whose prefixes have
    /// the early keys `prefixes` (0: none), lowered into `m`: its keyed
    /// arms.
    fn lowered_restamp(
        m: &mut Module<'static>,
        h: Helpers,
        mm: &mut crate::mir::Module,
        target: u32,
        prefixes: [u32; 4],
    ) -> Vec<u32> {
        let [p1, p2, p3, p4] = prefixes;
        mm.restamps = vec![[target - 1, 1, 0x2_0000, p1, p2, p3, p4]];
        let body = lower_mir_into(m, h, mm).expect("lower");
        masked_eq_consts(&body, KEY_FIELD)
    }

    /// The allocation word of a `new` whose callee is the constructor of
    /// the layout with early key `k`.
    fn alloc_word_of(helpers: Helpers, k: u32) -> u32 {
        alloc_word_with(helpers, k, vec![None])
    }

    /// The same, for a row with these range claims.
    fn alloc_word_with(
        helpers: Helpers,
        k: u32,
        ranges: Vec<Option<crate::opsem::ValueRange>>,
    ) -> u32 {
        let source = Source {
            objects: Vec::new(),
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        let sid = ScriptId::new(0);
        let mut stamp_ctors = HashMap::default();
        stamp_ctors.insert(
            sid,
            StampCtorIn {
                cell_addr: 0,
                layout_id: k - 1,
                fields: Vec::new(),
                masks: vec![Claim::NONE],
                ranges,
                prefix_keys: Vec::new(),
                ext_bound: 0,
                closable: false,
                own_key_only: false,
            },
        );
        let ctx = TranslateCtx {
            stamp_ctors_in: &stamp_ctors,
            ..empty_ctx(helpers, &source, &opts)
        };
        crate::wasm::mir::stamp::construct_alloc_word(
            &ctx,
            Some(sid),
            crate::ids::Site::from_raw(1, 0),
        )
    }

    /// Site 1 (characterization: it checks the range today): the
    /// allocation word carries the early key only when it fits.
    #[test]
    fn early_key_alloc_word() {
        const KEYLESS: u32 = 0x8002_0000;
        let (_, helpers) = module_with_helpers();
        let mut failures = Vec::new();
        let got = alloc_word_of(helpers, K_OK);
        if got != 0xBFFE_0000 {
            failures.push(format!("alloc k={K_OK:x}: got {got:x}, want bffe0000"));
        }
        for k in K_BAD {
            let got = alloc_word_of(helpers, k);
            if got != KEYLESS {
                failures.push(format!("alloc k={k:x}: got {got:x}, want {KEYLESS:x}"));
            }
        }
        let bad: Vec<u32> = (0x1000..=0x7FFF)
            .filter(|&k| alloc_word_of(helpers, k) != KEYLESS)
            .collect();
        if let Some(&first) = bad.first() {
            failures.push(format!(
                "alloc every k: {} of 28672 fail, first k={first:x} got {:x}",
                bad.len(),
                alloc_word_of(helpers, first)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Site 2: `ctor.stamp` keeps only its keyless arm for a layout with
    /// no early key; `ctor.publish` (exact) emits no arm and no store.
    #[test]
    fn early_key_inline_stamp() {
        let (mut m, h) = module_with_helpers();
        let mut failures = Vec::new();
        let mut want = |op: &str, k: u32, got: (Vec<u32>, usize), arms: &[u32], stores: usize| {
            if got.0 != arms || got.1 != stores {
                failures.push(format!(
                    "{op} k={k:x}: got {}, {} store(s), want {}, {stores} store(s)",
                    hex_list(&got.0),
                    got.1,
                    hex_list(arms)
                ));
            }
        };
        let s = lowered_stamp(&mut m, h, false, K_OK);
        want("ctor.stamp", K_OK, s, &[0, 0x3FFC_0000], 1);
        let p = lowered_stamp(&mut m, h, true, K_OK);
        want("ctor.publish", K_OK, p, &[0x3FFC_0000], 1);
        for k in K_BAD {
            let s = lowered_stamp(&mut m, h, false, k);
            want("ctor.stamp", k, s, &[0], 1);
            let p = lowered_stamp(&mut m, h, true, k);
            want("ctor.publish", k, p, &[], 0);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Site 4: the inline restamp's one keyed arm is the target's, through
    /// the early-key rule (an unrepresentable one is dropped, not
    /// shifted); a prefix's key never has an arm, since its advance is the
    /// helper's, which checks the slots' names (issue #83).
    #[test]
    fn early_key_inline_restamp() {
        let (mut m, h) = module_with_helpers();
        let mut mm = one_op_mir("restamp v1 0");
        let mut failures = Vec::new();
        let mut want = |what: String, got: Vec<u32>, arms: &[u32]| {
            if got != arms {
                failures.push(format!(
                    "{what}: got {}, want {}",
                    hex_list(&got),
                    hex_list(arms)
                ));
            }
        };
        let got = lowered_restamp(&mut m, h, &mut mm, K_OK, [2, 0, 0, 0]);
        want(format!("restamp k={K_OK:x}"), got, &[0, 0x3FFC_0000]);
        // (a) prefixes, representable or not: no arm (not `0xC_0000`, and
        // not key 1's `0x4_0000`).
        let got = lowered_restamp(&mut m, h, &mut mm, 5, [0x4001, 3, 0, 0]);
        want("restamp k=5 prefix 4001".into(), got, &[0, 0x14_0000]);
        // (b) an unrepresentable target: only the keyless term stays.
        for k in K_BAD {
            let got = lowered_restamp(&mut m, h, &mut mm, k, [2, 0, 0, 0]);
            want(format!("restamp k={k:x}"), got, &[0]);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The property behind the samples, for every unrepresentable `k` up
    /// to `0x7FFF`: the input id contributes no keyed arm, and what remains
    /// is checked positively. One function per op, so each is attributable.
    #[test]
    fn early_key_every_k_lowering() {
        const NAMED: [u32; 5] = [0x4000, 0x4001, 0x6000, 0x6001, 0x7FFF];
        let (mut m, h) = module_with_helpers();
        let mut mm = one_op_mir("restamp v1 0");
        let mut failures = Vec::new();
        let mut report = |op: &str, got: &dyn Fn(u32) -> String, bad: Vec<u32>| {
            if let Some(&first) = bad.first() {
                failures.push(format!(
                    "{op}: {} of 28672 fail, first k={first:x} got {}",
                    bad.len(),
                    got(first)
                ));
                for k in NAMED {
                    failures.push(format!("{op} k={k:x}: got {}", got(k)));
                }
            }
        };
        let mut stamp = Vec::new();
        let mut publish = Vec::new();
        let mut restamp = Vec::new();
        let mut seen = std::collections::BTreeMap::new();
        for k in 0x1000..=0x7FFFu32 {
            let s = lowered_stamp(&mut m, h, false, k);
            let p = lowered_stamp(&mut m, h, true, k);
            let r = lowered_restamp(&mut m, h, &mut mm, k, [2, 0, 0, 0]);
            if s != (vec![0], 1) {
                stamp.push(k);
            }
            if p != (vec![], 0) {
                publish.push(k);
            }
            if r != [0] {
                restamp.push(k);
            }
            if NAMED.contains(&k)
                || [stamp.first(), publish.first(), restamp.first()].contains(&Some(&k))
            {
                seen.insert(k, (s, p, r));
            }
        }
        let fmt = |v: &(Vec<u32>, usize)| format!("{}, {} store(s)", hex_list(&v.0), v.1);
        report("ctor.stamp", &|k| fmt(&seen[&k].0), stamp);
        report("ctor.publish", &|k| fmt(&seen[&k].1), publish);
        report("restamp", &|k| hex_list(&seen[&k].2), restamp);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// `function C() { this.a = 1 }` built through the builder's entry
    /// point as the standalone constructor of the layout with early key
    /// `k`: the printed module, and whether it has a layout row for the id.
    fn built_standalone_ctor(
        h: Helpers,
        source: &Source,
        opts: &Options,
        names: &Names,
        s: &Script,
        a: NameId,
        k: u32,
        prop_sites: &HashMap<Site, PropSiteIn>,
    ) -> (String, bool) {
        let sid = ScriptId::new(0);
        let mut stamp_ctors = HashMap::default();
        stamp_ctors.insert(
            sid,
            StampCtorIn {
                cell_addr: 0,
                layout_id: k - 1,
                fields: vec![a],
                masks: vec![Claim::NONE],
                ranges: vec![None],
                prefix_keys: Vec::new(),
                ext_bound: 0,
                closable: false,
                own_key_only: false,
            },
        );
        let ctx = TranslateCtx {
            stamp_ctors_in: &stamp_ctors,
            prop_sites_in: prop_sites,
            ..empty_ctx(h, source, opts)
        };
        let (mut mm, f) =
            crate::wasm::mir::build::build(&ctx, names, sid, s, false).expect("build");
        let row = mm.layouts.contains_key(&crate::ids::LayoutKey::new(k - 1));
        mm.funcs.push(f);
        (crate::mir::print::print_module(&mm), row)
    }

    /// Site 5: a standalone constructor's `this` is hinted as under
    /// construction (and so guarded with `guard.ctor`, its adds
    /// `init_field`s) only for a layout with an early key.
    #[test]
    fn early_key_standalone_hint() {
        const CTOR: [&str; 4] = [
            "guard.ctor",
            "init_field",
            "constructing(",
            "publish_layout",
        ];
        let (_, h) = module_with_helpers();
        let source = Source {
            objects: vec![SourceObject::String(JsString::from("a"))],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        let mut names = Names::default();
        let a = names.intern_str("a");
        // FunctionThis; One; StrictSetProp "a"; Pop; RetRval
        let code = vec![
            op_byte(JSOp::FunctionThis),
            op_byte(JSOp::One),
            op_byte(JSOp::StrictSetProp),
            0,
            0,
            0,
            0,
            op_byte(JSOp::Pop),
            op_byte(JSOp::RetRval),
        ];
        let mut s = script(code, 0);
        s.gcthings = vec![SourceObjectId::new(0)];
        let none = HashMap::default();
        let build = |k: u32| built_standalone_ctor(h, &source, &opts, &names, &s, a, k, &none);
        // What is wrong with the build for an unrepresentable `k`.
        let wrong = |k: u32| -> Option<String> {
            let (text, row) = build(k);
            let mut why = Vec::new();
            let emitted: Vec<&str> = CTOR.iter().copied().filter(|w| text.contains(w)).collect();
            if !emitted.is_empty() {
                why.push(format!("{} emitted", emitted.join(", ")));
            }
            if !text.contains("ctor.stamp v") {
                why.push("no ctor.stamp".to_string());
            }
            if row {
                why.push(format!("a layout row L{}", k - 1));
            }
            (!why.is_empty()).then(|| why.join("; "))
        };
        let mut failures = Vec::new();
        let (text, _) = build(K_OK);
        for want in ["guard.ctor v", "init_field", "constructing("] {
            if !text.contains(want) {
                failures.push(format!("standalone hint k={K_OK:#x}: no {want}"));
            }
        }
        for k in K_BAD {
            if let Some(why) = wrong(k) {
                failures.push(format!("standalone hint k={k:#x}: {why}"));
            }
        }
        let bad: Vec<u32> = (0x1000..=0x7FFFu32)
            .filter(|&k| wrong(k).is_some())
            .collect();
        if let Some(&first) = bad.first() {
            failures.push(format!(
                "standalone hint every k: {} of 28672 fail, first k={first:#x}: {}",
                bad.len(),
                wrong(first).unwrap()
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// A `guard.ctor` of layout `id` on an unboxed `this`.
    fn guard_ctor_mir(id: u32) -> crate::mir::Module {
        crate::mir::parse(&format!(
            "func @s1 (formals=0, locals=0, depths={{0:0}}) {{
  root entry b0
b0(v0: obj{{Function(s1)}}, v1: val):
  guard.unbox.obj v1 -> ok b1(v2: obj), fail b9
b1(v2: obj):
  guard.ctor v2 L{id}, 0 -> ok b2(v3: obj{{L{id} slots constructing(0)}}), fail b9
b2(v3: obj{{L{id} slots constructing(0)}}):
  return v1
b9:
  exit pc=0 this=v1 args=[] locals=[] rval=v1 stack=[]
}}
"
        ))
        .expect("parse")
    }

    /// Site 3: `guard.ctor` of a layout with no early key is refused with a
    /// `BUG:` error (the strict coverage gate fails on it), never lowered.
    #[test]
    fn early_key_guard_ctor() {
        /// Sentinel, key field, SLOTS and the 16 field bits.
        const MASK: u32 = 0xBFFE_FFFF;
        const REFUSAL: &str = "BUG: guard.ctor of a layout with no early key";
        let outcome = |m: &mut Module<'static>, h: Helpers, k: u32| -> Option<String> {
            match lower_mir_into(m, h, &guard_ctor_mir(k - 1)) {
                Ok(body) => Some(format!(
                    "lowered, comparand {}",
                    hex_list(&masked_eq_consts(&body, MASK))
                )),
                Err(e) if e == REFUSAL => None,
                Err(e) => Some(format!("error {e:?}")),
            }
        };
        let (mut m, mut h) = module_with_helpers();
        let mut failures = Vec::new();
        match lower_mir_into(&mut m, h, &guard_ctor_mir(K_OK - 1)) {
            Ok(body) => {
                let c = masked_eq_consts(&body, MASK);
                if c != [0xBFFE_0000] {
                    failures.push(format!(
                        "guard.ctor k={K_OK:#x}: comparand {}, want [bffe0000]",
                        hex_list(&c)
                    ));
                }
            }
            Err(e) => failures.push(format!("guard.ctor k={K_OK:#x}: error {e:?}")),
        }
        for k in K_BAD {
            if let Some(o) = outcome(&mut m, h, k) {
                failures.push(format!("guard.ctor k={k:#x} {o}"));
            }
        }
        let (mut n, mut first) = (0, None);
        for (i, k) in (0x1000..=0x7FFFu32).enumerate() {
            // A fresh module every 1,024 values (a failed lowering may
            // leave the shared one with stray functions).
            if i % 1024 == 0 {
                (m, h) = module_with_helpers();
            }
            if let Some(o) = outcome(&mut m, h, k) {
                n += 1;
                first.get_or_insert((k, o));
            }
        }
        if let Some((k, o)) = first {
            failures.push(format!(
                "guard.ctor every k: {n} of 28672 fail, first k={k:#x} {o}"
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The words of a layout-wire fixture (`tests/fixtures/layout-wire/`):
    /// a C array body, which `tests/runtime/layout_table_test.cpp` includes
    /// and hands to the runtime's parser.
    fn wire_fixture(text: &str) -> Vec<u32> {
        text.lines()
            .map(|l| l.split("//").next().unwrap())
            .flat_map(|l| l.split(','))
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| match w.strip_prefix("0x") {
                Some(h) => u32::from_str_radix(h, 16),
                None => w.parse(),
            })
            .map(|w| w.expect("a fixture word"))
            .collect()
    }

    /// A layout environment whose table is `rows`, in layout id order.
    fn env_of(rows: &[Vec<NameId>]) -> crate::wasm::EnvLayout {
        let mut env = crate::wasm::EnvLayout {
            layout_mode: 2 | crate::wasm::LAYOUT_ANY_TYPES,
            ..Default::default()
        };
        for (i, row) in rows.iter().enumerate() {
            let key = crate::ids::LayoutKey::new(u32::try_from(i).unwrap());
            env.layout_ctors.push(key);
            env.likely_class_layouts.insert(key, row.clone());
        }
        env
    }

    /// `env`'s layout table serialized as the producers do, as words, with
    /// the atom table it filled. The table is whole words.
    fn wire_of(env: &crate::wasm::EnvLayout, names: Names) -> (Vec<u32>, AtomTable) {
        let mut atoms = AtomTable::new(names);
        let bytes = crate::wasm::serialize_layout_table(env, &mut atoms);
        let chunks = bytes.chunks_exact(4);
        assert!(
            chunks.remainder().is_empty(),
            "the serialized table is {} bytes, not whole words",
            bytes.len()
        );
        let words = chunks
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        (words, atoms)
    }

    /// The fixture's text for `words`, printed when a wire test fails.
    fn wire_text(words: &[u32]) -> String {
        let mut out = format!("{:#x}, {},\n", words[0], words[1]);
        let mut at = 2;
        while at < words.len() {
            let n = words[at] as usize;
            let row: Vec<String> = words[at..at + 2 + 2 * n]
                .iter()
                .map(|w| format!("{w:#x}"))
                .collect();
            out.push_str(&format!("{},\n", row.join(", ")));
            at += 2 + 2 * n;
        }
        out
    }

    /// The rows of a serialized table: (entries, bound).
    fn wire_rows(words: &[u32]) -> Vec<(Vec<u32>, u32)> {
        let mut rows = vec![];
        let mut at = 2;
        for _ in 0..words[1] {
            let n = words[at] as usize;
            rows.push((words[at + 1..at + 1 + n].to_vec(), words[at + 1 + n]));
            at += 2 + 2 * n;
        }
        assert_eq!(at, words.len());
        rows
    }

    /// The bound of every row of one table (an empty row, two equal rows, a
    /// three-deep chain): `EnvLayout::ext_len`, the serialized bound, and
    /// the fixture the runtime's recomputation accepts
    /// (`wire_named_rows_accepted`, layout_table_test.cpp) agree.
    #[test]
    fn ext_len_and_the_serialized_bound_agree_on_named_rows() {
        let mut names = Names::default();
        let [a, b, c, x, d, e] = ["a", "b", "c", "x", "d", "e"].map(|n| names.intern_str(n));
        let rows: Vec<Vec<NameId>> = vec![
            vec![],
            vec![a],
            vec![a, b],
            vec![a, b, c],
            vec![a, b],
            vec![a, x],
            vec![d],
            vec![d, e],
        ];
        // Per row: the length of the longest row it is a prefix of.
        let want: [usize; 8] = [3, 3, 3, 3, 3, 2, 2, 2];
        let env = env_of(&rows);
        let (words, _) = wire_of(&env, names);
        let wire = wire_rows(&words);
        let mut failures = vec![];
        for (i, &key) in env.layout_ctors.iter().enumerate() {
            let len = env.ext_len(key);
            if len != want[i] {
                failures.push(format!("row {i}: ext_len {len}, want {}", want[i]));
            }
            let bound = FIXED_SLOTS_BASE + 8 * want[i] as u32;
            if wire[i].1 != bound {
                failures.push(format!(
                    "row {i}: serialized bound {}, want {bound}",
                    wire[i].1
                ));
            }
        }
        let fixture = wire_fixture(include_str!(
            "../../../tests/fixtures/layout-wire/named-rows.inc"
        ));
        if words != fixture {
            failures.push(format!(
                "the table is not the fixture:\n{}",
                wire_text(&words)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// D4: distinct private bindings have distinct wire values, so the
    /// prefix relation and the bounds over the serialized values are the
    /// compiler's; no private id is an atom. The table is the fixture the
    /// runtime's parser accepts (`wire_private_rows_accepted`).
    #[test]
    fn private_ids_on_the_wire() {
        let mut names = Names::default();
        let [a, b, c] = ["a", "b", "c"].map(|n| names.intern_str(n));
        // Q is interned first, so its id is the smaller one: the wire
        // numbers by first use in the table (P is k 0), not by id.
        let q = names.intern_private(9, 2);
        let p = names.intern_private(7, 2);
        let texts = [names.lossy(p), names.lossy(q)];
        // The unrelated row is the longer one: with P and Q collapsed to
        // one value, [P] would be a prefix of it and its bound would grow.
        let rows = vec![vec![p], vec![p, a], vec![q, b, c], vec![a, q]];
        let (words, atoms) = wire_of(&env_of(&rows), names);
        let wire = wire_rows(&words);
        const O: u32 = crate::wasm::LAYOUT_OPAQUE;
        let mut failures = vec![];
        let entries: Vec<&[u32]> = wire.iter().map(|r| r.0.as_slice()).collect();
        if entries != [&[O][..], &[O, 0], &[O | 1, 1, 2], &[0, O | 1]] {
            failures.push(format!("entries {entries:x?}"));
        }
        let bounds: Vec<u32> = wire.iter().map(|r| r.1).collect();
        if bounds != [32, 32, 40, 32] {
            failures.push(format!("bounds {bounds:?}"));
        }
        let prefix = |a: &[u32], b: &[u32]| a.len() <= b.len() && b[..a.len()] == *a;
        if !prefix(entries[0], entries[1]) || prefix(entries[0], entries[2]) {
            failures.push("[P] is not a prefix of exactly [P, a] on the wire".to_string());
        }
        let emitted: Vec<String> = atoms.emitted_names().map(|n| n.to_string()).collect();
        if emitted != ["a", "b", "c"] || texts.iter().any(|t| emitted.contains(t)) {
            failures.push(format!("atoms {emitted:?}"));
        }
        let fixture = wire_fixture(include_str!(
            "../../../tests/fixtures/layout-wire/private-rows.inc"
        ));
        if words != fixture {
            failures.push(format!(
                "the table is not the fixture:\n{}",
                wire_text(&words)
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// No claim rides an opaque entry onto the wire.
    #[test]
    #[should_panic(expected = "an opaque entry carries no claim")]
    fn private_id_with_a_claim_is_refused_on_the_wire() {
        let mut names = Names::default();
        let p = names.intern_private(7, 2);
        let mut env = env_of(&[vec![p]]);
        env.layout_field_types_tx.insert(
            env.layout_ctors[0].stamp(),
            [(p, Claim::of_prims(crate::opsem::PRIM_INT32))]
                .into_iter()
                .collect(),
        );
        crate::wasm::serialize_layout_table(&env, &mut AtomTable::new(names));
    }

    /// A private id never gets an atom id.
    #[test]
    #[should_panic(expected = "a private name is never an atom")]
    fn private_id_is_never_an_atom() {
        let mut names = Names::default();
        let p = names.intern_private(7, 2);
        AtomTable::new(names).intern(p);
    }

    /// A constructor whose row is one private id gets an opaque slot, and
    /// no public store resolves to it: not by its name (the id's dump
    /// text), and not through a typed site that names the slot (the
    /// typed-site writer). The controls are the same build with the public
    /// name in the row, and the same typed site on a layout whose slot 0
    /// nothing describes.
    #[test]
    fn public_name_does_not_resolve_an_opaque_slot() {
        let (_, h) = module_with_helpers();
        let mut names = Names::default();
        let p = names.intern_private(7, 2);
        let text = names.lossy(p);
        let public = names.intern_str(&text);
        let source = Source {
            objects: vec![SourceObject::String(JsString::from(text.as_str()))],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        };
        let opts = Options::default();
        // FunctionThis; One; StrictSetProp "#7.2"; Pop; RetRval
        let code = vec![
            op_byte(JSOp::FunctionThis),
            op_byte(JSOp::One),
            op_byte(JSOp::StrictSetProp),
            0,
            0,
            0,
            0,
            op_byte(JSOp::Pop),
            op_byte(JSOp::RetRval),
        ];
        let mut s = script(code, 0);
        s.gcthings = vec![SourceObjectId::new(0)];
        // A typed site at the store (pc 2): slot 0 of layout `id` is the
        // stored name.
        let typed = |id: u32| {
            let mut m = HashMap::default();
            m.insert(
                Site::new(ScriptId::new(0), Pc::new(2)),
                PropSiteIn {
                    cell_addr: 0,
                    slot: 0,
                    layout_id: id,
                    hi_layout_id: id,
                    claim: Claim::NONE,
                    range: None,
                    shallow_possible: false,
                },
            );
            m
        };
        let untyped = HashMap::default();
        let build = |n: NameId, sites: &HashMap<Site, PropSiteIn>| {
            built_standalone_ctor(h, &source, &opts, &names, &s, n, K_OK, sites).0
        };
        // The slots of layout `id` in a printed module.
        let layout = |m: &str, id: u32| {
            let head = format!("layout L{id} = ");
            m.lines()
                .find_map(|l| l.trim().strip_prefix(&head))
                .map(str::to_string)
        };
        let own = K_OK - 1;
        let mut failures = Vec::new();
        let named = build(public, &untyped);
        if !named.contains("init_field") || layout(&named, own).is_none_or(|l| l.contains("priv")) {
            failures.push(format!("control, the public row:\n{named}"));
        }
        let opaque = build(p, &untyped);
        if opaque.contains("init_field") {
            failures.push("the public store is an init_field of the opaque slot".to_string());
        }
        if layout(&opaque, own).as_deref() != Some("{ priv }") {
            failures.push(format!(
                "the layout is {:?}, not {{ priv }}",
                layout(&opaque, own)
            ));
        }
        let elsewhere = build(p, &typed(7));
        if layout(&elsewhere, 7).is_none_or(|l| !l.contains(": val")) {
            failures.push(format!(
                "control, the typed site on a free slot wrote {:?}",
                layout(&elsewhere, 7)
            ));
        }
        if !elsewhere.contains("store_field") {
            failures.push(format!(
                "control, the typed site on a free slot emitted no store_field:\n{elsewhere}"
            ));
        }
        let on_opaque = build(p, &typed(own));
        if layout(&on_opaque, own).as_deref() != Some("{ priv }") {
            failures.push(format!(
                "the typed site described the opaque slot: {:?}",
                layout(&on_opaque, own)
            ));
        }
        if on_opaque.contains("store_field") {
            failures.push(format!(
                "the typed site on the opaque slot emitted a store_field:\n{on_opaque}"
            ));
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
