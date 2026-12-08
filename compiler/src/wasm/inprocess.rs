//! In-process AOT batch compilation: build a fresh module whose engine
//! helpers are function imports, translate the Source tree into defined
//! bodies, and carve those bodies into wasm-jit-runner function blobs
//! (`0x60 functype ++ code-entry body`, no size prefix). The runner
//! reassembles them with the extern imports at function indices
//! `0..nextern` and blob `i` at `nextern + i`, and appends blob `i` to the
//! live funcref table at `table_base + i`, where the reservation callback
//! chooses `table_base` once all functions exist -- both index spaces match this
//! module by construction, so call/const immediates are correct as
//! emitted. All region addresses come from a caller-supplied allocator
//! (two calls: the fixed layout region, then the post-translation prop-IC/
//! cell region + string-literal blob); zero-initialized memory means
//! every cell is unarmed, so the caller must return zeroed (calloc-style),
//! 8-aligned allocations.

use waffle::entity::EntityRef;
use waffle::{
    Export, ExportKind, Func, FuncDecl, FunctionBody, Import, ImportKind, MemoryData, Module,
    Operator, SignatureData, TableData, Type, ValueDef,
};

use super::{
    layout_env, patch_const, resolve_helpers, serialize_atom_table, serialize_fuse_table,
    serialize_global_binding_table, serialize_layout_table, serialize_regex_table, translate,
    translate_all, HelperPrebuilt, TranslateOut,
};
use crate::env_regions::{RegionWords, ABI_VERSION, ENV_DESC_HEADER_WORDS, REGION_COUNT};
use crate::options::Options;
use crate::source::{Source, SourceObjectId};
use rustc_hash::FxHashMap as HashMap;

/// One engine helper the batch imports: its name, the live funcref-table
/// index of the C function (what the runner resolves the import from), and
/// its signature.
pub struct HelperImportSpec {
    pub name: String,
    pub sig: SignatureData,
    pub table_index: u32,
}

/// The built batch. `blobs[i]` is runner blob `i` (function index
/// `nextern + i`, predicted table index `table_base + i`); `scripts` maps
/// each compiled script's source id to its blob position; `env_desc` is the
/// serialized environment descriptor (see `ENV_DESC_WORDS`).
pub struct InprocOut {
    pub blobs: Vec<Vec<u8>>,
    pub table_base: u32,
    pub extern_table_indices: Vec<u32>,
    pub extern_sigs: Vec<SignatureData>,
    pub scripts: Vec<(u32, u32)>,
    pub env_desc: Vec<u8>,
    pub module: Option<Vec<u8>>,
}

/// env_desc layout (the engine side is `NightEnvDescHeaderWords` and
/// `NIGHT_ENV_REGIONS` in runtime/NightEnv.h): a header of
/// `ENV_DESC_HEADER_WORDS` little-endian u32 words --
///   0 abi_version   1 region_count
///   2 strlit_off    3 strlit_len    4 strlit_addr (copy dest; 0 = none)
/// -- then `REGION_COUNT` region words in `RegionWords` order, then the
/// serialized tables.
///
/// `strlit_off` and every `RegionKind::Table` region word are byte offsets
/// into the env_desc buffer, which the reader rebases onto the buffer's
/// address; `Addr` words are absolute linear-memory addresses inside the
/// caller-allocated regions and `Len` words are byte lengths. (The snapshot
/// flow's region table has no offsets: there every word is already
/// absolute.)
pub const ENV_DESC_WORDS: usize = ENV_DESC_HEADER_WORDS + REGION_COUNT;

/// Parse a helper signature string: `<ret>(<params>)` with one char per
/// type -- `i` = i32, `j` = i64, `f` = f32, `d` = f64, and `v` (return
/// position only) = void.
pub fn parse_sig_str(s: &str) -> Result<SignatureData, String> {
    let ty = |c: u8| -> Result<Type, String> {
        match c {
            b'i' => Ok(Type::I32),
            b'j' => Ok(Type::I64),
            b'f' => Ok(Type::F32),
            b'd' => Ok(Type::F64),
            _ => Err(format!("bad type char `{}` in sig `{s}`", c as char)),
        }
    };
    let b = s.as_bytes();
    if b.len() < 3 || b[1] != b'(' || b[b.len() - 1] != b')' {
        return Err(format!("malformed sig string `{s}`"));
    }
    let returns = if b[0] == b'v' {
        vec![]
    } else {
        vec![ty(b[0])?]
    };
    let params = b[2..b.len() - 1]
        .iter()
        .map(|&c| ty(c))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SignatureData { params, returns })
}

fn write_leb_u32(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn valtype_byte(v: wasmparser::ValType) -> Result<u8, String> {
    match v {
        wasmparser::ValType::I32 => Ok(0x7F),
        wasmparser::ValType::I64 => Ok(0x7E),
        wasmparser::ValType::F32 => Ok(0x7D),
        wasmparser::ValType::F64 => Ok(0x7C),
        other => Err(format!("unsupported blob valtype {other:?}")),
    }
}

/// Carve the emitted module's defined functions into runner blobs.
fn carve_blobs(bytes: &[u8], n_imports: usize) -> Result<Vec<Vec<u8>>, String> {
    use wasmparser::{Parser, Payload};
    let mut types: Vec<wasmparser::FuncType> = Vec::new();
    let mut func_types: Vec<u32> = Vec::new();
    let mut n_func_imports = 0usize;
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        match payload.map_err(|e| format!("parse emitted batch: {e}"))? {
            Payload::TypeSection(reader) => {
                for rec_group in reader {
                    for ty in rec_group
                        .map_err(|e| format!("type section: {e}"))?
                        .into_types()
                    {
                        match &ty.composite_type.inner {
                            wasmparser::CompositeInnerType::Func(fty) => types.push(fty.clone()),
                            _ => return Err("non-function type in emitted batch".to_string()),
                        }
                    }
                }
            }
            Payload::ImportSection(reader) => {
                let is_func = |ty: &wasmparser::TypeRef| {
                    matches!(
                        ty,
                        wasmparser::TypeRef::Func(_) | wasmparser::TypeRef::FuncExact(_)
                    )
                };
                for imports in reader {
                    match imports.map_err(|e| format!("import section: {e}"))? {
                        wasmparser::Imports::Single(_, import) => {
                            if is_func(&import.ty) {
                                n_func_imports += 1;
                            }
                        }
                        wasmparser::Imports::Compact1 { items, .. } => {
                            for item in items {
                                let item = item.map_err(|e| format!("import section: {e}"))?;
                                if is_func(&item.ty) {
                                    n_func_imports += 1;
                                }
                            }
                        }
                        wasmparser::Imports::Compact2 { ty, names, .. } => {
                            if is_func(&ty) {
                                n_func_imports += names.count() as usize;
                            }
                        }
                    }
                }
            }
            Payload::FunctionSection(reader) => {
                for sig_idx in reader {
                    func_types.push(sig_idx.map_err(|e| format!("function section: {e}"))?);
                }
            }
            Payload::CodeSectionEntry(body) => {
                let i = blobs.len();
                let ty_idx = *func_types
                    .get(i)
                    .ok_or_else(|| "code entry without function entry".to_string())?;
                let fty = types
                    .get(ty_idx as usize)
                    .ok_or_else(|| "function type out of range".to_string())?;
                let mut blob = vec![0x60u8];
                write_leb_u32(&mut blob, fty.params().len() as u32);
                for &p in fty.params() {
                    blob.push(valtype_byte(p)?);
                }
                write_leb_u32(&mut blob, fty.results().len() as u32);
                for &r in fty.results() {
                    blob.push(valtype_byte(r)?);
                }
                blob.extend_from_slice(&bytes[body.range()]);
                blobs.push(blob);
            }
            _ => {}
        }
    }
    if n_func_imports != n_imports {
        return Err(format!(
            "emitted batch has {n_func_imports} function imports, expected {n_imports}"
        ));
    }
    if blobs.len() != func_types.len() {
        return Err("code/function section length mismatch".to_string());
    }
    Ok(blobs)
}

/// Defined functions pushed before `translate_all` runs; the funcref table is
/// pre-padded past them so every table-placed function's index is exactly
/// `table_base + blob position`.
const PRE_BODIES: u32 = 11;

pub fn build_inprocess_batch(
    source: &Source,
    root_id: SourceObjectId,
    opts: &Options,
    helper_specs: &[HelperImportSpec],
    skip: &rustc_hash::FxHashSet<u32>,
    reserve: &mut dyn FnMut(u32) -> Result<u32, String>,
    alloc: &mut dyn FnMut(u32) -> Result<u32, String>,
) -> Result<InprocOut, String> {
    let mut m = Module::empty();
    let mem = m.memories.push(MemoryData {
        initial_pages: 1,
        maximum_pages: None,
        segments: Vec::new(),
    });
    let mut by_name: HashMap<&str, Func> = HashMap::default();
    for spec in helper_specs {
        let sig = m.signatures.push(spec.sig.clone());
        let f = m.funcs.push(FuncDecl::Import(sig, spec.name.clone()));
        m.imports.push(Import {
            module: "env".to_string(),
            name: spec.name.clone(),
            kind: ImportKind::Func(f),
        });
        if by_name.insert(spec.name.as_str(), f).is_some() {
            return Err(format!("duplicate helper `{}`", spec.name));
        }
    }
    let n_imports = helper_specs.len();
    // translate_all resolves the optional regex case-insensitive helper via
    // an export lookup; alias the import as an export.
    if let Some(&f) = by_name.get("night_runtime_regex_ci_compare") {
        m.exports.push(Export {
            name: "night_runtime_regex_ci_compare".to_string(),
            kind: ExportKind::Func(f),
        });
    }

    // Size the fixed region with a base-0 layout (sizes are base-invariant),
    // then lay out for real at the allocated base.
    let fixed_size = layout_env(source, root_id, 0, opts)?.prop_ic_base;
    let arena_base = alloc(fixed_size)?;
    if arena_base == 0 || arena_base % 8 != 0 {
        return Err(format!("bad fixed-region base {arena_base:#x}"));
    }
    let mut env = layout_env(source, root_id, arena_base, opts)?;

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
    // The runner's reassembled type section is [extern types 0..nextern,
    // blob types nextern..]; `call_indirect` immediates reference this
    // signature index, so it must land at nextern and blob 0 (the stub
    // below) must carry this functype for the immediate to stay
    // structurally correct.
    if night_abi_sig.index() != n_imports {
        return Err("ABI signature index misaligned".to_string());
    }

    let indirect_table = m.tables.push(TableData {
        ty: Type::FuncRef,
        initial: u64::from(PRE_BODIES),
        max: None,
        func_elements: Some(vec![Func::invalid(); PRE_BODIES as usize]),
    });

    let direct_call_stub = {
        let mut body = FunctionBody::new(&m, night_abi_sig);
        let entry = body.entry;
        let i32_ty = body.single_type_list(Type::I32);
        let one = body.add_value(ValueDef::Operator(
            Operator::I32Const { value: 1 },
            Default::default(),
            i32_ty,
        ));
        body.append_to_block(entry, one);
        body.set_terminator(entry, waffle::Terminator::Return { values: vec![one] });
        m.funcs.push(FuncDecl::Body(
            night_abi_sig,
            "night_direct_stub".to_string(),
            body,
        ))
    };
    let (ta_get_poly, ta_set_poly) =
        translate::build_ta_poly_helpers(&mut m, mem, env.ta_class_base);
    let ic_get_poly =
        translate::build_ic_get_helper(&mut m, mem, env.mega_get_base, env.strlit_slot);
    let call_classify = super::build_call_classify_helper(&mut m, mem, env.fn_class_slot);
    let elem_append_check =
        super::build_elem_append_helper(&mut m, mem, env.append_cache_base, opts.instrument.guards);
    let ic_set_cold = super::build_ic_set_cold_helper(&mut m, mem, env.mega_set_base);
    let (elem_mega_get, elem_mega_set_probe) =
        super::build_elem_mega_helpers(&mut m, mem, env.mega_get_base, env.mega_set_base);
    if direct_call_stub.index() != n_imports
        || elem_append_check.index() != n_imports + 5
        || ic_set_cold.index() != n_imports + 6
        || elem_mega_get.index() != n_imports + 7
        || elem_mega_set_probe.index() != n_imports + 8
    {
        return Err("pre-body function indices misaligned".to_string());
    }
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
    let direct_call_stub2 = {
        let mut body = FunctionBody::new(&m, night_abi_sig2);
        let entry = body.entry;
        let i32_ty = body.single_type_list(Type::I32);
        let one = body.add_value(ValueDef::Operator(
            Operator::I32Const { value: 1 },
            Default::default(),
            i32_ty,
        ));
        body.append_to_block(entry, one);
        let zero = body.add_value(ValueDef::Operator(
            Operator::I32Const { value: 0 },
            Default::default(),
            i32_ty,
        ));
        body.append_to_block(entry, zero);
        body.set_terminator(
            entry,
            waffle::Terminator::Return {
                values: vec![one, zero],
            },
        );
        m.funcs.push(FuncDecl::Body(
            night_abi_sig2,
            "night_direct_stub2".to_string(),
            body,
        ))
    };
    // The AOT regex matchers' functype, carried by an inert stub (the
    // matchers themselves are blobs anywhere): MIR's regexp arm's
    // `call_indirect` immediate.
    let regex_matcher_sig = m.signatures.push(SignatureData {
        params: vec![Type::I32; 6],
        returns: vec![Type::I32],
    });
    let regex_stub = {
        let mut body = FunctionBody::new(&m, regex_matcher_sig);
        let entry = body.entry;
        let i32_ty = body.single_type_list(Type::I32);
        // Not a status the arm takes as "no match".
        let retry = body.add_value(ValueDef::Operator(
            Operator::I32Const { value: 2 },
            Default::default(),
            i32_ty,
        ));
        body.append_to_block(entry, retry);
        body.set_terminator(
            entry,
            waffle::Terminator::Return {
                values: vec![retry],
            },
        );
        m.funcs.push(FuncDecl::Body(
            regex_matcher_sig,
            "night_regex_stub".to_string(),
            body,
        ))
    };
    if direct_call_stub2.index() != n_imports + PRE_BODIES as usize - 2
        || regex_stub.index() != n_imports + PRE_BODIES as usize - 1
        || regex_matcher_sig.index() != n_imports + PRE_BODIES as usize - 1
    {
        return Err("pre-body function count misaligned".to_string());
    }

    let helpers = resolve_helpers(
        &mut m,
        &mut |_, name| {
            by_name
                .get(name)
                .copied()
                .ok_or_else(|| format!("in-process helper `{name}` not provided"))
        },
        HelperPrebuilt {
            mem,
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
            direct_call_stub2,
            regex_matcher_sig,
        },
        env.helper_bases(),
    )?;

    let mut strlit_addr: u32 = 0;
    // The string table moves from the analysis output to the translator here.
    let names = std::mem::take(&mut env.facts.names);
    let out = translate_all(
        &mut m,
        source,
        root_id,
        opts,
        helpers,
        &env,
        names,
        mem,
        &mut |id| skip.contains(&id.id()),
        &mut |id, index| {
            if let Some((_, sh_name)) = source.selfhosted.iter().find(|(sid, _)| *sid == id) {
                log::trace!(
                    "night: compiled selfhosted script#{} ({sh_name}) -> logical table[{index}]",
                    id.id()
                );
            }
        },
        &mut |cells_total, strlit_len| {
            let cells_padded = if strlit_len > 0 {
                cells_total.next_multiple_of(8)
            } else {
                cells_total
            };
            let base = alloc(cells_padded + strlit_len)?;
            if base == 0 || base % 8 != 0 {
                return Err(format!("bad post-region base {base:#x}"));
            }
            if strlit_len > 0 {
                strlit_addr = base + cells_padded;
            }
            Ok(base)
        },
        Some(reserve),
    )?;
    let TranslateOut {
        mut atoms,
        table_base,
        source_id_to_func: _,
        source_id_to_table_func,
        sid_to_index,
        strlit_patches,
        regex_entries,
        prop_ic_base,
        prop_ic_size,
        call_cells_base,
        call_cells_size,
        alloc_cells_base,
        alloc_cells_size,
        intrinsic_cells_base,
        intrinsic_cells_size,
        ctor_nslots_base: _,
        ctor_nslots_size: _,
    } = out;

    let strlit_blob = atoms.strlit_blob().to_vec();
    patch_const(&mut m, strlit_patches, strlit_addr, 1);

    // Interned before the atom table serializes (the ids must be in it).
    let layout_bytes = serialize_layout_table(&env, &mut atoms);
    for &(name, _) in &env.fused_list {
        atoms.intern(name);
    }
    let atom_bytes = serialize_atom_table(&atoms);
    let gbind_bytes =
        serialize_global_binding_table(&atoms.names, &env.syn_gname_names, &env.binding_preds);
    let fuse_bytes = serialize_fuse_table(&env, &mut atoms);
    let regex_bytes = serialize_regex_table(&regex_entries);

    let mut body = Vec::new();
    let mut place = |bytes: &[u8]| -> (u32, u32) {
        let off = ENV_DESC_WORDS * 4 + body.len();
        body.extend_from_slice(bytes);
        (
            u32::try_from(off).unwrap(),
            u32::try_from(bytes.len()).unwrap(),
        )
    };
    // Placement order is the buffer's byte order; the wire order is
    // RegionWords'.
    let (atom_off, atom_len) = place(&atom_bytes);
    let (gbind_off, gbind_len) = place(&gbind_bytes);
    let (layout_off, layout_len) = place(&layout_bytes);
    let (fuse_off, fuse_len) = place(&fuse_bytes);
    let (regex_off, regex_len) = place(&regex_bytes);
    let (strlit_off, strlit_len) = place(&strlit_blob);
    let regions = RegionWords {
        atomPtr: atom_off,
        atomLen: atom_len,
        gbindPtr: gbind_off,
        gbindLen: gbind_len,
        layoutPtr: layout_off,
        layoutLen: layout_len,
        fusePtr: fuse_off,
        fuseLen: fuse_len,
        regexPtr: regex_off,
        regexLen: regex_len,
        gslotsPtr: env.global_slots_base,
        propicPtr: u32::try_from(prop_ic_base).unwrap(),
        propicLen: u32::try_from(prop_ic_size).unwrap(),
        propicGenPtr: env.prop_ic_gen_base,
        layoutCellsPtr: env.this_cells_base,
        callCellsPtr: u32::try_from(call_cells_base).unwrap(),
        callCellsLen: u32::try_from(call_cells_size).unwrap(),
        allocCellsPtr: u32::try_from(alloc_cells_base).unwrap(),
        allocCellsLen: u32::try_from(alloc_cells_size).unwrap(),
        intrinsicCellsPtr: u32::try_from(intrinsic_cells_base).unwrap(),
        intrinsicCellsLen: u32::try_from(intrinsic_cells_size).unwrap(),
        fuseCellsPtr: env.gname_fuse_base,
        megaGetPtr: env.mega_get_base,
        megaSetPtr: env.mega_set_base,
        mathNativesPtr: env.math_natives_base,
        appendCachePtr: env.append_cache_base,
        accessorCachePtr: env.accessor_cache_base,
        methodCellsPtr: env.method_cells_base,
        methodCellsLen: env.method_cells_len,
        layoutCellsLen: super::layout_cells_len(env.layout_ctors.len()),
    };

    let mut header = [0u32; ENV_DESC_WORDS];
    header[0] = ABI_VERSION;
    header[1] = u32::try_from(REGION_COUNT).unwrap();
    header[2] = strlit_off;
    header[3] = strlit_len;
    header[4] = strlit_addr;
    header[ENV_DESC_HEADER_WORDS..].copy_from_slice(&regions.to_words());
    let mut env_desc = Vec::with_capacity(ENV_DESC_WORDS * 4 + body.len());
    for w in header {
        env_desc.extend_from_slice(&w.to_le_bytes());
    }
    env_desc.extend_from_slice(&body);

    let bytes = m
        .to_wasm_bytes()
        .map_err(|e| format!("serialize in-process batch: {e}"))?;
    let blobs = carve_blobs(&bytes, n_imports)?;
    if opts.diagnostics.stats {
        let mut sizes: Vec<(usize, usize)> = blobs
            .iter()
            .map(Vec::len)
            .enumerate()
            .map(|(i, n)| (n, i))
            .collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        crate::diag_line!(
            "night: batch module {} bytes, {} blobs, largest {:?}",
            bytes.len(),
            blobs.len(),
            &sizes[..sizes.len().min(5)]
        );
    }

    let mut scripts: Vec<(u32, u32)> = Vec::new();
    for (&sid, &f) in &source_id_to_table_func {
        let blob_pos = u32::try_from(f.index() - n_imports).unwrap();
        let predicted = table_base + blob_pos;
        if sid_to_index.get(&sid) != Some(&predicted) {
            return Err(format!(
                "script#{sid}: table index {:?} != predicted {predicted}",
                sid_to_index.get(&sid)
            ));
        }
        scripts.push((sid, blob_pos));
    }
    scripts.sort_unstable();

    Ok(InprocOut {
        blobs,
        table_base,
        extern_table_indices: helper_specs.iter().map(|s| s.table_index).collect(),
        extern_sigs: helper_specs.iter().map(|s| s.sig.clone()).collect(),
        scripts,
        env_desc,
        module: None,
    })
}

#[cfg(test)]
pub(crate) fn toy_inproc_out() -> InprocOut {
    tests::toy_inproc_out()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::JSOp;
    use crate::source::SourceObject;

    /// The engine helpers, from the runtime's X-macro list (the one list the
    /// shell hands the compiler); `helper_lists_agree` ties it to the resolver.
    fn helper_names() -> Vec<&'static str> {
        include_str!("../../../runtime/NightHelperList.h")
            .match_indices("NIGHT_RUNTIME_HELPER(night_")
            .map(|(i, m)| {
                let rest = &include_str!("../../../runtime/NightHelperList.h")[i + m.len() - 6..];
                &rest[..rest.find(')').unwrap()]
            })
            .collect()
    }

    /// Signature strings for the helpers the toy batch's emitted code
    /// actually calls (validation checks call-site arg types against the
    /// import types); everything else gets a generic placeholder.
    fn sig_of(name: &str) -> &'static str {
        match name {
            "night_runtime_callee_night_target" => "j(j)",
            "night_runtime_add" => "i(iijj)",
            "night_runtime_concat" => "i(iijj)",
            "night_runtime_call" => "i(iiiii)",
            "night_runtime_call_iter" => "i(iiiii)",
            "night_runtime_native_dispatch" => "i(iiiii)",
            "night_runtime_env_setup" => "i(iii)",
            "night_runtime_global_decl_instantiation" => "i(ii)",
            "night_runtime_check_return" => "i(iij)",
            "night_runtime_builtin_object_cell" => "i(iiii)",
            "night_runtime_binding_value" => "j(ii)",
            _ => "i(ii)",
        }
    }

    fn toy_source() -> Source {
        // GetArg 0; One; Add; Return -- the leaf-add vertical slice.
        let code = vec![
            JSOp::GetArg as u16 as u8,
            0,
            0,
            JSOp::One as u16 as u8,
            JSOp::Add as u16 as u8,
            JSOp::Return as u16 as u8,
        ];
        let script = crate::bytecode::Script {
            bytecode: code,
            addr: 0,
            gcthings: Vec::new(),
            resume_offsets: Vec::new(),
            try_notes: Vec::new(),
            scope_notes: Vec::new(),
            body_scope: None,
            nargs: 1,
            is_generator_or_async: false,
            is_class_ctor: false,
            strict: true,
            has_mapped_args: false,
            pos: None,
        };
        Source {
            objects: vec![SourceObject::Script(script)],
            global_object: None,
            selfhosted: Vec::new(),
            regex_programs: Vec::new(),
        }
    }

    /// Runner-shaped wrap of [`crate::wasm::assemble::assemble_blobs`]:
    /// imports `e.iN`, exports `fN`. The type-index layout lives in the
    /// assembler, not in a second parser.
    fn runner_wrap(blobs: &[Vec<u8>], extern_sigs: &[SignatureData]) -> Vec<u8> {
        use wasm_encoder::{MemoryType, RefType, TableType};
        let n = extern_sigs.len();
        let wrap = crate::wasm::assemble::ModuleWrap {
            func_imports: (0..n).map(|i| ("e".to_string(), format!("i{i}"))).collect(),
            memory_module: "e".to_string(),
            memory_name: format!("i{n}"),
            memory: MemoryType {
                minimum: 0,
                maximum: None,
                memory64: false,
                shared: false,
                page_size_log2: None,
            },
            table_module: "e".to_string(),
            table_name: format!("i{}", n + 1),
            table: TableType {
                element_type: RefType::FUNCREF,
                table64: false,
                minimum: 0,
                maximum: None,
                shared: false,
            },
            export_names: (0..blobs.len()).map(|i| format!("f{i}")).collect(),
        };
        crate::wasm::assemble::assemble_blobs(blobs, extern_sigs, &wrap).expect("assemble")
    }

    pub(super) fn toy_inproc_out() -> InprocOut {
        build_toy().0
    }

    #[test]
    fn reservation_matches_emitted_blob_count() {
        let (out, _, reserved) = build_toy();
        assert_eq!(reserved as usize, out.blobs.len());
        assert_eq!(out.table_base, 5000);
    }

    /// The default pipeline emits the most blobs per script (MIR body,
    /// baseline companion, adapter); the exact reservation must still match.
    #[test]
    fn reservation_matches_mir_blob_count() {
        let (out, _, reserved) = build_toy_source(&toy_source(), crate::options::Pipeline::Mir);
        assert_eq!(reserved as usize, out.blobs.len());
    }

    fn build_toy() -> (InprocOut, usize, u32) {
        build_toy_source(&toy_source(), crate::options::Pipeline::Baseline)
    }

    fn build_toy_source(
        source: &Source,
        pipeline: crate::options::Pipeline,
    ) -> (InprocOut, usize, u32) {
        let specs: Vec<HelperImportSpec> = helper_names()
            .into_iter()
            .enumerate()
            .map(|(i, name)| HelperImportSpec {
                name: name.to_string(),
                sig: parse_sig_str(sig_of(name)).unwrap(),
                table_index: 100 + i as u32,
            })
            .collect();
        let mut n_allocs = 0usize;
        let mut reserved = 0;
        let mut bump = 0x1000_0000u32;
        let out = build_inprocess_batch(
            source,
            SourceObjectId::new(0),
            &Options {
                pipeline,
                ..Options::default()
            },
            &specs,
            &Default::default(),
            &mut |count| {
                assert_eq!(reserved, 0, "reserve called more than once");
                reserved = count;
                Ok(5000)
            },
            &mut |size| {
                n_allocs += 1;
                let base = bump;
                bump += size.next_multiple_of(8) + 64;
                Ok(base)
            },
        )
        .expect("build_inprocess_batch");
        (out, n_allocs, reserved)
    }

    // A compiled matcher needs 147's irregexp bytecode (159's is declined).
    #[cfg(feature = "ff147")]
    #[test]
    fn regex_matcher_uses_reserved_base_and_preserves_missing_variant() {
        let mut source = toy_source();
        source.regex_programs.push(crate::source::RegexProgramSrc {
            pattern: crate::ids::JsString::from_chars(vec![]),
            flags: 0,
            latin1_bytecode: vec![13, 0, 0, 0], // irregexp SUCCEED (empty pattern).
            twobyte_bytecode: vec![],
            num_registers: 2,
            pair_count: 1,
        });
        let (out, _, reserved) = build_toy_source(&source, crate::options::Pipeline::Baseline);
        assert_eq!(reserved as usize, out.blobs.len());
        let word = |i: usize| u32::from_le_bytes(out.env_desc[i..i + 4].try_into().unwrap());
        let field = crate::env_regions::REGION_NAMES
            .iter()
            .position(|&n| n == "regexPtr")
            .unwrap();
        let offset = word(4 * (ENV_DESC_HEADER_WORDS + field)) as usize;
        assert_eq!(word(offset), 1, "regex must actually compile");
        assert_eq!(word(offset + 8), out.table_base + reserved - 1);
        assert_eq!(word(offset + 12), 0, "absent twobyte matcher is a sentinel");
    }

    #[test]
    fn inproc_batch_builds_and_validates() {
        let (out, n_allocs, _) = build_toy();

        assert_eq!(n_allocs, 2, "allocator called exactly twice");
        assert_eq!(out.extern_table_indices.len(), helper_names().len());
        assert_eq!(out.extern_table_indices[0], 100);
        // stub + 2 TA poly helpers + stub2 precede the compiled script's
        // widened-ABI body (slot PRE_BODIES); the script's dispatched table
        // entry is its night_abi adapter, appended right after the body.
        assert_eq!(out.scripts, vec![(0, PRE_BODIES + 1)]);
        assert!(out.blobs.len() >= PRE_BODIES as usize + 2);
        // Blob 0 (the direct-call stub) carries the compiled-body ABI functype: the
        // runner's type section places it at index nextern, where the
        // emitted call_indirect immediates point.
        assert_eq!(
            &out.blobs[0][..10],
            &[0x60, 6, 0x7F, 0x7F, 0x7F, 0x7F, 0x7F, 0x7E, 0x01, 0x7F][..]
        );

        assert!(out.env_desc.len() >= ENV_DESC_WORDS * 4);
        let word =
            |i: usize| u32::from_le_bytes(out.env_desc[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!(word(0), ABI_VERSION);
        assert_eq!(word(1) as usize, REGION_COUNT);
        let region = |name: &str| {
            let i = crate::env_regions::REGION_NAMES
                .iter()
                .position(|&n| n == name)
                .unwrap();
            word(ENV_DESC_HEADER_WORDS + i)
        };
        // gslotsPtr is the fixed-region (first-allocation) base.
        assert_eq!(region("gslotsPtr"), 0x1000_0000);
        // layoutCellsLen covers one cell per serialized layout row (the
        // row-count word follows the flags word of the layout table).
        let layout_off = region("layoutPtr") as usize;
        let rows = u32::from_le_bytes(
            out.env_desc[layout_off + 4..layout_off + 8]
                .try_into()
                .unwrap(),
        );
        assert_eq!(
            region("layoutCellsLen"),
            crate::wasm::layout_cells_len(rows as usize)
        );
        // The strlit blob and every Table word (each followed by its Len)
        // stay inside the descriptor buffer.
        assert!((word(2) + word(3)) as usize <= out.env_desc.len());
        for (i, kind) in crate::env_regions::REGION_KINDS.iter().enumerate() {
            if *kind != crate::env_regions::RegionKind::Table {
                continue;
            }
            assert_eq!(
                crate::env_regions::REGION_KINDS[i + 1],
                crate::env_regions::RegionKind::Len
            );
            let (off, len) = (
                word(ENV_DESC_HEADER_WORDS + i),
                word(ENV_DESC_HEADER_WORDS + i + 1),
            );
            assert!((off + len) as usize <= out.env_desc.len());
        }

        let reassembled = runner_wrap(&out.blobs, &out.extern_sigs);
        wasmparser::validate(&reassembled).expect("reassembled batch validates");
    }

    #[test]
    fn layout_cells_len_is_one_cell_per_row() {
        use crate::wasm::layout_cells_len;
        assert_eq!(layout_cells_len(0), 0);
        assert_eq!(layout_cells_len(1), 8);
        assert_eq!(layout_cells_len(0x7FFE), 8 * 0x7FFE);
    }

    /// The runtime's X-macro (`NightHelperList.h`, which sizes the import
    /// table the shell hands the compiler) mirrors `resolve_helpers` (which
    /// pushes one import per helper, in order); the tests above read the
    /// header rather than keeping a copy. Lookup is by name, so a drift would
    /// not mis-bind, but the header documents that it mirrors the resolver.
    #[test]
    fn helper_lists_agree() {
        fn names(text: &str, prefix: &str) -> Vec<String> {
            text.match_indices(prefix)
                .map(|(i, _)| {
                    let rest = &text[i + prefix.len()..];
                    rest[..rest.find(['"', ')']).unwrap()].to_string()
                })
                .collect()
        }
        let header = names(
            include_str!("../../../runtime/NightHelperList.h"),
            "NIGHT_RUNTIME_HELPER(",
        );
        let header: Vec<String> = header
            .into_iter()
            .filter(|n| n.starts_with("night_"))
            .collect();
        let src = include_str!("mod.rs");
        let start = src.find("pub fn resolve_helpers(").unwrap();
        let body = &src[start..start + src[start..].find("\n}\n").unwrap()];
        let mut resolver = names(body, "resolve(m, \"");
        // The one helper `translate_all` resolves on its own.
        resolver.push("night_runtime_regex_ci_compare".to_string());
        assert_eq!(header, resolver, "NightHelperList.h vs resolve_helpers");
    }
}
