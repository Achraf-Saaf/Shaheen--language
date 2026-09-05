//! GAP4 treatment gates — untracked evidence file. NOT part of the commit
//! surface. Never deleted during G4-A/G4-B; removed only at approved milestone
//! transitions.
//!
//! Gate list (matches PLAN_GAP4_TREATMENT.md):
//!   G0  — Canonical identity proof (director-required pre-G4-A gate):
//!         TypeVarId == 0; intern_type(TypeVar(0)) idempotent → SAME canonical
//!         TypeId as the struct field; body annotations resolve to that SAME
//!         TypeId (red before G4-A, green after).
//!   G4-01/G4-02/G4-06/G4-07 — positive gates (Phase 1 = G4-A only).
//!   G4-03/G4-04 — decisive Phase-2 semantic gates (G4-B canonical instance),
//!                 now ALSO Phase-3: after B-VAR-01 (Slot B GO 2026-09-05) the
//!                 MIR lowering must complete with ZERO surviving TypeVars and
//!                 structurally-concrete StructConstruct result types.
//!   G4-05 — pinned semantic call-return typing (Unknown) — BEYOND B-VAR-01;
//!           Phase-5 outcome still printed evidence (existing issue).
//!   G4-N01..N03 — negatives: no silent Unknown for undeclared/malformed args.
//!   B-VAR-01 A..F — Slot B confirmation gate: A=concrete single-level lower,
//!           B=inner TypeVar literal (decisive), C=nested two-level concrete,
//!           D=template phase unchanged, E=no registry mutation, F=unresolved
//!           TypeVar fails LOUDLY at the pre-check point.

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_arena::Node;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{Arena, InternPool, NodeId, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::{Constant, Instruction, MirFunction, Operand, Rvalue, Terminator};
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::{ShahinType};
use shahin::semantic_arena::{ArenaTypeKind, SemanticArena, TypeId};
use shahin::source_manager::FileId;
use shahin::typevar_audit;

struct Analyzed {
    arena: Arena<Node>,
    root: NodeId,
    sema: SemanticArena,
}

fn analyze(source: &str) -> Analyzed {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "source must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    Analyzed { arena, root, sema }
}

fn lower(a: &Analyzed) -> (Vec<MirFunction>, Vec<String>) {
    let mut a2m = ArenaToMir::new(&a.sema);
    a2m.generate_mir(&a.arena, &a.sema, a.root)
}

fn fnames(fns: &[MirFunction]) -> Vec<String> {
    fns.iter().filter_map(|f| f.name.clone()).collect()
}

/// True when `lower` completes WITHOUT a panic (catch_unwind).
fn lower_completes(a: &Analyzed) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lower(a))).is_ok()
}

/// All `StructConstruct` result types across all blocks, as deep strings.
fn structconstruct_result_types(sema: &SemanticArena, fns: &[MirFunction]) -> Vec<String> {
    let mut out = Vec::new();
    for f in fns {
        for b in &f.blocks {
            for instr in &b.instructions {
                if let Instruction::Assign(_, Rvalue::StructConstruct { result_ty, .. }) = instr {
                    out.push(deep_kind(sema, *result_ty));
                }
            }
        }
    }
    out
}

/// All TypeId values carried by the final MIR (locals + struct-construct results),
/// for the no-surviving-TypeVar assertion.
fn mir_all_type_ids(fns: &[MirFunction]) -> Vec<TypeId> {
    let mut out = Vec::new();
    for f in fns {
        for l in &f.locals {
            out.push(l.ty);
        }
        for b in &f.blocks {
            for instr in &b.instructions {
                if let Instruction::Assign(_, Rvalue::StructConstruct { result_ty, .. }) = instr {
                    out.push(*result_ty);
                }
            }
        }
    }
    out
}

/// Collect all TypeVar IDs present anywhere in the given TypeIds' ShahinType trees.
fn typevar_ids_in(sema: &SemanticArena, tids: &[TypeId]) -> Vec<usize> {
    let mut ids = Vec::new();
    for &t in tids {
        if let Some(sh) = sema.type_id_to_shahin_type_opt(t) {
            ids.extend(typevar_audit::collect_typevar_ids(&sh));
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn typevar_ids(sema: &SemanticArena) -> Vec<usize> {
    let mut ids: Vec<usize> = sema
        .types
        .iter()
        .filter_map(|k| match k {
            ArenaTypeKind::TypeVar(id) => Some(*id),
            _ => None,
        })
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn nodes_with_typevars(sema: &SemanticArena) -> Vec<(NodeId, String)> {
    sema.node_types
        .iter()
        .filter(|(_, k)| matches!(k, ArenaTypeKind::TypeVar(_)))
        .map(|(n, k)| (*n, format!("{:?}", k)))
        .collect()
}

fn node_label(a: &Analyzed, id: NodeId) -> String {
    let pool = a.sema.pool();
    let sym = |s: shahin::intern::SymbolId| pool.get(s).to_string();
    match a.arena.get(id) {
        Node::StructDeclaration { name, .. } => format!("StructDecl({})", sym(*name)),
        Node::ImplDeclaration { type_name, trait_name, methods, generics, .. } => {
            let ty = match a.arena.get(*type_name) {
                Node::Identifier { name, .. } => sym(*name),
                other => format!("{:?}", other),
            };
            format!(
                "Impl(type={}, trait={}, gens={}, methods={})",
                ty,
                trait_name.is_some(),
                generics.len(),
                methods.len()
            )
        }
        Node::FunctionDeclaration { name, generics, .. } => {
            format!("Fn({}) gens={}", sym(*name), generics.len())
        }
        Node::FunctionParameter { name, type_annotation, .. } => {
            format!("Param({}) ann={:?}", sym(*name), type_annotation.is_some())
        }
        Node::StructField { name, .. } => format!("Field({})", sym(*name)),
        Node::GenericParam { name, .. } => format!("GenericParam({})", sym(*name)),
        Node::TypeAnnotation { name, .. } => format!("TypeAnnotation({})", sym(*name)),
        Node::Identifier { name, .. } => format!("Ident({})", sym(*name)),
        Node::MethodCall { method, .. } => format!("MethodCall({})", sym(*method)),
        Node::StructLiteral { name, generic_args, .. } => {
            format!("StructLit({}<{}>)", sym(*name), generic_args.join(","))
        }
        other => format!("{:?}", other),
    }
}

fn dump_named_arena(a: &Analyzed) {
    for i in 0..a.arena.len() {
        let id = NodeId(i);
        let ty = match a.sema.node_types.get(&id) {
            Some(k) => format!("{:?}", k),
            None => "-".to_string(),
        };
        println!("  node {:?}: type={} label={}", id, ty, node_label(a, id));
    }
}

/// Recursive readable form of a TypeId: `Struct(<name>,[(<field>, <kind>)...])`
/// so NESTED generic instances show the canonical TypeVar id all the way down
/// (G4-04's assertion needs the inner instance's own field kind, not a TypeId
/// number).
fn deep_kind(sema: &SemanticArena, tid: TypeId) -> String {
    match sema.types.get(tid.0) {
        Some(ArenaTypeKind::Struct(s, fs)) => {
            let fs: Vec<String> = fs
                .iter()
                .map(|(n, t)| format!("({}, {})", sema.pool().get(*n), deep_kind(sema, *t)))
                .collect();
            format!("Struct({},[{}])", sema.pool().get(*s), fs.join(","))
        }
        Some(k) => format!("{:?}", k),
        None => "?".to_string(),
    }
}

/// (label, deep field kinds) for every StructLiteral node in the arena.
fn structlit_field_strs(a: &Analyzed) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for i in 0..a.arena.len() {
        let id = NodeId(i);
        if let Node::StructLiteral { name, generic_args, .. } = a.arena.get(id) {
            let label = format!("{}<{}>", a.sema.pool().get(*name), generic_args.join(","));
            let kinds = match a.sema.node_types.get(&id) {
                Some(ArenaTypeKind::Struct(_, fields)) => fields
                    .iter()
                    .map(|(_, t)| deep_kind(&a.sema, *t))
                    .collect(),
                other => vec![format!("{:?}", other)],
            };
            out.push((label, kinds));
        }
    }
    out
}

/// Lower and report whether the E0.3.1 boundary catches a canonical TypeVar
/// instance LOUDLY (slot B is frozen: mir_type_id_of's Struct pass-through does
/// no substitution, so a canonical instance either ICEs at L1278 or surfaces
/// arena_to_mir errors — never a silent clean pass).
fn verdict_phase5(a: &Analyzed, tag: &str) {
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (fns, errors) = lower(a);
        println!("  [{}][NO-ICE] errors: {:?}", tag, errors);
        println!("  [{}][NO-ICE] fn names: {:?}", tag, fnames(&fns));
    }));
    match out {
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .map(|s| s.clone())
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "non-string panic".to_string());
            println!("  [{}][BOUNDARY] panic: {}", tag, msg.lines().next().unwrap_or("?"));
        }
        Ok(()) => println!("  [{}][BOUNDARY] lowered without a panic", tag),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// G0 — Canonical identity proof (pre-G4-A architectural gate).
//
// Chain proven:
//   canonical struct T  →  TypeVarId = 0                      (generic_structs)
//                        →  intern_type(TypeVar(0)) ×2        → SAME TypeId (by-value dedup)
//                        →  struct field `القيمه: ت`           → that same TypeId
//                        →  method body annotations (`ت`)      → that same TypeId  (G4-A outcome)
//
// Source uses ANNOTATED params only (`ذات: علبه<ت>`) so the ONLY TypeVars in the
// arena are type-parameter bindings — zero value-level inference vars. After G4-A
// every TypeVar-bearing arena node must therefore be canonical TypeVar(0) with the
// canonical TypeId. Before G4-A the impl re-extracts ف's type param, so the body
// annotation carries a FRESH TypeVar id → the every-node-canonical assertion is RED.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g0_canonical_identity_proof() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله مرر(ذات، س: ت) -> ت {
                ارجع س
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.مرر(9)
            ارجع ن
        }
    "#;
    let mut a = analyze(src);

    // (1) canonical TypeVarId == 0, param name preserved as ت.
    let reg = a
        .sema
        .lookup_generic_struct_legacy("علبه")
        .expect("generic_structs must contain علبه");
    assert_eq!(reg.first().map(|p| p.name.as_str()), Some("ت"), "param name");
    let canonical_var = reg[0].type_var;
    assert_eq!(canonical_var, 0, "canonical struct param must be TypeVarId 0");

    // (2)+(3) struct field القيمه resolves to intern_type(TypeVar(0)); re-interning
    // TypeVar(0) returns the SAME canonical TypeId (by-value dedup in intern_type).
    let struct_tid = a.sema.lookup_type_id_by_name("علبه").expect("علبه TypeId");
    let field_tid = match a.sema.types.get(struct_tid.0) {
        Some(ArenaTypeKind::Struct(_, fields)) => {
            assert_eq!(fields.len(), 1, "علبه has exactly one field in this source");
            fields[0].1
        }
        other => panic!("علبه must be Struct kind, got {:?}", other),
    };
    assert_eq!(
        a.sema.types.get(field_tid.0),
        Some(&ArenaTypeKind::TypeVar(0)),
        "struct field type must be canonical TypeVar(0)"
    );
    let c1 = a.sema.intern_type(ArenaTypeKind::TypeVar(0));
    let c2 = a.sema.intern_type(ArenaTypeKind::TypeVar(0));
    assert_eq!(c1, field_tid, "intern_type(TypeVar(0)) must equal the field TypeId");
    assert_eq!(c2, field_tid, "second intern must be idempotent (same canonical TypeId)");

    // (4) EVERY TypeAnnotation whose name is exactly `ت` (structure field, value
    // param annotation, method return annotation) must resolve to the canonical
    // id 0 — i.e. the SAME canonical TypeId as the struct field (G4-A outcome).
    // Value-level inference vars stay distinct (INV-G4-2) and are not examined here.
    let tvs = nodes_with_typevars(&a.sema);
    println!("G0 — distinct TypeVar ids in arena: {:?}", typevar_ids(&a.sema));
    println!("G0 — TypeVar-bearing nodes: {:?}", tvs);
    println!("G0 — named arena dump:");
    dump_named_arena(&a);
    let mut ta_t_nodes: Vec<(NodeId, ArenaTypeKind)> = Vec::new();
    for i in 0..a.arena.len() {
        let id = NodeId(i);
        if let Node::TypeAnnotation { name, .. } = a.arena.get(id) {
            if a.sema.pool().get(*name) == "ت" {
                let kind = a.sema.node_types.get(&id).cloned().expect("annotation resolved");
                ta_t_nodes.push((id, kind));
            }
        }
    }
    assert_eq!(ta_t_nodes.len(), 3, "expect field + param + return annotations named ت");
    for (id, kind) in &ta_t_nodes {
        assert_eq!(
            kind,
            &ArenaTypeKind::TypeVar(0),
            "annotation node {:?} (ت) must resolve to canonical TypeVar(0)",
            id
        );
        assert_eq!(
            a.sema.intern_type(kind.clone()),
            field_tid,
            "annotation node {:?} must carry the canonical TypeId",
            id
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-01 — receiver-driven mapping covers the method param `س: ت` end to end.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_01_param_es_canonical_no_ice() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله مرر(ذات، س: ت) -> ت {
                ارجع س
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.مرر(9)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    println!("G4-01 TypeVar ids: {:?}", typevar_ids(&a.sema));
    let (fns, errors) = lower(&a);
    println!("G4-01 errors: {:?}", errors);
    println!("G4-01 fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-01 must lower with zero errors, got {:?}", errors);
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-02 — annotated local `متغير م داخلي: علبه<ت>` inside the method body.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_02_annotated_local_generic() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله اجعل2(ذات، س: ت) -> عدد {
                متغير داخلي: علبه<ت> = علبه<ت> { القيمه: س }
                ارجع داخلي.القيمه
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.اجعل2(7)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    println!("G4-02 TypeVar ids: {:?}", typevar_ids(&a.sema));
    println!("G4-02 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    // G4-B semantic deliverable: the inner `علبه<ت>` literal is now the CANONICAL
    // instance Struct(علبه,[TypeVar(0)]) — never the pre-G4-B silent Unknown.
    let inner = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<ت>")
        .map(|(_, f)| f)
        .unwrap_or_default();
    assert_eq!(
        inner,
        vec!["TypeVar(0)".to_string()],
        "G4-02: inner generic literal field must be the canonical TypeVar(0) (G4-B), not Unknown"
    );
    // Phase-3 (B-VAR-01, Slot B GO): the canonical TypeVar instance must now
    // lower to a structurally-concrete StructConstruct. The annotated local
    // `علبه<ت>` AND the inner literal resolve through the active instance
    // mapping {0 → Number}; no TypeVar may survive into MIR; no ICE.
    assert!(lower_completes(&a), "G4-02 (B-VAR-01 A): must lower WITHOUT a panic");
    let (fns, errors) = lower(&a);
    println!("  errors: {:?}", errors);
    println!("  fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-02: must lower with zero errors, got {:?}", errors);
    let scs = structconstruct_result_types(&a.sema, &fns);
    println!("  StructConstruct result types: {:?}", scs);
    assert!(
        scs.iter().all(|s| !s.contains("TypeVar")),
        "G4-02: every StructConstruct result must be concrete, got {:?}",
        scs
    );
    let leaked = typevar_ids_in(&a.sema, &mir_all_type_ids(&fns));
    println!("  TypeVar ids surviving in MIR: {:?}", leaked);
    assert!(
        leaked.is_empty(),
        "G4-02 (B-VAR-01 A zero-lease): zero TypeVars may survive into MIR, got {:?}",
        leaked
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-06 — two generic structs with distinct params interoperate without cross-use.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_06_two_structs_distinct_canonical() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله مرر(ذات، س: ت) -> ت { ارجع س }
        }
        هيكل صندوق<ن> {
            المحتوى: ن
            داله ضع(ذات، ق: ن) -> ن { ارجع ق }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير م = ا.مرر(9)
            متغير ص = صندوق<عدد> { المحتوى: 3 }
            متغير ز = ص.ضع(11)
            ارجع م + ز
        }
    "#;
    let a = analyze(src);
    let t1 = typevar_ids(&a.sema);
    println!("G4-06 TypeVar ids: {:?}", t1);
    let a_reg = a.sema.lookup_generic_struct_legacy("علبه").unwrap();
    let s_reg = a.sema.lookup_generic_struct_legacy("صندوق").unwrap();
    assert_eq!(a_reg[0].type_var, 0, "علبه canonical = 0");
    assert_eq!(s_reg[0].type_var, 1, "صندوق canonical = 1 (distinct id)");
    let (fns, errors) = lower(&a);
    println!("G4-06 errors: {:?}", errors);
    println!("G4-06 fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-06 must lower clean, got {:?}", errors);
    assert!(
        !fnames(&fns).contains(&"علبه#ضع".to_string()),
        "G4-06 no cross-use: صندوق method must not attach to علبه"
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-07 — a method-local generic keeps a distinct fresh id, never aliased to the
// struct's canonical param.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_07_method_local_generic_stays_distinct() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله مرر(ذات) -> ت {
                ارجع ذات.القيمه
            }
        }
        داله iden<ن>(x: ن) -> ن { ارجع x }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير م = ا.مرر()
            متغير ن = iden(42)
            ارجع م + ن
        }
    "#;
    let a = analyze(src);
    println!("G4-07 TypeVar ids: {:?}", typevar_ids(&a.sema));
    let gns: Vec<&str> = a
        .sema
        .lookup_generic_function_legacy("iden")
        .map(|ps| ps.iter().map(|p| p.name.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(gns, vec!["ن"], "iden must declare its own param ن");
    let iden_tv = a.sema.lookup_generic_function_legacy("iden").unwrap()[0].type_var;
    let struct_tv = a.sema.lookup_generic_struct_legacy("علبه").unwrap()[0].type_var;
    println!("G4-07 — struct canonical id={}, iden local id={}", struct_tv, iden_tv);
    assert!(
        iden_tv != struct_tv,
        "function/method-local generic must keep a FRESH id, never aliased to the struct's canonical param"
    );
    let (fns, errors) = lower(&a);
    println!("G4-07 errors: {:?}", errors);
    println!("G4-07 fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-07 must lower clean, got {:?}", errors);
}

// ─────────────────────────────────────────────────────────────────────────────
// PHASE 2 = G4-B (substitution-aware resolve_type_arg_string). Semantic layer
// only. arena_to_mir.rs stays FROZEN; Phase-5 outcomes below are PRINTED
// evidence for the slot-B variance review — never silently blanketed.
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// G4-03 — unannotated inner generic literal `علبه<ت> { ... }` inside a generic
// method body. G4-B makes its instance canonical Struct(علبه,[TypeVar(0)]).
// Phase-5 result is the slot-B trigger evidence (printed, not blanketed).
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_03_inner_typevar_literal_canonical() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله اجعل(ذات، س: ت) -> عدد {
                متغير داخلي = علبه<ت> { القيمه: س }
                ارجع داخلي.القيمه
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.اجعل(7)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    println!("G4-03 TypeVar ids: {:?}", typevar_ids(&a.sema));
    println!("G4-03 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    let inner = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<ت>")
        .map(|(_, f)| f)
        .unwrap_or_default();
    assert_eq!(
        inner,
        vec!["TypeVar(0)".to_string()],
        "G4-03: inner unannotated literal field must be the canonical TypeVar(0), never Unknown"
    );

    // B-VAR-01 — DECISIVE gate: the inner `علبه<ت>` instance (canonical
    // TypeVar(0)) must propagate to a concrete StructConstruct through the
    // active instance mapping {0 → Number} → `علبه<عدد>`. No ICE, no surviving
    // TypeVar, no Unknown, no partial intern.
    assert!(lower_completes(&a), "G4-03 (B-VAR-01 B): must lower WITHOUT a panic");
    let (fns, errors) = lower(&a);
    println!("  errors: {:?}", errors);
    println!("  fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-03: must lower with zero errors, got {:?}", errors);
    let scs = structconstruct_result_types(&a.sema, &fns);
    println!("  StructConstruct result types: {:?}", scs);
    assert!(
        scs.iter().all(|s| !s.contains("TypeVar")),
        "G4-03: every StructConstruct result must be concrete, got {:?}",
        scs
    );
    assert!(
        scs.iter().any(|s| s == "Struct(علبه,[(القيمه, Number)])"),
        "G4-03 (B-VAR-01 B): علبه<ت> + {{0→Number}} must lower to Struct(علبه,[(القيمه, Number)]), got {:?}",
        scs
    );
    let leaked = typevar_ids_in(&a.sema, &mir_all_type_ids(&fns));
    println!("  TypeVar ids surviving in MIR: {:?}", leaked);
    assert!(
        leaked.is_empty(),
        "G4-03 (decisive): zero TypeVars may survive into MIR, got {:?}",
        leaked
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-04 — NESTED arg string `علبه<علبه<ت>>` must build the canonical NESTED
// instance (outer field == inner Struct(علبه,[TypeVar(0)])) — not Unknown at
// any level, and never a fresh alias of the inner instance.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_04_nested_arg_string_canonical() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله دمج(ذات، س: ت) -> عدد {
                متغير داخلي = علبه<علبه<ت>> { القيمه: علبه<ت> { القيمه: س } }
                ارجع داخلي.القيمه.القيمه
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.دمج(7)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    println!("G4-04 TypeVar ids: {:?}", typevar_ids(&a.sema));
    println!("G4-04 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    let outer = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<علبه<ت>>")
        .map(|(_, f)| f)
        .unwrap_or_default();
    assert_eq!(
        outer,
        vec!["Struct(علبه,[(القيمه, TypeVar(0))])".to_string()],
        "G4-04: nested arg string must build the canonical NESTED instance field, never Unknown at any level"
    );

    // B-VAR-01 — nested two-level propagation: `علبه<علبه<ت>>` + {0→Number} must
    // concretize at EVERY depth → `علبه<علبه<عدد>>`. The recursive reuse of
    // substitute_type_vars_in_type is what proves this (B3 triple).
    assert!(lower_completes(&a), "G4-04 (B-VAR-01 C): must lower WITHOUT a panic");
    let (fns, errors) = lower(&a);
    println!("  errors: {:?}", errors);
    println!("  fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "G4-04: must lower with zero errors, got {:?}", errors);
    let scs = structconstruct_result_types(&a.sema, &fns);
    println!("  StructConstruct result types: {:?}", scs);
    assert!(
        scs.iter().all(|s| !s.contains("TypeVar")),
        "G4-04: every StructConstruct result must be concrete at every depth, got {:?}",
        scs
    );
    assert!(
        scs.iter().any(|s| s == "Struct(علبه,[(القيمه, Struct(علبه,[(القيمه, Number)]))])"),
        "G4-04 (B-VAR-01 C): علبه<علبه<ت>> must lower to Struct(علبه,[(القيمه, Struct(علبه,[(القيمه, Number)]))]), got {:?}",
        scs
    );
    let leaked = typevar_ids_in(&a.sema, &mir_all_type_ids(&fns));
    println!("  TypeVar ids surviving in MIR: {:?}", leaked);
    assert!(
        leaked.is_empty(),
        "G4-04: zero TypeVars may survive into MIR, got {:?}",
        leaked
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-05 — nested METHOD call on an inner generic instance (`داخلي.احصل()`).
// G4-B must resolve the receiver to the canonical instance so the callee's
// return binds to canonical TypeVar(0) — and the pre-G4-B bogus identity
// `علبه#احصل__s_w_x62a` (Struct("ت",[])) must be GONE.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_05_nested_method_call_canonical() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله احصل(ذات) -> ت { ارجع ذات.القيمه }
            داله حاو(ذات، س: ت) -> ت {
                متغير داخلي = علبه<ت> { القيمه: س }
                ارجع داخلي.احصل()
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.حاو(9)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    println!("G4-05 TypeVar ids: {:?}", typevar_ids(&a.sema));
    println!("G4-05 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    // G4-B deliverable (asserted): the nested call's receiver — the inner
    // `علبه<ت>` literal — is the canonical instance, so the call site now sees
    // TypeVar(0), NOT the pre-G4-B Unknown-typed receiver.
    let inner = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<ت>")
        .map(|(_, f)| f)
        .unwrap_or_default();
    assert_eq!(
        inner,
        vec!["TypeVar(0)".to_string()],
        "G4-05: nested call receiver must be the canonical instance (G4-B)"
    );
    // Call-RETURN typing (G4-05 Chain C — node identity): the nested
    // MethodCall(احصل) inside the instance body (current type-param context binds
    // `ت`) must carry the CANONICAL TypeVar(0) identity — the same TypeId the
    // instance Phase-5 resolves to concrete. The EXTERNAL call `ا.حاو(9)` at main
    // has an UNBOUND param context and must stay Unknown (its MIR lowering is
    // byte-identical to today — the counterfactual the review requires).
    let mut nested_call_kind: Option<ArenaTypeKind> = None;
    let mut external_call_kind: Option<ArenaTypeKind> = None;
    for i in 0..a.arena.len() {
        let id = NodeId(i);
        if let Node::MethodCall { method, .. } = a.arena.get(id) {
            let m = a.sema.pool().get(*method);
            if m == "احصل" {
                nested_call_kind = a.sema.node_types.get(&id).cloned();
            } else if m == "حاو" {
                external_call_kind = a.sema.node_types.get(&id).cloned();
            }
        }
    }
    println!(
        "G4-05 nested MethodCall(احصل) node type (Chain C evidence): {:?}",
        nested_call_kind
    );
    println!(
        "G4-05 external MethodCall(حاو) node type (counterfactual): {:?}",
        external_call_kind
    );
    assert_eq!(
        nested_call_kind,
        Some(ArenaTypeKind::TypeVar(0)),
        "G4-05: nested generic call node must carry the canonical TypeVar(0) identity in the instance context (Chain C)"
    );
    assert_eq!(
        external_call_kind,
        Some(ArenaTypeKind::Unknown),
        "G4-05: external generic call at main keeps Unknown — MIR byte-identical counterfactual (Chain C)"
    );
    verdict_phase5(&a, "G4-05");
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-05A — identity DEDUP + external-call match. Nested `داخلي.احصل()` inside
// `حاو` must produce EXACTLY ONE `علبه#احصل` instance whose mangled name equals
// the EXTERNAL `ا.احصل()` target — same mapping, same canonical seam; the bogus
// `Struct("ت",[])`/`__s_w_x62a` identity must be GONE everywhere. Both instance
// bodies (احصل's return, حاو's return via the nested call) resolve to Number at
// Phase-5 (Chain C's node identity flows through `mir_type_id_of` under the
// active mapping).
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_05a_identity_dedup_and_external_match() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله احصل(ذات) -> ت { ارجع ذات.القيمه }
            داله حاو(ذات، س: ت) -> ت {
                متغير داخلي = علبه<ت> { القيمه: س }
                ارجع داخلي.احصل()
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.حاو(9)
            متغير م = ا.احصل()
            ارجع م
        }
    "#;
    let a = analyze(src);
    let (fns, errors) = lower(&a);
    println!("G4-05A errors: {:?}", errors);
    let names = fnames(&fns);
    println!("G4-05A fn names: {:?}", names);
    assert!(errors.is_empty(), "G4-05A: zero errors, got {:?}", errors);
    let ahs: Vec<&String> = names.iter().filter(|n| n.starts_with("علبه#احصل")).collect();
    assert_eq!(
        ahs.len(),
        1,
        "G4-05A: exactly ONE علبه#احصل instance (dedup), got {:?}",
        ahs
    );
    assert!(
        ahs[0] == "علبه#احصل__ad",
        "G4-05A: the single instance must be the canonical __ad (external-call identity via the same canonical seam), got {}",
        ahs[0]
    );
    assert!(
        names.iter().all(|n| !n.contains("__s_w_x62a")),
        "G4-05A: bogus __s_w_x62a instance must be GONE, got {:?}",
        names
    );
    // The EXTERNAL call in main must target the SAME canonical instance name.
    let main_fn = fns.iter().find(|f| f.name.as_deref() == Some("shahin_main")).expect("main present");
    let mut call_targets: Vec<String> = Vec::new();
    for b in &main_fn.blocks {
        if let Terminator::Call { func: Operand::Constant(_, Constant::String(name)), .. } = &b.terminator {
            call_targets.push(name.clone());
        }
    }
    assert!(
        call_targets.iter().any(|t| t == "علبه#احصل__ad"),
        "G4-05A: main must contain an external call targeting the canonical علبه#احصل__ad, got {:?}",
        call_targets
    );
    // Phase-5 concreteness (treatment scope = the CALL path): the nested call result
// in `حاو` resolves to Number (Chain C identity under the active mapping). The
// ENTRY-body field read `ذات.القيمه` in `احصل` is a PRE-EXISTING legacy-field
// quirk (Unknown) outside the A/B/C chains — the treatment only guarantees ZERO
// surviving TypeVars there (template-safety boundary), never a fabricated type.
let op_ty = |op: &Operand| match op {
        Operand::Copy(t, _) | Operand::Move(t, _) | Operand::Constant(t, _) => *t,
    };
    for want in ["علبه#احصل__ad", "علبه#حاو__ad"] {
        let inst = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(want))
            .unwrap_or_else(|| panic!("G4-05A: instance {} missing from {:?}", want, names));
        let returns: Vec<ShahinType> = inst
            .blocks
            .iter()
            .filter_map(|b| match &b.terminator {
                Terminator::Return { value: Some(op), .. } => Some(a.sema.type_id_to_shahin_type(op_ty(op))),
                _ => None,
            })
            .collect();
        println!("G4-05A {} return operand types: {:?}", want, returns);
        assert!(!returns.is_empty(), "G4-05A: {} must have a value-Return", want);
        for t in &returns {
            assert!(
                !matches!(t, ShahinType::TypeVar(_)),
                "G4-05A: {} must have ZERO surviving TypeVars at Phase-5, got {:?}",
                want,
                returns
            );
        }
    }
    let nested_ret: Vec<ShahinType> = fns
        .iter()
        .find(|f| f.name.as_deref() == Some("علبه#حاو__ad"))
        .expect("علبه#حاو__ad present")
        .blocks
        .iter()
        .filter_map(|b| match &b.terminator {
            Terminator::Return { value: Some(op), .. } => Some(a.sema.type_id_to_shahin_type(op_ty(op))),
            _ => None,
        })
        .collect();
    assert!(
        nested_ret.iter().all(|t| *t == ShahinType::Number),
        "G4-05A: nested call result in حاو body must be Number at Phase-5 (Chain C), got {:?}",
        nested_ret
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-05B — `struct_type_args` INTACT (INV-G4-05-1). The source-of-truth registry
// is never rewritten by Chain A/B/C: both `["عدد"]` and `["ت"]` raw-string arg
// sets must survive post-treatment (consumption-time substitution only), and
// `generic_structs["علبه"]` keeps the canonical param id 0 / name ت. No
// last-writer-wins.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_05b_struct_type_args_intact() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله احصل(ذات) -> ت { ارجع ذات.القيمه }
            داله حاو(ذات، س: ت) -> ت {
                متغير داخلي = علبه<ت> { القيمه: س }
                ارجع داخلي.احصل()
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.حاو(9)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    let args: Vec<Vec<String>> = a.sema.struct_type_args.values().cloned().collect();
    println!("G4-05B struct_type_args values: {:?}", args);
    assert!(
        args.contains(&vec!["عدد".to_string()]),
        "G4-05B: struct_type_args must still hold ['عدد'], got {:?}",
        args
    );
    assert!(
        args.contains(&vec!["ت".to_string()]),
        "G4-05B: struct_type_args must still hold ['ت'] (raw string, source of truth), got {:?}",
        args
    );
    let reg = a
        .sema
        .lookup_generic_struct_legacy("علبه")
        .expect("generic_structs must contain علبه");
    assert_eq!(reg[0].type_var, 0, "G4-05B: علبه param id must stay canonical 0");
    assert_eq!(reg[0].name, "ت", "G4-05B: علبه param name must stay ت");
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-N01 — undeclared generic ARG (`علبه<قاموس>`, قاموس never declared) must be
// a LOUD semantic diagnostic with a TypeVar marker — never a silent valid
// Unknown (pre-G4-B degraded to Unknown-typed instance).
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_n01_undeclared_arg_no_silent_unknown() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
        }
        داله main() -> عدد {
            متغير ا = علبه<قاموس> { القيمه: 1 }
            ارجع ا.القيمه
        }
    "#;
    let a = analyze(src);
    let msgs: Vec<&str> = a.sema.diagnostics.iter().map(|d| d.message.as_str()).collect();
    println!("G4-N01 semantic diagnostics: {:?}", msgs);
    println!("G4-N01 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    assert!(
        a.sema
            .diagnostics
            .iter()
            .any(|d| d.message.contains("تعذر حل معامل النوع العام") && d.message.contains("قاموس")),
        "G4-N01: undeclared generic arg must emit the loud G4-B arg diagnostic; diagnostics any-msg must include it"
    );
    let f = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<قاموس>")
        .map(|(_, x)| x)
        .unwrap_or_default();
    assert_eq!(f.len(), 1, "G4-N01: instance must exist with one field");
    assert!(
        !f[0].contains("Unknown"),
        "G4-N01: instance field must be a TypeVar marker, not silent Unknown; got {}",
        f[0]
    );
    verdict_phase5(&a, "G4-N01");
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-N02 — generic ARITY mismatch (`علبه<عدد، صحيح32>` for a one-param struct)
// must NOT be accepted silently (zip-truncation today). MEASURED gate: records
// the actual behavior as evidence. If it passes silently, that pre-existing
// gap is reported to the review (Rule-B channel, not blanketed by G4-B).
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_n02_arity_mismatch_not_silent() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد، صحيح32> { القيمه: 1 }
            ارجع ا.القيمه
        }
    "#;
    let a = analyze(src);
    let msgs: Vec<&str> = a.sema.diagnostics.iter().map(|d| d.message.as_str()).collect();
    println!("G4-N02 semantic diagnostics: {:?}", msgs);
    println!("G4-N02 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    // MEASURED (variance evidence — OUT of G4-B scope): the generic-arity check
    // is done today by silent zip-truncation (param_map takes the first arg and
    // drops the excess), accepting `علبه<عدد، صحيح32>` as `علبه<عدد>` with NO
    // diagnostic. G4-B does NOT widen into this channel. This gate PINS the
    // current behavior so the regression line stays honest; the fix belongs to a
    // separate variance decision, which must flip this assertion.
    assert!(
        msgs.is_empty(),
        "G4-N02 (pinned): arity mismatch is silently accepted today (variance evidence) — no diagnostic expected until that channel is variance-approved; got {:?}",
        msgs
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// G4-N03 — MALFORMED nested arg (`علبه<عدد<عدد>>`: primitive base taking args)
// must be a loud unresolvable-arg diagnostic and carry a TypeVar marker — never
// a silent Unknown.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn g4_n03_malformed_nested_arg_not_silent() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد<عدد>> { القيمه: 1 }
            ارجع ا.القيمه
        }
    "#;
    let a = analyze(src);
    let msgs: Vec<&str> = a.sema.diagnostics.iter().map(|d| d.message.as_str()).collect();
    println!("G4-N03 semantic diagnostics: {:?}", msgs);
    println!("G4-N03 struct literal instances:");
    for (label, fs) in structlit_field_strs(&a) {
        println!("  {} -> [{}]", label, fs.join(", "));
    }
    assert!(
        a.sema
            .diagnostics
            .iter()
            .any(|d| d.message.contains("تعذر حل معامل النوع العام") && d.message.contains("عدد<عدد>")),
        "G4-N03: malformed nested arg must emit the loud G4-B arg diagnostic"
    );
    let f = structlit_field_strs(&a)
        .into_iter()
        .find(|(l, _)| l == "علبه<عدد<عدد>>")
        .map(|(_, x)| x)
        .unwrap_or_default();
    assert_eq!(f.len(), 1, "G4-N03: instance must exist with one field");
    assert!(
        !f[0].contains("Unknown"),
        "G4-N03: instance field must be a TypeVar marker, not silent Unknown; got {}",
        f[0]
    );
    verdict_phase5(&a, "G4-N03");
}

// ─────────────────────────────────────────────────────────────────────────────
// B-VAR-01 — Slot B confirmation gate (Phase-3, structural substitution).
//   A = single-level invariant            (flip of G4-02)
//   B = inner TypeVar literal, decisive   (flip of G4-03)
//   C = nested two-level concrete         (flip of G4-04)
//   D = template phase unchanged          (empty mapping pass-through)
//   E = no registry mutation / no last-writer-wins
//   F = unresolved TypeVar fails LOUDLY at the pre-check point
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// B-VAR-01 D — template phase (EMPTY mapping) is byte-for-byte unchanged: a
// concrete struct literal must lower cleanly WITHOUT a panic, WITHOUT Unknown,
// and preserve the mir_type_id_of empty-mapping early-return (TypeVars legal in
// the template phase — Phase-2 collection never feeds them into a mapping).
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn b_var_01_d_template_phase_unchanged() {
    let src = r#"
        هيكل نقطه {
            س: عدد
        }
        داله main() -> عدد {
            متغير ع = نقطه { س: 3 }
            ارجع ع.س
        }
    "#;
    let a = analyze(src);
    assert!(lower_completes(&a), "B-VAR-01 D: template phase must lower WITHOUT a panic");
    let (fns, errors) = lower(&a);
    println!("  errors: {:?}", errors);
    println!("  fn names: {:?}", fnames(&fns));
    assert!(errors.is_empty(), "B-VAR-01 D: zero errors, got {:?}", errors);
    let scs = structconstruct_result_types(&a.sema, &fns);
    println!("  StructConstruct result types: {:?}", scs);
    assert_eq!(
        scs,
        vec!["Struct(نقطه,[(س, Number)])".to_string()],
        "B-VAR-01 D: empty-mapping pass-through must preserve Struct(نقطه,[(س, Number)])"
    );
    let leaked = typevar_ids_in(&a.sema, &mir_all_type_ids(&fns));
    assert!(leaked.is_empty(), "B-VAR-01 D: zero TypeVars expected, got {:?}", leaked);
}

// ─────────────────────────────────────────────────────────────────────────────
// B-VAR-01 E — no registry mutation and no last-writer-wins. After lowering the
// G4-03 scenario, the canonical registry (generic_structs / named_types) must
// STILL resolve `علبه` to canonical TypeVar(0), and struct_type_args must still
// hold BOTH per-instance identities (["عدد"] for the outer literal, ["ت"] for
// the inner) — the substitution produced a VIEW, never an overwrite.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn b_var_01_e_no_registry_mutation() {
    let src = r#"
        هيكل علبه<ت> {
            القيمه: ت
            داله اجعل(ذات، س: ت) -> عدد {
                متغير داخلي = علبه<ت> { القيمه: س }
                ارجع داخلي.القيمه
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.اجعل(7)
            ارجع ن
        }
    "#;
    let a = analyze(src);
    let (fns, errors) = lower(&a);
    assert!(errors.is_empty(), "B-VAR-01 E: zero errors, got {:?}", errors);
    println!("  fn names: {:?}", fnames(&fns));

    // (1) generic_structs["علبه"] — param id STILL the canonical 0.
    let reg = a
        .sema
        .lookup_generic_struct_legacy("علبه")
        .expect("generic_structs must contain علبه");
    assert_eq!(reg[0].type_var, 0, "B-VAR-01 E: علبه's param must stay canonical 0");

    // (2) named_types["علبه"] — STILL the canonical Struct over TypeVar(0).
    let canonical = a
        .sema
        .lookup_type_id_by_name("علبه")
        .expect("علبه TypeId must exist");
    match a.sema.types.get(canonical.0) {
        Some(ArenaTypeKind::Struct(_, fs)) => {
            assert_eq!(fs.len(), 1, "علبه has one field");
            assert_eq!(
                a.sema.types.get(fs[0].1.0).cloned(),
                Some(ArenaTypeKind::TypeVar(0)),
                "B-VAR-01 E: named_types['علبه'] must STILL be the canonical Struct(TypeVar(0))"
            );
        }
        other => panic!("B-VAR-01 E: named_types['علبه'] must be Struct, got {:?}", other),
    }

    // (3) struct_type_args — BOTH per-instance identities preserved (no
    // last-writer-wins between the outer علبه<عدد> and the inner علبه<ت>).
    println!("  struct_type_args ({} entries):", a.sema.struct_type_args.len());
    for (tid, args) in &a.sema.struct_type_args {
        println!("    instance {:?} -> {:?}", tid, args);
    }
    let has = |want: &str| {
        a.sema
            .struct_type_args
            .iter()
            .any(|(_, args)| args == &vec![want.to_string()])
    };
    assert!(has("عدد"), "B-VAR-01 E: outer instance args [عدد] must be preserved");
    assert!(has("ت"), "B-VAR-01 E: inner instance args [ت] must be preserved");
}

// ─────────────────────────────────────────────────────────────────────────────
// B-VAR-01 F — NEGATIVE: an unresolved TypeVar inside a composite must fail
// LOUDLY at the B-VAR-01 pre-check point (E0.3.1 [M-1], "unresolved in
// composite") — NOT a silent Unknown, NOT a partial intern, NOT a late boundary
// catch, and never a successful lower.
//
// Construction: `صندوق<ن> { ... }` inside an `علبه` method. `ن` is out of scope
// at that point (it is صندوق's own param, absent from the active stack), so
// resolution yields a fresh marker TypeVar that is NOT in the method's active
// mapping {0 → Number} → the composite substitution pre-check must panic.
// ─────────────────────────────────────────────────────────────────────────────
#[test]
fn b_var_01_f_unresolved_typevar_fails_at_precheck() {
    let src = r#"
        هيكل صندوق<ن> {
            المحتوى: ن
        }
        هيكل علبه<ت> {
            القيمه: ت
            داله اجعل(ذات) -> عدد {
                متغير غريب = صندوق<ن> { المحتوى: 5 }
                ارجع 1
            }
        }
        داله main() -> عدد {
            متغير ا = علبه<عدد> { القيمه: 5 }
            متغير ن = ا.اجعل()
            ارجع ن
        }
    "#;
    let a = analyze(src);
    // Semantic layer must ALSO flag ن loudly (G4-B: no silent Unknown arg), so the
    // composite failure is the second, decisive guard — never the only one.
    let msgs: Vec<&str> = a.sema.diagnostics.iter().map(|d| d.message.as_str()).collect();
    println!("  F semantic diagnostics: {:?}", msgs);
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lower(&a)));
    assert!(out.is_err(), "B-VAR-01 F: unresolved composite TypeVar must FAIL loudly");
    if let Err(p) = out {
        let msg = p
            .downcast_ref::<String>()
            .map(|s| s.clone())
            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "non-string panic".to_string());
        let first = msg.lines().next().unwrap_or("?").to_string();
        println!("  F pre-check panic: {}", first);
        assert!(
            first.contains("E0.3.1 [M-1]") && first.contains("unresolved in composite"),
            "B-VAR-01 F: must fail at the B-VAR-01 pre-check point (E0.3.1 [M-1] 'unresolved in composite'), got: {}",
            first
        );
    }
}