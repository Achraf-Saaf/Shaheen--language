//! AO-STRUCT-LAYOUT-01 — user-struct field layout must come from one authority.
//!
//! Defect (DEBT-E2E-01 in `docs/compiler/AO-E2E-SWEEP-01.md`): on the arena path
//! `هيكل نقطة { س: عدد, ص: عدد }` with `نقطة { س: 10, ص: 20 }` then `اطبع(ن.س)` printed
//! **20**. The emitted IR stored both fields through slot 0 of a `{ i32 }` view of a
//! `{ i64, i64 }` alloca:
//!
//! ```text
//! %3 = getelementptr { i32 }, { i32 }* %1, i32 0, i32 0   ; store i64 10
//! %4 = getelementptr { i32 }, { i32 }* %1, i32 0, i32 0   ; store i64 20  <- same slot
//! ```
//!
//! Root cause, in `src/mir_to_ir.rs`: `Rvalue::StructConstruct` discards its own
//! `result_ty` TypeId (`result_ty: _`), and both `StructConstruct` and `FieldAccess`
//! resolve the slot by *struct name*. On the arena path the user struct is not
//! registered under that name, so `get_struct_field_offset` reaches its tail
//! `0 // Default to first field` and `get_struct_ir_type` returns a default aggregate.
//! The compiler then silently mis-addresses memory: wrong value, exit 0, no diagnostic.
//!
//! Contract asserted here: the MIR `TypeId` is the layout authority, the name is only a
//! fallback, and an unresolvable layout must be reported rather than defaulted.

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

/// The same two-field struct from the defect report.
const TWO_FIELD_PROGRAM: &str = r#"
دالة رئيسي() {
    متغير ن = نقطة { س: 10, ص: 20 }
    اطبع(ن.س)
}

هيكل نقطة {
    س: عدد
    ص: عدد
}
"#;

/// Reads the FIRST field of a three-field struct, which can only be answered
/// correctly if slot resolution is real rather than defaulted.
const THREE_FIELD_PROGRAM: &str = r#"
دالة رئيسي() {
    متغير ن = مثلث { أول: 7, ثانٍ: 8, ثالث: 9 }
    اطبع(ن.أول)
    اطبع(ن.ثالث)
}

هيكل مثلث {
    أول: عدد
    ثانٍ: عدد
    ثالث: عدد
}
"#;

struct Compiled {
    ir: String,
    errors: Vec<String>,
}

/// Drives the arena pipeline exactly as `main.rs --arena` does: convert, analyze,
/// lower to MIR, generate IR.
fn compile_arena(source: &str) -> Compiled {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "fixture must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let registry = build_std_trait_registry();
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&registry);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    assert!(
        errors.is_empty(),
        "fixture must reach codegen, got {:?}",
        errors
    );
    let ir = generate_ir_from_mir(
        &fns,
        "layout_module",
        &mut sema,
        &HashMap::new(),
        &HashMap::new(),
    )
    .expect("IR generation");
    Compiled { ir, errors }
}

/// Collects every `getelementptr` that addresses a slot of a `{ i64, i64 }` alloca.
fn field_geps(ir: &str) -> Vec<String> {
    ir.lines()
        .filter(|l| l.contains("getelementptr"))
        .map(|l| l.trim().to_string())
        .collect()
}

#[test]
fn sl01_struct_literal_stores_each_field_into_its_own_slot() {
    let c = compile_arena(TWO_FIELD_PROGRAM);
    // The two field stores must not both name index 0 of the same aggregate.
    let stores: Vec<&str> =
        c.ir.lines()
            .filter(|l| l.contains("getelementptr") && l.contains("i32 0, i32"))
            .collect();
    assert!(
        stores.len() >= 2,
        "expected field-addressing GEPs, got:\n{}",
        c.ir
    );
    let distinct: std::collections::HashSet<&str> = stores
        .iter()
        .map(|l| l.split('=').nth(1).unwrap_or(l).trim())
        .collect();
    assert!(
        distinct.len() >= 2,
        "field stores must address different slots; every store shares one GEP shape:\n{}",
        stores.join("\n")
    );
    // A `{ i32 }` view of a struct whose fields are `عدد` (i64) is mis-addressed memory.
    assert!(
        !c.ir.contains("getelementptr { i32 }, { i32 }*"),
        "`عدد` fields must not be addressed through an i32 aggregate:\n{}",
        field_geps(&c.ir).join("\n")
    );
}

#[test]
fn sl02_three_field_struct_reads_first_and_last_slots() {
    let c = compile_arena(THREE_FIELD_PROGRAM);
    // Same fabrication as DEBT-E2E-01 but for a read: a `{ i32 }` view of a
    // three-`عدد` struct addresses memory that does not exist in the aggregate.
    assert!(
        !c.ir.contains("getelementptr { i32 }, { i32 }*"),
        "a three-field `عدد` struct must not be read through an i32 aggregate:\n{}",
        field_geps(&c.ir).join("\n")
    );
    assert!(
        c.ir.contains("{ i64, i64, i64 }"),
        "the aggregate view must be the declared three-field layout:\n{}",
        field_geps(&c.ir).join("\n")
    );
    let gep_slots: Vec<String> =
        c.ir.lines()
            .filter(|l| l.contains("getelementptr") && l.contains("i32 0, i32 "))
            .map(|l| {
                l.rsplit("i32 0, i32 ")
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(',')
                    .trim()
                    .to_string()
            })
            .collect();
    assert!(
        gep_slots.iter().any(|s| s == "2"),
        "reading `ن.ثالث` must address slot 2, GEP slots seen: {:?}",
        gep_slots
    );
    assert!(
        gep_slots.iter().any(|s| s == "0"),
        "reading `ن.أول` must address slot 0, GEP slots seen: {:?}",
        gep_slots
    );
}

/// The end-to-end face of the same defect: the program must PRINT the field it read.
/// Registered in `tests/e2e_execution_sweep.rs` as DEBT-E2E-01; this cell is the
/// unit-level witness so a regression names the layout, not just a wrong number.
#[test]
fn sl03_field_types_follow_the_declaration_not_a_default() {
    let c = compile_arena(TWO_FIELD_PROGRAM);
    // `عدد` lowers to i64. The defect stored an i64 *through an i32 pointer*, which is
    // invalid IR that llc tolerated and then mis-read. An ordinary
    // `store i64 %v, i64* %slot` is fine, so the assertion targets the mismatch only.
    let mismatched: Vec<&str> =
        c.ir.lines()
            .filter(|l| {
                let l = l.trim();
                l.starts_with("store i64 ") && (l.contains(" i32* ") || l.contains(" i32*"))
            })
            .collect();
    assert!(
        mismatched.is_empty(),
        "i64 values must not be stored through an i32 field view:\n{}",
        mismatched.join("\n")
    );
}
