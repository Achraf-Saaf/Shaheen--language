// ═══════════════════════════════════════════════════════════════════════
// FFI raw-pointer ownership contract
//
// Authority:
//   * spec/04_ownership.md §3.6 — `مؤشر` (raw pointer) is Copy, no drop,
//     multiple aliases, `unsafe` required to dereference.
//   * SAFE_FFI_CONTRACT.md INV-FFI-12 — C-allocated memory is owned by C;
//     Shahin must not free it. Release is explicit (allocator API).
//
// Defect under test (production / legacy `ast_to_mir` path):
//   `مؤشر` was classified as owning by the scope-sweep predicates
//   (`ast_to_mir::type_needs_drop`, `nll::needs_drop`, `drop_elaboration`),
//   so every pointer local received an automatic `@shahin_free`. A program
//   that also released the handle through `ذاكرة_أرجع` therefore freed it
//   twice, and a handle owned by libxml/libc (or any foreign allocator) was
//   freed with the wrong deallocator.
//
// Contract asserted here: exactly one release — the explicit call. The MIR
// must contain NO automatic `Drop` for a pointer-typed local or for an
// aggregate whose only resources are raw pointers.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{
    Constant, Instruction, LocalId, MirFunction, Operand, Projection, Rvalue, Terminator,
};
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

/// The shipping Path B pipeline (`main.rs`): parse → normalize →
/// `analyze_with_arena` → materialize the move and borrow carriers → lower.
/// Skipping the carriers changes the MIR the gate sees (a consuming projected
/// field read lowers as `Copy` through a temp instead of a projected `Move`),
/// so a harness that stops after `generate_mir_from_program` is not testing
/// the compiler users run.
fn lower_production(source: &str) -> (Vec<MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    // `main.rs` analyzes the normalized program but LOWERS the original one;
    // normalization converts `طالما` into a `LoopExpression`, and the shipping
    // lowering handles the parser's `WhileExpression` shape. Mirror both halves.
    analyzer.analyze_with_arena(&normalized, &mut sema);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    let programs = [&program];
    let _move_carrier = sema.materialize_move_facts_ast(&programs[..]);
    sema.materialize_borrow_facts_ast(&programs[..]);

    let structs_view = sema.iter_structs_legacy().into_iter().collect();
    let enums_view = sema.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let mir_errors: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(mir_errors.is_empty(), "MIR errors: {:?}", mir_errors);
    (mir, sema)
}

/// Lower a production program and run the ownership gate with the same
/// transport `main.rs` builds (canonical carriers, symbol table, node types).
fn gate_report(source: &str) -> shahin::ownership_gate::GateReport {
    let (mir, sema) = lower_production(source);
    let mut symbol_strings = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    let node_type_ids: std::collections::HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: Some(symbol_strings),
        node_type_ids: Some(node_type_ids),
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable {
            borrow_facts: sema.borrow_facts.clone(),
            borrow_fact_ids: sema.borrow_fact_ids.clone(),
        }),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable {
            move_facts: sema.move_facts.clone(),
            move_fact_ids: sema.move_fact_ids.clone(),
            materialized: sema.move_facts_materialized,
        }),
        front_end_ownership_error: false,
    };
    shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir)
}

fn main_function<'a>(mir: &'a [MirFunction]) -> &'a MirFunction {
    mir.iter()
        .find(|f| {
            matches!(
                f.name.as_deref(),
                Some("shahin_main") | Some("الرئيسيه") | Some("الرئيسية") | Some("main")
            )
        })
        .unwrap_or_else(|| {
            panic!(
                "main not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

fn pointer_locals(f: &MirFunction, sema: &SemanticArena) -> Vec<LocalId> {
    f.locals
        .iter()
        .enumerate()
        .filter(|(_, decl)| {
            sema.type_id_to_shahin_type_opt(decl.ty)
                .map_or(false, |ty| matches!(ty, ShahinType::Pointer(_)))
        })
        .map(|(id, _)| id as LocalId)
        .collect()
}

fn call_count(f: &MirFunction) -> usize {
    f.blocks
        .iter()
        .filter(|b| matches!(b.terminator, Terminator::Call { .. }))
        .count()
}

#[test]
fn ffi_pointer_local_is_released_only_by_the_explicit_free() {
    let source = r#"
خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

دالة الرئيسية() {
    متغير ع: مؤشر
    غير_آمن {
        ع = ذاكرة_احصل(16)
    }
    غير_آمن {
        ذاكرة_أرجع(ع)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    let ptrs = pointer_locals(f, &sema);
    assert!(
        !ptrs.is_empty(),
        "fixture must produce a pointer-typed local; locals = {:?}",
        f.locals
    );

    // Both FFI calls (allocate + explicit release) must reach MIR.
    assert_eq!(
        call_count(f),
        2,
        "expected the allocator and the explicit free call in MIR"
    );

    let automatic_drops: Vec<_> = f
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .filter_map(|ins| match ins {
            Instruction::Drop(place, _) if ptrs.contains(&place.local()) => Some(place.local()),
            _ => None,
        })
        .collect();
    assert!(
        automatic_drops.is_empty(),
        "a raw pointer must never be destroyed automatically; scheduled drops on locals {:?}",
        automatic_drops
    );
}

#[test]
fn aggregate_of_raw_pointers_is_not_destroyed_at_scope_exit() {
    let source = r#"
خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

هيكل حامل {
    مقبض: مؤشر,
    قيمة: عدد
}

دالة الرئيسية() {
    متغير ع: مؤشر
    غير_آمن {
        ع = ذاكرة_احصل(8)
    }
    متغير ح = حامل { مقبض: ع, قيمة: 1 }
    غير_آمن {
        ذاكرة_أرجع(ع)
    }
    اطبع_عدد(ح.قيمة)
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    // The struct's only resource is a raw pointer, so it owns nothing and must
    // not receive destructor glue. The explicit free above is the only release.
    let holder_drops = f
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .filter_map(|ins| match ins {
            Instruction::Drop(place, _) => sema
                .type_id_to_shahin_type_opt(f.locals[place.local()].ty)
                .filter(|ty| matches!(ty, ShahinType::Struct(name, _) if name == "حامل"))
                .map(|_| place.local()),
            _ => None,
        })
        .count();
    assert_eq!(
        holder_drops, 0,
        "a struct whose fields are all non-owning raw pointers must not be dropped"
    );
}

/// The allocator builtin must hand back a raw pointer, not a number: the MIR
/// slot drives `alloca i8*` / `call i8* @shahin_malloc(i64)`, while the runtime
/// declares `i8*`. The lexer folds the release name (`ذاكره_ارجع`), so the call
/// target must still resolve to `shahin_free` rather than a mangled user symbol.
#[test]
fn allocator_builtin_returns_raw_pointer_and_free_uses_runtime_abi() {
    let source = r#"
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

دالة الرئيسية() {
    متغير ع = حجز(8)
    غير_آمن {
        ذاكرة_أرجع(ع)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    let is_pointer_ty = |tid: &shahin::semantic_arena::TypeId| {
        sema.type_id_to_shahin_type_opt(*tid)
            .map_or(false, |ty| matches!(ty, ShahinType::Pointer(_)))
    };

    let (mut saw_alloc, mut saw_free) = (false, false);
    for b in &f.blocks {
        if let Terminator::Call {
            func,
            args,
            return_type,
            ..
        } = &b.terminator
        {
            let Some(Constant::String(name)) = (match func {
                Operand::Constant(_, c) => Some(c),
                _ => None,
            }) else {
                continue;
            };
            match name.as_str() {
                "shahin_malloc" => {
                    saw_alloc = true;
                    assert!(
                        return_type.map_or(false, |tid| is_pointer_ty(&tid)),
                        "allocator result must be typed as a raw pointer"
                    );
                }
                "shahin_free" => {
                    saw_free = true;
                    assert!(
                        args.iter().any(|a| match a {
                            Operand::Copy(tid, _) | Operand::Move(tid, _) => is_pointer_ty(tid),
                            Operand::Constant(..) => false,
                        }),
                        "the release call must pass the raw pointer unchanged"
                    );
                    assert!(
                        return_type
                            .and_then(|tid| sema.type_id_to_shahin_type_opt(tid))
                            .map_or(false, |ty| matches!(ty, ShahinType::Void)),
                        "the release entry point is void in the runtime ABI"
                    );
                }
                _ => {}
            }
        }
    }
    assert!(saw_alloc, "allocator call missing from MIR");
    assert!(saw_free, "explicit release call missing from MIR");

    let ptrs = pointer_locals(f, &sema);
    assert!(!ptrs.is_empty(), "fixture must produce a pointer local");
    let automatic_drops = f
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|ins| matches!(ins, Instruction::Drop(place, _) if ptrs.contains(&place.local())))
        .count();
    assert_eq!(
        automatic_drops, 0,
        "release is exactly-once and explicit: no scope-sweep Drop may target a raw pointer"
    );
}

/// An unannotated binding initialised with a cast must take the cast's target
/// type. `infer_type_from_expression` had no `CastExpression` arm, so
/// `متغير ع = س كـ_غير_آمن مؤشر` declared an `عدد` slot while the operand was
/// `i8*`; passing it to a memory extern emitted
/// `call void @shahin_zero_memory(i64 ..., i64 8)` — ill-typed and a silent
/// pointer truncation on 32-bit ABIs.
#[test]
fn unannotated_binding_takes_cast_target_type() {
    let source = r#"
خارجي دالة ذاكرة_امحح(مؤشر: مؤشر, حجم: عدد) -> فارغ

دالة الرئيسية() {
    متغير س = 0
    متغير ع = س كـ_غير_آمن مؤشر
    غير_آمن {
        ذاكرة_امحح(ع, 8)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    let is_pointer_ty = |tid: &shahin::semantic_arena::TypeId| {
        sema.type_id_to_shahin_type_opt(*tid)
            .map_or(false, |ty| matches!(ty, ShahinType::Pointer(_)))
    };

    let binding = f
        .locals
        .iter()
        .find(|decl| decl.name.as_deref() == Some("ع"))
        .expect("binding `ع` must exist");
    assert!(
        is_pointer_ty(&binding.ty),
        "a cast to `مؤشر` must declare a pointer slot; got {:?}",
        sema.type_id_to_shahin_type_opt(binding.ty)
    );

    let mut saw_zero = false;
    for b in &f.blocks {
        if let Terminator::Call {
            func,
            args,
            return_type,
            ..
        } = &b.terminator
        {
            let Some(Constant::String(name)) = (match func {
                Operand::Constant(_, c) => Some(c),
                _ => None,
            }) else {
                continue;
            };
            if name == "shahin_zero_memory" {
                saw_zero = true;
                assert!(
                    args.first().map_or(false, |a| match a {
                        Operand::Copy(tid, _) | Operand::Move(tid, _) => is_pointer_ty(tid),
                        Operand::Constant(..) => false,
                    }),
                    "the extern must receive the pointer, not a numeric slot"
                );
                assert!(
                    return_type
                        .and_then(|tid| sema.type_id_to_shahin_type_opt(tid))
                        .map_or(false, |ty| matches!(ty, ShahinType::Void)),
                    "zero-fill is void in the runtime ABI"
                );
            }
        }
    }
    assert!(saw_zero, "zero-fill call missing from MIR");
}

/// `مؤشر<T>` must keep its pointee. Both spellings (a cast target and a var
/// annotation) used to collapse to `مؤشر<فارغ>`, which erased the struct
/// layout: the field store then had no field index to lower. The pointer slot
/// must be `Pointer(Struct(نقطه))` and the store must project the field
/// through the pointer local (the backend loads the pointer and GEPs into the
/// pointee), never into the pointer slot itself.
#[test]
fn typed_pointer_binding_keeps_pointee_type() {
    let source = r#"
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر)

هيكل نقطه {
    س: عدد
}

دالة الرئيسية() {
    متغير ع = حجز(8) كـ_غير_آمن مؤشر<نقطه>
    متغير ب: مؤشر<نقطه> = حجز(8)
    غير_آمن {
        ع.س = 5
        ب.س = 7
        اطبع_عدد(ع.س + ب.س)
        ذاكرة_أرجع(ع)
        ذاكرة_أرجع(ب)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    let pointee_struct = |tid: &shahin::semantic_arena::TypeId| -> Option<String> {
        match sema.type_id_to_shahin_type_opt(*tid)? {
            ShahinType::Pointer(inner) => match *inner {
                ShahinType::Struct(name, _) => Some(name),
                _ => None,
            },
            _ => None,
        }
    };

    let mut typed_locals = Vec::new();
    for binding in ["ع", "ب"] {
        let decl = f
            .locals
            .iter()
            .enumerate()
            .find(|(_, decl)| decl.name.as_deref() == Some(binding))
            .map(|(id, decl)| (id as LocalId, decl))
            .unwrap_or_else(|| panic!("binding `{}` must exist; locals = {:?}", binding, f.locals));
        let pointee = pointee_struct(&decl.1.ty).unwrap_or_else(|| {
            panic!(
                "`{}` must be a typed pointer to a struct; got {:?}",
                binding,
                sema.type_id_to_shahin_type_opt(decl.1.ty)
            )
        });
        assert!(
            pointee.contains("نقط"),
            "`{}` must point at نقطه; got {}",
            binding,
            pointee
        );
        typed_locals.push(decl.0);
    }

    for local in &typed_locals {
        let field_stores = f
            .blocks
            .iter()
            .flat_map(|b| &b.instructions)
            .filter(|ins| {
                matches!(
                    ins,
                    Instruction::Assign(place, Rvalue::Use(..))
                        if place.local() == *local
                            && place
                                .projection()
                                .iter()
                                .any(|p| matches!(p, Projection::Field(_)))
                )
            })
            .count();
        assert!(
            field_stores > 0,
            "the field store must project a field on the typed pointer local {}",
            local
        );
    }

    let automatic_drops = f
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|ins| matches!(ins, Instruction::Drop(place, _) if typed_locals.contains(&place.local())))
        .count();
    assert_eq!(
        automatic_drops, 0,
        "typed pointers are still non-owning: no scope-sweep Drop"
    );
}

/// An extern signature is a type spelling too. `-> مؤشر<نقطه>` used to be
/// parsed as a single identifier, leaving `<نقطه>` to the statement parser
/// (which then expected `{` and found the next `دالة`). The declared return
/// type must survive into the MIR call so the result is a typed pointer.
#[test]
fn typed_pointer_extern_signature_keeps_pointee() {
    let source = r#"
هيكل نقطه {
    س: عدد
    ص: عدد
}

خارجي دالة ذاكرة_احصل(حجم: عدد) -> مؤشر<نقطه>
خارجي دالة ذاكرة_أرجع(مؤشر: مؤشر<نقطه>)

دالة الرئيسية() {
    متغير ع: مؤشر<نقطه>
    غير_آمن {
        ع = ذاكرة_احصل(16)
        ع.س = 8
        ذاكرة_أرجع(ع)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let f = main_function(&mir);

    let mut saw_alloc = false;
    for b in &f.blocks {
        if let Terminator::Call {
            func, return_type, ..
        } = &b.terminator
        {
            let Some(Constant::String(name)) = (match func {
                Operand::Constant(_, c) => Some(c),
                _ => None,
            }) else {
                continue;
            };
            if name == "shahin_malloc" {
                saw_alloc = true;
                let ty = return_type
                    .and_then(|tid| sema.type_id_to_shahin_type_opt(tid))
                    .unwrap_or_else(|| panic!("allocator call must carry a return type"));
                match ty {
                    ShahinType::Pointer(inner) => match *inner {
                        ShahinType::Struct(name, _) => assert!(
                            name.contains("نقط"),
                            "allocator return must point at نقطه; got {}",
                            name
                        ),
                        other => {
                            panic!("allocator return pointee must be the struct; got {}", other)
                        }
                    },
                    other => panic!("allocator call must return `مؤشر<نقطه>`; got {}", other),
                }
            }
        }
    }
    assert!(saw_alloc, "allocator call missing from MIR");
}

/// A declaration is a claim about the C boundary, and the runtime registry is
/// the authority. Without this check, `ذاكرة_احصل -> عدد` retyped the
/// allocator's `i8*` result as an integer and codegen silently reinterpreted
/// raw pointer bits as a number (spec/04_ownership.md §3.6, INV-FFI-12).
#[test]
fn extern_signature_that_lies_about_the_allocator_abi_is_rejected() {
    let source = r#"
خارجي دالة ذاكرة_احصل(حجم: عدد) -> عدد

دالة الرئيسية() {
    متغير ع: عدد
    غير_آمن {
        ع = ذاكرة_احصل(8)
    }
    اطبع_عدد(ع)
}
"#;
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    analyzer.analyze(&program);

    let mismatches: Vec<String> = analyzer
        .diagnostics()
        .diagnostics()
        .iter()
        .filter(|d| d.code == shahin::diagnostic::error_codes::OWN_FFI_ABI_MISMATCH)
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        mismatches.len(),
        1,
        "expected exactly one ABI mismatch, got {:?}",
        mismatches
    );
    assert!(
        mismatches[0].contains("shahin_malloc"),
        "the diagnostic must name the runtime symbol: {}",
        mismatches[0]
    );
}

/// The documented memory API is reachable as compiler intrinsics.
///
/// Every one of these names is mapped to a runtime symbol by
/// `ast_to_mir::builtin_runtime_name`; before they were registered in the
/// canonical ownership table, each call stopped at E30010 ("ownership
/// signature missing") and the API was unreachable end-to-end.
#[test]
fn memory_api_intrinsics_are_registered_and_lower() {
    for name in [
        "حجز",
        "تحرير",
        "ذاكرة_احصل",
        "ذاكره_احصل",
        "ذاكرة_أرجع",
        "ذاكره_ارجع",
        "ذاكرة_إعادة",
        "ذاكره_اعاده",
        "نسخ_ذاكرة",
        "نسخ_ذاكره",
        "ذاكرة_انسخ",
        "ذاكره_انسخ",
        "ذاكرة_امحح",
        "ذاكره_امحح",
        "ذاكرة_قارن",
        "ذاكره_قارن",
    ] {
        assert!(
            shahin::builtin_registry::is_builtin(name),
            "'{}' must have a canonical ownership signature",
            name
        );
    }

    let source = r#"
دالة الرئيسية() {
    متغير أ = ذاكرة_احصل(8)
    متغير ب = ذاكرة_احصل(8)
    نسخ_ذاكرة(أ, ب, 8)
    ذاكرة_امحح(ب, 8)
    متغير ن = ذاكرة_إعادة(أ, 16)
    متغير متساوي = ذاكرة_قارن(ن, ب, 8)
    ذاكرة_أرجع(ن)
    ذاكرة_أرجع(ب)
}
"#;
    let (mir, _sema) = lower_production(source);
    assert!(!mir.is_empty(), "the memory API program must lower to MIR");
}

/// OGA-DBLFREE release axis, production pipeline: `تحرير(ع)` twice is
/// exactly-once-release counter-evidence (`DBLFREE-RELEASE-R1`), even though
/// the pointer is Copy and no schedule ever drops it.
#[test]
fn explicit_double_release_is_rejected_by_the_gate() {
    let source = r#"
دالة الرئيسية() {
    متغير ع = حجز(8)
    تحرير(ع)
    تحرير(ع)
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(
        report.dblfree_violation_count, 1,
        "the second explicit release is exactly-once-release counter-evidence"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// `نص_دمج(أ, ب)` concatenates and frees `أ`. The call transfers the handle:
/// the caller must not drop it again, and the destination owns the result.
#[test]
fn consuming_merge_transfers_the_handle_and_is_accepted() {
    let source = r#"
دالة صنع() -> نص {
    ارجع "س"
}

دالة الرئيسية() {
    متغير أ = صنع()
    متغير ب = نص_دمج(أ, "ب")
    اطبع(ب)
}
"#;
    let (mir, _sema) = lower_production(source);
    let f = main_function(&mir);

    let merge_count = f
        .blocks
        .iter()
        .filter(|b| {
            matches!(
                &b.terminator,
                Terminator::Call {
                    func: Operand::Constant(_, Constant::String(s)),
                    ..
                } if s == "shahin_str_merge"
            )
        })
        .count();
    assert_eq!(merge_count, 1, "the merge call must reach MIR");

    let a = f
        .locals
        .iter()
        .position(|decl| decl.name.as_deref() == Some("ا"))
        .expect("the consumed binding must be declared") as LocalId;
    assert!(
        gate_report(source).dblfree_violation_count == 0,
        "a consumed handle must not be judged as released"
    );
    assert!(
        !f.blocks.iter().flat_map(|b| &b.instructions).any(
            |instruction| matches!(instruction, Instruction::Drop(place, _)
                if place.is_simple() && place.local() == a)
        ),
        "the consumed binding must not be dropped at scope exit"
    );
}

/// The handle is gone after a consuming merge: using it again is a
/// use-after-release.
#[test]
fn using_the_handle_after_merge_is_rejected_as_release_u1() {
    let source = r#"
دالة صنع() -> نص {
    ارجع "س"
}

دالة الرئيسية() {
    متغير أ = صنع()
    متغير ب = نص_دمج(أ, "ب")
    اطبع(أ)
}
"#;
    let report = gate_report(source);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// `طول_نص` reads the handle's bytes; reading a released string is
/// use-after-release.
#[test]
fn string_reader_after_release_is_rejected_as_release_u1() {
    let source = r#"
دالة صنع() -> نص {
    ارجع "س"
}

دالة الرئيسية() {
    متغير أ = صنع()
    تحرير(أ)
    متغير ن = طول_نص(أ)
    اطبع(ن)
}
"#;
    let report = gate_report(source);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1" && d.message.contains("memory access")),
        "expected a reader use-after-release, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// An alias taken while the allocation is live still carries the release
/// fact: `ص = ع; تحرير(ع); تحرير(ص)` is a double release of one block.
#[test]
fn a_second_release_through_a_pre_release_alias_is_rejected() {
    let source = r#"
دالة الرئيسية() {
    متغير ع = حجز(8)
    متغير ص = ع
    تحرير(ع)
    تحرير(ص)
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(
        report.dblfree_violation_count, 1,
        "releasing the alias after the original is a second release of the same allocation"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// An allocation and its release inside a loop body are still judged: every
/// iteration mints a fresh token, so the repeated release is legal and the
/// release site must actually be reached by the analysis.
#[test]
fn per_iteration_allocation_and_release_in_a_loop_is_judged_clean() {
    let source = r#"
دالة الرئيسية() {
    متغير عد = 0
    طالما عد < 3 {
        متغير ع = حجز(8)
        تحرير(ع)
        عد = عد + 1
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(report.dblfree_violation_count, 0);
    assert!(
        report.dblfree_sites_checked >= 1,
        "the loop-body release must be judged, got {} site(s)",
        report.dblfree_sites_checked
    );
}

/// The same gate accepts a program whose allocation is released exactly once
/// and re-initialized between releases (the legal reassignment path).
#[test]
fn release_then_reassign_then_release_is_accepted_by_the_gate() {
    let source = r#"
دالة الرئيسية() {
    متغير ع = حجز(8)
    تحرير(ع)
    ع = حجز(16)
    تحرير(ع)
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(
        report.dblfree_violation_count, 0,
        "a fresh allocation replaces the released token; no double release"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .all(|d| d.code != "DBLFREE-RELEASE-R1"),
        "no release violation may be reported for the legal reassignment"
    );
}

/// A typed raw pointer that is dereferenced after `تحرير` is use-after-release:
/// the allocator provenance token is RELEASED on the reaching path, so the
/// memory access itself is exactly-once-relase counter-evidence
/// (`DBLFREE-RELEASE-U1`), judged under the same OGA-DBLFREE obligation.
#[test]
fn dereference_after_release_is_rejected_as_release_u1() {
    let source = r#"
دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    غير_آمن {
        *ع = 5
        اطبع_عدد(*ع)
    }
    تحرير(ع)
    غير_آمن {
        اطبع_عدد(*ع)
    }
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert!(
        report.dblfree_violation_count >= 1,
        "reading the pointee after the block was released must be counter-evidence"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// Reading and writing through a typed pointer BEFORE the release is legal; the
/// write, the read and the release are all judged sites.
#[test]
fn dereference_before_release_is_accepted_by_the_gate() {
    let source = r#"
دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    غير_آمن {
        *ع = 5
        اطبع_عدد(*ع)
    }
    تحرير(ع)
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(report.dblfree_violation_count, 0);
    assert!(
        report.dblfree_sites_checked >= 3,
        "write, read and release must all be judged, got {}",
        report.dblfree_sites_checked
    );
}

/// An UNTYPED raw pointer read through `غير_آمن` loads an `Unknown`-typed
/// temporary. That temporary is a borrowed view of the pointee, not an owner:
/// the drop obligation must not demand a destruction the backend never emits,
/// and the single release must still be judged.
#[test]
fn untyped_pointer_read_before_release_is_not_a_missing_drop() {
    let source = r#"
دالة الرئيسية() {
    متغير ع = حجز(8)
    غير_آمن {
        *ع = 5
        اطبع_عدد(*ع)
    }
    تحرير(ع)
}
"#;
    let (mir, sema) = lower_production(source);
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error: false,
    };
    let report = shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir);

    assert_eq!(
        report.drop_violation_count, 0,
        "a dereference-loaded temporary is a view, never an owner"
    );
    assert_eq!(report.dblfree_violation_count, 0);
    assert!(
        report.dblfree_sites_checked >= 3,
        "write, read and release must all be judged, got {}",
        report.dblfree_sites_checked
    );
}

/// A helper that releases its parameter consumes the caller's allocation: the
/// caller's own release afterwards is a second release (`DBLFREE-RELEASE-R1`),
/// judged interprocedurally from the callee's summary.
#[test]
fn a_callee_release_makes_the_callers_release_a_double_release() {
    let report = gate_report(
        r#"
دالة مساعدة(ع: مؤشر<عدد>) {
    تحرير(ع)
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    مساعدة(ع)
    تحرير(ع)
}
"#,
    );

    assert!(
        report.dblfree_violation_count >= 1,
        "releasing after the callee released the same allocation is counter-evidence"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// The same callee release is exactly-once when the caller does NOT release
/// again: the call site consumes the caller's token.
#[test]
fn a_callee_release_without_a_caller_release_is_accepted() {
    let report = gate_report(
        r#"
دالة مساعدة(ع: مؤشر<عدد>) {
    تحرير(ع)
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    مساعدة(ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// Passing a handle the caller already released to a callee that reads through
/// it is use-after-release at the call site (`DBLFREE-RELEASE-U1`), derived
/// from the callee's accessed-parameter summary.
#[test]
fn a_callee_access_of_a_released_handle_is_release_u1() {
    let report = gate_report(
        r#"
دالة اقرا(ع: مؤشر<عدد>) {
    غير_آمن {
        اطبع_عدد(*ع)
    }
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    تحرير(ع)
    اقرا(ع)
}
"#,
    );

    assert!(report.dblfree_violation_count >= 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// A callee that frees its STRING parameter consumes the caller's allocation:
/// the caller's later use is use-after-release (`DBLFREE-RELEASE-U1`). The
/// canonicalizer must not fold the handle argument into the binding's literal —
/// that would hand the callee a fresh duplicate and hide the release.
#[test]
fn a_callee_that_frees_a_string_parameter_releases_the_callers_handle() {
    let report = gate_report(
        r#"
دالة استهلك(س: نص) {
    تحرير(س)
}

دالة الرئيسية() {
    متغير أ = "س"
    استهلك(أ)
    اطبع(أ)
}
"#,
    );

    assert!(
        report.dblfree_violation_count >= 1,
        "the callee freed the caller's allocation"
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// Control: a callee that only READS its string parameter consumes nothing, so
/// the caller may keep using the handle.
#[test]
fn a_callee_that_only_reads_a_string_parameter_keeps_the_handle_live() {
    let report = gate_report(
        r#"
دالة اقرا(س: نص) {
    اطبع(س)
}

دالة الرئيسية() {
    متغير أ = "س"
    اقرا(أ)
    اطبع(أ)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
}

/// A callee that releases its parameter and then reads it is use-after-release
/// INSIDE the callee, judged from the seeded caller token.
#[test]
fn a_callee_use_after_release_is_rejected() {
    let report = gate_report(
        r#"
دالة سيئة(ع: مؤشر<عدد>) {
    تحرير(ع)
    غير_آمن {
        اطبع_عدد(*ع)
    }
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    سيئة(ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-U1"));
}

/// A callee that returns its own allocation hands ownership to the caller's
/// destination: freeing it once is clean, freeing it twice is a double release.
#[test]
fn an_owned_callee_return_is_tracked_at_the_call_site() {
    let clean = gate_report(
        r#"
دالة اصنع() -> مؤشر<عدد> {
    ارجع حجز(8)
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = اصنع()
    تحرير(ع)
}
"#,
    );
    assert_eq!(
        clean.dblfree_violation_count, 0,
        "the owned return is released exactly once"
    );

    let broken = gate_report(
        r#"
دالة اصنع() -> مؤشر<عدد> {
    ارجع حجز(8)
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = اصنع()
    تحرير(ع)
    تحرير(ع)
}
"#,
    );
    assert!(broken.dblfree_violation_count >= 1);
    assert!(broken
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-R1"));
}

/// Summaries compose through the call graph: a release two calls deep still
/// consumes the allocation at the outermost call site.
#[test]
fn release_summaries_compose_transitively() {
    let report = gate_report(
        r#"
دالة داخلية(ع: مؤشر<عدد>) {
    تحرير(ع)
}

دالة خارجية(ع: مؤشر<عدد>) {
    داخلية(ع)
}

دالة الرئيسية() {
    متغير ع: مؤشر<عدد> = حجز(8)
    خارجية(ع)
    تحرير(ع)
}
"#,
    );

    assert!(report.dblfree_violation_count >= 1);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-R1"));
}

// ── Field-carried allocator tokens (continuation 13) ────────────────────────
//
// A raw pointer stored in a struct field keeps its allocation token. The gate
// keys the token by `(local, field names)` bridged through the struct layout,
// so a release or a dereference through `س.ع` is judged exactly like a whole
// local. Field names (not numeric indices) keep the key stable across MIR
// projection reordering.

#[test]
fn a_pointer_stored_in_a_struct_field_keeps_its_token() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    س.ع = حجز(8)
    تحرير(س.ع)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report.dblfree_sites_checked, 2,
        "both field releases are judged"
    );
}

/// A field load hands the same allocation to a local: releasing the local and
/// then the field is one block released twice.
#[test]
fn a_field_load_aliases_the_field_carried_token() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    س.ع = حجز(8)
    متغير ص: مؤشر<عدد> = س.ع
    تحرير(ص)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-R1"));
    assert_eq!(report.dblfree_sites_checked, 2);
}

/// A struct literal carries the allocated handle into the matching field.
#[test]
fn a_struct_literal_carries_the_field_token() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق = صندوق { ع: حجز(8) }
    تحرير(س.ع)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-R1"));
    assert_eq!(report.dblfree_sites_checked, 2);
}

/// A field-to-field copy shares the token between the two structs.
#[test]
fn a_field_to_field_copy_shares_the_token() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    متغير ق: صندوق
    س.ع = حجز(8)
    ق.ع = س.ع
    تحرير(ق.ع)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == "DBLFREE-RELEASE-R1"));
    assert_eq!(report.dblfree_sites_checked, 2);
}

/// Reading through a field-carried pointer after its release is
/// use-after-release, judged against the field-qualified place.
#[test]
fn a_field_carried_handle_read_after_release_is_release_u1() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    س.ع = حجز(8)
    تحرير(س.ع)
    غير_آمن {
        اطبع_عدد(*س.ع)
    }
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report.dblfree_sites_checked, 2,
        "the release and the dereference are both judged"
    );
}

/// Two fields carry independent allocations: releasing each once is accepted,
/// and the judgement is per field rather than per struct local.
#[test]
fn two_struct_fields_released_once_each_are_accepted() {
    let report = gate_report(
        r#"
هيكل زوج_مؤشر { أ: مؤشر<عدد> ، ب: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: زوج_مؤشر
    س.أ = حجز(8)
    س.ب = حجز(8)
    تحرير(س.أ)
    تحرير(س.ب)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_sites_checked, 2);
}

/// A store through a field-carried handle (`*س.ع = 42`) must be a real store
/// through the loaded pointer. It used to be lowered into a temporary read of
/// `*س.ع` and then optimized away, so the write never reached memory.
#[test]
fn a_field_carried_pointer_write_is_a_real_store() {
    let (mir, mut sema) = lower_production(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    س.ع = حجز(8)
    غير_آمن {
        *س.ع = 42
    }
    تحرير(س.ع)
}
"#,
    );

    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "field_write",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the field-carried write fixture");

    assert!(
        ir.contains("store i64 42"),
        "the field-carried pointer store is missing, IR:\n{}",
        ir
    );
}

/// The write counterpart of the read-after-release rule: storing through a
/// field-carried handle after its release is use-after-release (U1).
#[test]
fn a_field_carried_write_after_release_is_release_u1() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد> }

دالة الرئيسية() {
    متغير س: صندوق
    س.ع = حجز(8)
    تحرير(س.ع)
    غير_آمن {
        *س.ع = 7
    }
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report.dblfree_sites_checked, 2,
        "the release and the write through the field are both judged"
    );
}

// ============================================================================
// Caller-visible pointee effects (continuation 14). A reference parameter
// names caller memory: a store, release or read beneath it is a callee effect
// applied at the call site, where the pointee identity is known.
// ============================================================================

/// `ص.ع = هـ` inside a `&صندوق` callee reaches the caller's `س.ع`: releasing
/// `هـ` and then `س.ع` is a double release of one allocation.
#[test]
fn a_ref_parameter_field_write_reaches_the_caller_field() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد>, ق: عدد }

دالة ضع(ص: &صندوق, هـ: مؤشر<عدد>) {
    غير_آمن {
        ص.ع = هـ
        ص.ق = 5
    }
}

دالة الرئيسية() {
    متغير س: صندوق
    متغير هـ = حجز(8)
    ضع(&س, هـ)
    تحرير(هـ)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    // The literal store into `ص.ق` overwrites nothing that carries a handle,
    // so it is not an evidence gap.
    assert_eq!(report.dblfree_unanchored_count, 0);
}

/// The caller-visible write is judged at the call site: releasing the field
/// once is exactly-once, and no site falls outside the evidence scope.
#[test]
fn a_ref_parameter_field_write_released_once_is_accepted() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد>, ق: عدد }

دالة ضع(ص: &صندوق, هـ: مؤشر<عدد>) {
    غير_آمن {
        ص.ع = هـ
    }
}

دالة الرئيسية() {
    متغير س: صندوق
    ضع(&س, حجز(8))
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
    assert_eq!(report.dblfree_unanchored_count, 0);
}

/// Reading `*ص.ع` through the reference parameter is an access to the caller's
/// field; after the caller released that allocation it is U1 at the call site.
#[test]
fn a_ref_parameter_field_read_after_caller_release_is_release_u1() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد>, ق: عدد }

دالة ضع(ص: &صندوق, هـ: مؤشر<عدد>) {
    غير_آمن {
        ص.ع = هـ
    }
}

دالة اقرأ(ص: &صندوق) -> عدد {
    غير_آمن {
        رجع *ص.ع
    }
}

دالة الرئيسية() {
    متغير س: صندوق
    متغير هـ = حجز(8)
    ضع(&س, هـ)
    تحرير(هـ)
    متغير ق = اقرأ(&س)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// A release two calls up (`نظف(&س) → حرر_العقدة(ص)`) composes through the
/// summaries: the caller's own release of the field is a second release.
#[test]
fn a_pointee_effect_passes_through_an_intermediate_callee() {
    let report = gate_report(
        r#"
هيكل صندوق { ع: مؤشر<عدد>, ق: عدد }

دالة حرر_العقدة(ص: &صندوق) {
    غير_آمن {
        متغير ل = ص.ع
        تحرير(ل)
    }
}

دالة ضع(ص: &صندوق, هـ: مؤشر<عدد>) {
    غير_آمن {
        ص.ع = هـ
    }
}

دالة نظف(س: &صندوق) {
    حرر_العقدة(س)
}

دالة الرئيسية() {
    متغير س: صندوق
    متغير هـ = حجز(8)
    ضع(&س, هـ)
    نظف(&س)
    تحرير(س.ع)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.dblfree_unanchored_count, 0);
}

// ============================================================================
// Owned heap-string provenance (continuation 15). The shipping backend
// materialises a string literal stored into an owning slot with
// `shahin_strdup` and frees a `Str` place at scope exit with `shahin_free`,
// so a literal-backed string local is an owned allocation: an explicit
// `تحرير` does not retire the scheduled drop, and the runtime does not null
// on free. Every second destruction below is a real double free.
// ============================================================================

/// The second explicit release is on the same allocation; the scope drop is a
/// third destruction of it.
#[test]
fn a_string_literal_local_freed_twice_is_rejected() {
    let report = gate_report(
        r#"
دالة الرئيسية() {
    متغير أ: نص = "مرحبا"
    تحرير(أ)
    تحرير(أ)
}
"#,
    );

    assert!(report.dblfree_violation_count >= 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// A maker returning a string literal hands the caller a heap copy (the
/// backend strdups the constant at the return), so releasing it once and then
/// dropping it at scope exit frees one allocation twice.
#[test]
fn a_maker_string_released_once_is_rejected_at_the_scope_drop() {
    let report = gate_report(
        r#"
دالة صنع() -> نص {
    أرجع "مرحبا"
}

دالة الرئيسية() {
    متغير أ = صنع()
    تحرير(أ)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-R1"),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.dblfree_unanchored_count, 0);
}

/// Two explicit releases plus the scope drop: both follow-up destructions are
/// counter-evidence.
#[test]
fn a_maker_string_freed_twice_is_rejected() {
    let report = gate_report(
        r#"
دالة صنع() -> نص {
    أرجع "مرحبا"
}

دالة الرئيسية() {
    متغير أ = صنع()
    تحرير(أ)
    تحرير(أ)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 2);
    assert_eq!(
        report
            .diagnostics
            .iter()
            .filter(|d| d.code == "DBLFREE-RELEASE-R1")
            .count(),
        2
    );
    assert_eq!(report.dblfree_unanchored_count, 0);
}

/// `تحرير(س.محتوي)` reads the field into an unnamed temp; the backend gives
/// the temp its own duplicate, and the temp's scheduled drop frees that
/// duplicate again — a double free of the duplicate, not of the field.
#[test]
fn a_string_struct_field_freed_twice_is_rejected() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    تحرير(س.محتوي)
    تحرير(س.محتوي)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 2);
    assert_eq!(
        report
            .diagnostics
            .iter()
            .filter(|d| d.code == "DBLFREE-RELEASE-R1")
            .count(),
        2
    );
    assert_eq!(report.dblfree_unanchored_count, 0);
}

/// Moving a whole string local into a binding nulls the source
/// (mir_to_ir `move_local_after`), so only the destination is dropped and the
/// allocation is destroyed exactly once.
#[test]
fn an_owned_string_move_transfers_the_handle_and_stays_accepted() {
    let report = gate_report(
        r#"
دالة الرئيسية() {
    متغير أ: نص = "مرحبا"
    متغير ب = أ
    اطبع(ب)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// A consuming field read into a named local is a projected move (the move
/// carrier authorizes it), so the binding is the field's new owner and the
/// struct's field drop is retired: exactly one release. Only the handle
/// handed to `اطبع` is coverage.
#[test]
fn a_string_field_read_into_a_named_local_is_a_move_and_is_accepted() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    متغير ل = س.محتوي
    اطبع(ل)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
    // `اطبع(ل)` reaches `print_str`, which only reads the handle's bytes
    // (`printf` + null guard in `src/qamar/runtime.c`), frees nothing and
    // retains nothing. The site is judged evidence, not coverage-only.
    assert_eq!(
        report.dblfree_unanchored_count, 0,
        "a read-only print handle is no longer an unanchored site"
    );
    assert_eq!(
        report.dblfree_sites_checked, 3,
        "the print access stays among the examined sites"
    );
}

/// A string ELEMENT read hands the binding a fresh duplicate (the array keeps
/// its own element), so reading an element and letting both the binding and
/// the array release what they own is exactly-once destruction.
#[test]
fn a_string_array_element_read_is_accepted() {
    let report = gate_report(
        r#"
دالة الرئيسية() {
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    متغير ش = أ[0]
    اطبع(ش)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// Releasing the duplicate obtained from an element read and then reading the
/// binding again is use-after-release, judged like any other released handle.
#[test]
fn a_string_array_element_read_after_release_is_u1() {
    let report = gate_report(
        r#"
دالة الرئيسية() {
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    متغير ش = أ[0]
    تحرير(ش)
    اطبع(ش)
}
"#,
    );

    assert!(report.dblfree_violation_count >= 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "DBLFREE-RELEASE-U1"),
        "expected DBLFREE-RELEASE-U1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// An indexed store copies the value into the container (the array owns a
/// duplicate); the source binding keeps its allocation and stays usable.
#[test]
fn a_string_array_element_store_keeps_the_source_binding_live() {
    let report = gate_report(
        r#"
دالة الرئيسية() {
    متغير ب = "ب"
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    أ[1] = ب
    اطبع(ب)
    اطبع(أ[1])
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// `أ[ف] = قيمة` must lower to `shahin_array_set`, and `متغير ش = أ[ف]` must
/// hand the accessor the binding's own slot. Reading the LHS through
/// `shahin_array_get` and writing into that dead temporary silently lost the
/// store; a separate read temporary also made the temp and the binding two
/// owners of one duplicate.
#[test]
fn an_indexed_store_calls_array_set_and_a_read_binds_in_place() {
    let (mir, _sema) = lower_production(
        r#"
دالة الرئيسية() {
    متغير ب = "ب"
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    أ[1] = ب
    متغير ش = أ[0]
    اطبع(ش)
}
"#,
    );
    let f = main_function(&mir);

    let mut array_sets = 0;
    let mut read_destination: Option<LocalId> = None;
    for block in &f.blocks {
        if let Terminator::Call {
            func, destination, ..
        } = &block.terminator
        {
            let Operand::Constant(_, Constant::String(sym)) = func else {
                continue;
            };
            match sym.as_str() {
                "shahin_array_set" => array_sets += 1,
                "shahin_array_get" => {
                    read_destination = destination.as_ref().map(|(place, _)| place.local());
                }
                _ => {}
            }
        }
    }

    // Two literal stores plus `أ[1] = ب`.
    assert_eq!(array_sets, 3);
    let dest = read_destination.expect("the element read must have a destination");
    assert_eq!(
        f.locals[dest].name.as_deref(),
        Some("ش"),
        "the element read must write the binding's slot, not a temporary"
    );
}

/// The same store defect dropped numeric writes: `أ[ف] = قيمة` took the
/// generic LHS path (an element READ into a dead temporary) instead of calling
/// `shahin_array_set`, so the array never received the value.
#[test]
fn an_indexed_numeric_store_calls_array_set() {
    let (mir, _sema) = lower_production(
        r#"
دالة الرئيسية() {
    متغير أ = [1, 2]
    أ[0] = 7
    اطبع(أ[0])
}
"#,
    );
    let f = main_function(&mir);
    let sets = f
        .blocks
        .iter()
        .filter(|b| {
            matches!(
                &b.terminator,
                Terminator::Call {
                    func: Operand::Constant(_, Constant::String(sym)),
                    ..
                } if sym == "shahin_array_set"
            )
        })
        .count();
    // Two literal elements plus `أ[0] = 7`.
    assert_eq!(sets, 3);
}

/// A `مصفوفة<نص>` parameter must carry its ELEMENT type. The lexer normalizes
/// `ة` to `ه`, and the array arm of type resolution only knew the `ة` spelling,
/// so the annotation collapsed to `Array<Unknown>`: the parameter was a bare
/// handle, an element read inside the callee typed its destination with the
/// array itself, and the value reached `اطبع` as the wrong overload.
#[test]
fn an_array_parameter_keeps_its_element_type() {
    let (mir, sema) = lower_production(
        r#"
دالة اقرا(م: مصفوفة<نص>) {
    اطبع(م[0])
}

دالة الرئيسية() {
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    اقرا(أ)
}
"#,
    );
    let callee = mir
        .iter()
        .find(|f| f.param_count == 1 && !f.is_entry)
        .expect("the callee must be lowered");
    let param_ty = sema
        .type_id_to_shahin_type_opt(callee.locals[0].ty)
        .expect("the parameter type must resolve");
    match param_ty {
        ShahinType::Array(inner, _) => assert!(
            matches!(*inner, ShahinType::Str),
            "element type must be نص, got {:?}",
            *inner
        ),
        other => panic!("parameter must be an array, got {:?}", other),
    }
}

/// The parameter path has no inference fallback: an element read through a
/// `مصفوفة<نص>` parameter is judged and accepted (the accessor's duplicate is
/// owned by the temporary and released once).
#[test]
fn an_array_parameter_element_read_is_accepted() {
    let report = gate_report(
        r#"
دالة اقرا(م: مصفوفة<نص>) {
    اطبع(م[0])
}

دالة الرئيسية() {
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    اقرا(أ)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

// ============================================================================
// By-value parameter borrows (continuation 20). A by-value `نص`/struct
// parameter is CALLER memory: the front end hands the callee a `Copy`, and the
// allocation belongs to the caller's scope. The callee may read it, bind it,
// store it into a field, or return it — but every owning destination must
// receive its own duplicate so the caller's drop stays exactly-once.

/// The `define` chunk of `ir` that contains every needle, so a per-function
/// assertion cannot be satisfied by a different lowered function.
fn function_ir_containing<'a>(ir: &'a str, needles: &[&str]) -> &'a str {
    let mut starts: Vec<usize> = ir.match_indices("define ").map(|(i, _)| i).collect();
    if starts.is_empty() {
        panic!("no function definitions in IR:\n{}", ir);
    }
    starts.push(ir.len());
    for window in starts.windows(2) {
        let chunk = &ir[window[0]..window[1]];
        if needles.iter().all(|needle| chunk.contains(needle)) {
            return chunk;
        }
    }
    panic!("no function containing {:?} in IR:\n{}", needles, ir);
}

/// A string VALUE (the result of an `i8*` load) must never be used as the
/// ADDRESS of a later load. The old field-store lowering loaded the borrowed
/// field twice and dereferenced the loaded pointer (`0xc0000005` at runtime).
fn assert_no_loaded_string_is_used_as_an_address(ir: &str) {
    let mut loaded_strings: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in ir.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('%') else {
            continue;
        };
        let Some((reg, rhs)) = rest.split_once(" = ") else {
            continue;
        };
        let reg = format!("%{}", reg.trim());
        if rhs.starts_with("load i8*, i8** ") {
            loaded_strings.insert(reg);
        } else if rhs.starts_with("load ") {
            if let Some(address) = rhs.split_whitespace().last() {
                assert!(
                    !loaded_strings.contains(address),
                    "a loaded i8* value ({}) is used as a load address: {}",
                    address,
                    line
                );
            }
        }
    }
}

/// `متغير ص = س` where `س: نص` is a by-value parameter: the binding must own a
/// duplicate. Without it the binding and the caller free one allocation.
#[test]
fn a_string_parameter_bound_to_a_local_is_duplicated() {
    let (mir, mut sema) = lower_production(
        r#"
دالة نسخ_نص(س: نص) {
    متغير ص = س
    اطبع(ص)
}

دالة الرئيسية() {
    متغير ن = "س"
    نسخ_نص(ن)
}
"#,
    );
    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "str_param_bind",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the string-parameter binding fixture");

    let callee = function_ir_containing(&ir, &["i8* %param_", "print_str"]);
    assert!(
        callee.contains("@shahin_strdup"),
        "the parameter binding must duplicate the caller's string, callee IR:\n{}",
        callee
    );
}

/// `إرجع س` for `س: نص` must duplicate: the returned pointer becomes the
/// caller's own allocation while the callee leaves the parameter untouched.
#[test]
fn a_string_parameter_returned_is_duplicated() {
    let (mir, mut sema) = lower_production(
        r#"
دالة هو(س: نص) -> نص {
    إرجع س
}

دالة الرئيسية() {
    متغير ن = هو("س")
    اطبع(ن)
}
"#,
    );
    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "str_param_return",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the string-parameter return fixture");

    let callee = function_ir_containing(&ir, &["ret i8*"]);
    assert!(
        callee.contains("@shahin_strdup"),
        "returning a by-value string parameter must duplicate it, callee IR:\n{}",
        callee
    );
}

/// `إرجع س` for `س: صندوق` (sret): the aggregate written into the caller's
/// buffer must carry duplicated strings, otherwise the caller's drop frees an
/// allocation the callee still owns.
#[test]
fn a_struct_parameter_returned_is_deep_copied_into_sret() {
    let (mir, mut sema) = lower_production(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة هو(س: صندوق) -> صندوق {
    إرجع س
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    متغير ت = هو(س)
    اطبع(ت.محتوي)
}
"#,
    );
    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "struct_param_return",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the struct-parameter return fixture");

    let callee = function_ir_containing(&ir, &["sret(", "%sret_ptr"]);
    assert!(
        callee.contains("@shahin_strdup"),
        "the sret copy of a by-value struct parameter must duplicate its strings, callee IR:\n{}",
        callee
    );
    assert_no_loaded_string_is_used_as_an_address(&ir);
}

/// `ص.محتوي = س.محتوي` with `س` a by-value struct parameter: the field store
/// must duplicate the borrowed string (the destination field owns its copy)
/// and must load the source field exactly once.
#[test]
fn a_field_store_from_a_parameter_field_duplicates_the_string() {
    let (mir, mut sema) = lower_production(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة انسخ(س: صندوق) {
    متغير ص = صندوق { محتوي: "ب", عدد: 2 }
    ص.محتوي = س.محتوي
    اطبع(ص.محتوي)
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    انسخ(س)
}
"#,
    );
    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "field_store_param",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the field-store fixture");

    let callee = function_ir_containing(&ir, &["%param_0", "print_str"]);
    let duplicates = callee.matches("@shahin_strdup").count();
    assert!(
        duplicates >= 2,
        "the literal field and the borrowed parameter field each need a duplicate, found {} in:\n{}",
        duplicates,
        callee
    );
    assert_no_loaded_string_is_used_as_an_address(&ir);
}

/// The whole legal borrow family — struct literal from parameter fields, a
/// field overwrite from a parameter field, a return, a string parameter bound
/// to a local and returned — is exactly-once from the caller's side.
#[test]
fn the_parameter_borrow_family_is_accepted() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة نسخ(س: صندوق) -> صندوق {
    متغير ص = صندوق { محتوي: س.محتوي, عدد: س.عدد }
    ص.محتوي = س.محتوي
    إرجع ص
}

دالة نصي(أ: نص) -> نص {
    متغير ب = أ
    إرجع ب
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    متغير ت = نسخ(س)
    متغير ن = نصي("س")
    اطبع(ت.محتوي)
    اطبع(ن)
}
"#,
    );

    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// A named local whose last read is the `Return` itself must not be dropped
/// before it. The escape-pass walk used to look only at instruction reads and
/// scheduled a scope-exit drop for the returned aggregate in the preceding
/// block (drop-then-move: DBLFREE-R2 and a use-after-return at runtime).
#[test]
fn a_returned_local_is_not_dropped_before_the_return() {
    let source = r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة صنع() -> صندوق {
    متغير ص = صندوق { محتوي: "ب", عدد: 2 }
    اطبع(ص.محتوي)
    إرجع ص
}

دالة الرئيسية() {
    متغير ت = صنع()
    اطبع(ت.محتوي)
}
"#;
    let (mir, _sema) = lower_production(source);
    let callee = mir
        .iter()
        .find(|f| f.returns_struct && !f.is_entry)
        .expect("the struct-returning callee must be lowered");

    let returned: std::collections::HashSet<LocalId> = callee
        .blocks
        .iter()
        .filter_map(|block| match &block.terminator {
            Terminator::Return {
                value: Some(Operand::Copy(_, place) | Operand::Move(_, place)),
            } if place.is_simple() => Some(place.local()),
            _ => None,
        })
        .collect();
    assert!(
        !returned.is_empty(),
        "the callee must return a simple local; blocks = {:?}",
        callee.blocks
    );

    for block in &callee.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                assert!(
                    !returned.contains(&place.local()),
                    "local {} is returned but dropped at block {} before the Return",
                    place.local(),
                    block.id
                );
            }
        }
    }

    let report = gate_report(source);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
}

/// A callee-side release of a by-value struct parameter's field frees the
/// duplicate the backend materialises for the field read, and the anonymous
/// temporary's scope drop frees it again. The read was outside the anchored
/// evidence scope, so the gate Accepted the program and it crashed with
/// STATUS_HEAP_CORRUPTION (0xc0000374). The duplicate is now an anchored
/// allocation and the pair is the double release it is.
#[test]
fn a_callee_release_of_a_by_value_parameter_field_is_rejected() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة فرغ(س: صندوق) {
    تحرير(س.محتوي)
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "أ", عدد: 1 }
    فرغ(س)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == shahin::ownership_gate::OGA_DB_FREE_RELEASE_R1),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report.dblfree_gap_count, 0,
        "the duplicate must be anchored, not a coverage gap"
    );
}

/// The same release through a named binding: the binding owns its duplicate of
/// the parameter field, so `تحرير(ن)` plus the binding's scope drop is a double
/// release of that duplicate (DBLFREE-RELEASE-R1).
#[test]
fn a_callee_release_of_a_named_parameter_field_copy_is_rejected() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة فرغ(س: صندوق) {
    متغير ن = س.محتوي
    تحرير(ن)
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "أ", عدد: 1 }
    فرغ(س)
}
"#,
    );

    assert_eq!(report.dblfree_violation_count, 1);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == shahin::ownership_gate::OGA_DB_FREE_RELEASE_R1),
        "expected DBLFREE-RELEASE-R1, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.dblfree_gap_count, 0);
}

/// Reading a by-value parameter's field is a borrow, not a move: the callee may
/// bind it as many times as it likes (each binding owns its own duplicate) and
/// the caller still owns and drops its field exactly once. Before the
/// parameter-borrow rule reached the Polonius phase-3 scan, the second bind was
/// reported as a use-after-move (E40001).
#[test]
fn a_by_value_parameter_field_may_be_read_twice() {
    let report = gate_report(
        r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة اقرا(س: صندوق) {
    متغير أ = س.محتوي
    متغير ب = س.محتوي
    اطبع(أ)
    اطبع(ب)
    اطبع(س.محتوي)
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "أ", عدد: 1 }
    اقرا(س)
}
"#,
    );

    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

/// Reading a string field through a reference parameter lowers as
/// `temp = *س; temp2 = temp.محتوي`. The whole-pointee copy used to be a raw
/// shallow load, so the copy's scope drop freed the CALLER's string and the
/// caller's own drop freed it again: the gate Accepted the program and it died
/// with STATUS_HEAP_CORRUPTION (0xc0000374; `probe_ref_read_only`). The copy
/// must own a duplicate of every heap-string leaf, exactly like a field read.
#[test]
fn a_reference_parameter_pointee_copy_duplicates_its_owned_strings() {
    let source = r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة اطبع_الاسم(س: &صندوق) {
    اطبع(س.محتوي)
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "أ", عدد: 1 }
    اطبع_الاسم(&س)
}
"#;
    let (mir, mut sema) = lower_production(source);
    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "ref_pointee_copy",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the reference-pointee copy fixture");

    let callee = function_ir_containing(&ir, &["{ i8*, i64 }* %param_0", "print_str"]);
    let duplicates = callee.matches("@shahin_strdup").count();
    assert!(
        duplicates >= 2,
        "the pointee copy must duplicate the caller's string before its drop \
         (expected the copy's duplicate plus the field read's duplicate), callee IR:\n{}",
        callee
    );

    let report = gate_report(source);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.dblfree_gap_count, 0);
}

// ═══════════════════════════════════════════════════════════════════════
// Arrays: move facts, by-value reads, and non-cloneable transfers
//
// `مصفوفة<...>` owns a runtime handle with no deep-copy helper. Before the
// ArrayLiteral type-resolution arm existed, `متغير أ = ["س"]` had no arena
// type, so `متغير ب = أ` and `حاوية { أسماء: أ }` lowered as Copy of an owning
// handle: the source and the destination BOTH destroyed one array
// (STATUS_HEAP_CORRUPTION 0xc0000374, measured). These tests pin the three
// resulting contracts.
// ═══════════════════════════════════════════════════════════════════════

/// `متغير ب = أ` on an array binding is a MOVE: the MIR carries a real
/// `Operand::Move` and exactly one drop of the single handle.
#[test]
fn an_array_binding_transfer_is_a_move_with_a_single_release() {
    let source = r#"
دالة الرئيسية() {
    متغير أ = ["س", "ص"]
    متغير ب = أ
    اطبع(ب[0])
}
"#;
    let (mir, mut sema) = lower_production(source);
    let report = gate_report(source);
    assert_eq!(
        report.use_after_move_count, 0,
        "a transfer followed by a read of the DESTINATION is not a use-after-move"
    );
    assert_eq!(report.false_move_count, 0);
    assert_eq!(report.false_copy_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let f = main_function(&mir);
    let has_move = f.blocks.iter().any(|b| {
        b.instructions.iter().any(|ins| {
            matches!(
                ins,
                Instruction::Assign(_, Rvalue::Use(_, Operand::Move(_, _)))
            )
        })
    });
    assert!(
        has_move,
        "the array transfer must lower as a Move, MIR: {:#?}",
        f.blocks
    );

    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "array_move_bind",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the array binding transfer");
    assert_eq!(
        ir.matches("call void @shahin_array_free").count(),
        1,
        "one handle, one release — the moved-from binding must not release too:\n{}",
        ir
    );
}

/// Using an array binding after it was moved into a struct literal is
/// use-after-move counter-evidence (the gate's UAM axis), not a silent Copy.
#[test]
fn using_an_array_after_moving_it_into_a_struct_is_rejected() {
    let source = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة الرئيسية() {
    متغير أ = ["س", "ص"]
    متغير ح = حاوية { أسماء: أ }
    اطبع(أ[1])
}
"#;
    let report = gate_report(source);
    assert!(
        report.use_after_move_count >= 1,
        "expected the array binding to be consumed by the struct literal, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert!(
        report.diagnostics.iter().any(|d| d.code == "OGA-UAM-USE"),
        "expected OGA-UAM-USE, got {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
}

/// A field read out of a by-value parameter is a BORROW of caller memory:
/// the callee must neither null the caller's field nor schedule a drop for
/// its temporary. Before this rule `اطبع(س.أسماء[0])` freed the caller's
/// array inside the callee and the caller freed it again.
#[test]
fn an_array_field_of_a_by_value_parameter_is_read_as_a_borrow() {
    let source = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة اقرا(س: حاوية) {
    اطبع(س.أسماء[0])
}

دالة الرئيسية() {
    اقرا(حاوية { أسماء: ["س", "ص"] })
}
"#;
    let (mir, mut sema) = lower_production(source);
    let report = gate_report(source);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let ir = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "byval_array_field_read",
        &mut sema,
        &Default::default())
    .expect("generate LLVM IR for the by-value array-field read");
    let callee = function_ir_containing(&ir, &["shahin_array_get"]);
    assert!(
        !callee.contains("shahin_array_free"),
        "the callee read a borrowed field and must release nothing:\n{}",
        callee
    );
}

/// Copying a whole by-value aggregate whose field owns an array has no
/// deep-copy implementation: the backend fails closed instead of aliasing one
/// handle into two owners.
#[test]
fn copying_a_parameter_aggregate_with_an_array_field_fails_closed() {
    let source = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة انسخ(س: حاوية) {
    متغير ص = س
    اطبع(ص.أسماء[0])
}

دالة الرئيسية() {
    انسخ(حاوية { أسماء: ["س", "ص"] })
}
"#;
    let (mir, mut sema) = lower_production(source);
    let err = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "byval_array_copy",
        &mut sema,
        &Default::default())
    .expect_err("a shallow copy of caller memory must fail closed");
    assert!(
        err.contains("deep-copy"),
        "the failure must name the missing deep copy, got: {}",
        err
    );
}

/// A read-only by-value parameter is caller memory: the callee never destroys
/// it, so the absence of a callee-side drop is the correct shape, not a
/// missing drop. A parameter the callee REASSIGNS is still judged (the new
/// value is callee-owned).
#[test]
fn a_read_only_by_value_parameter_needs_no_callee_drop() {
    let source = r#"
هيكل حاوية {
    الاسم: نص
}

دالة تجاهل(س: حاوية) {
    اطبع("تم")
}

دالة الرئيسية() {
    متغير ح = حاوية { الاسم: "س" }
    تجاهل(ح)
}
"#;
    let report = gate_report(source);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report
            .diagnostics
            .iter()
            .map(|d| &d.code)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
}
