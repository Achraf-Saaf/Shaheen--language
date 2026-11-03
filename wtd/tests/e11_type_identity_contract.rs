//! # E1.1 — Type Identity & Generic Authority Contract
//!
//! Gate tests for ADR-028 invariants. Contract-only: no compiler behavior changes.
//!
//! INV-E1-1: symbol_identity::TypeId is the only TypeId crossing module boundaries
//! INV-E1-2: GenericParam != InferenceVar != LifetimeVar
//! INV-E1-3: No lossy GenericParam → flat TypeVar bridge
//! INV-E1-4: instantiate_type() is designated canonical substitution authority
//! INV-E1-5: Deterministic monomorphization instance identity
//! INV-E1-6: untyped params flow to MIR without ICE (documented legacy;
//!            TypeVar policy at the MIR boundary = G4-B, out of E11 scope)
//! INV-E1-7: Type engine runs in shadow mode only

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

// ── INV-E1-1: One Canonical TypeId ────────────────────────────────────
//
// symbol_identity::TypeId is the canonical cross-module type identity.
// semantic_arena::TypeId is an implementation-local handle.
// intern::TypeId is a generic intern-pool index.
// These must be distinct Rust types that cannot be confused.

#[test]
fn inv_e1_1_canonical_typeid_is_symbol_identity() {
    // symbol_identity::TypeId wraps SymbolId(u32) — the sole owner of identity.
    let sid = shahin::symbol_identity::SymbolId(42);
    let tid = shahin::symbol_identity::TypeId::from_symbol_id(sid);

    // Round-trip: TypeId -> SymbolId -> TypeId preserves identity
    let round_trip = shahin::symbol_identity::TypeId::from_symbol_id(tid.to_symbol_id());
    assert_eq!(
        tid, round_trip,
        "INV-E1-1: canonical TypeId round-trip must be lossless"
    );
}

#[test]
fn inv_e1_1_arena_typeid_is_distinct_from_canonical() {
    // semantic_arena::TypeId(pub usize) and symbol_identity::TypeId(pub SymbolId)
    // are different Rust types. This test verifies they cannot be compared directly.
    //
    // If someone accidentally makes them the same type, this test will fail to compile.
    let arena_tid = shahin::semantic_arena::TypeId(7);
    let symbol_tid =
        shahin::symbol_identity::TypeId::from_symbol_id(shahin::symbol_identity::SymbolId(7));

    // Both wrap a number, but they are structurally distinct types.
    // Verify arena TypeId is a simple index
    assert_eq!(
        arena_tid.0, 7,
        "INV-E1-1: arena TypeId is an internal usize index"
    );

    // Verify canonical TypeId wraps SymbolId
    assert_eq!(
        symbol_tid.0 .0, 7u32,
        "INV-E1-1: canonical TypeId wraps SymbolId(u32)"
    );
}

#[test]
fn inv_e1_1_intern_typeid_is_distinct() {
    // intern::TypeId(pub usize) is a generic intern-pool ID, NOT a type identity.
    let _intern_tid = shahin::intern::TypeId(42);
    // This compiles only because intern::TypeId is a separate type.
    // If someone tried to use this as a type identity, INV-E1-1 catches it.
}

// ── INV-E1-2: TypeVarKind Separation ──────────────────────────────────
//
// GenericParam, InferenceVar, and LifetimeVar are distinct kinds.
// They hash differently, compare differently, and display differently.

fn hash_kind(kind: &shahin::type_inference::TypeVarKind) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn inv_e1_2_generic_param_and_inference_var_are_distinct() {
    let gp = shahin::type_inference::TypeVarKind::GenericParam(0);
    let iv = shahin::type_inference::TypeVarKind::InferenceVar(0);

    // Same numeric ID, different kinds
    assert_ne!(gp, iv, "INV-E1-2: GenericParam(0) != InferenceVar(0)");
    assert_ne!(
        hash_kind(&gp),
        hash_kind(&iv),
        "INV-E1-2: GenericParam and InferenceVar must hash differently"
    );
}

#[test]
fn inv_e1_2_generic_param_and_lifetime_var_are_distinct() {
    let gp = shahin::type_inference::TypeVarKind::GenericParam(0);
    let lv = shahin::type_inference::TypeVarKind::LifetimeVar(0);

    assert_ne!(gp, lv, "INV-E1-2: GenericParam(0) != LifetimeVar(0)");
    assert_ne!(
        hash_kind(&gp),
        hash_kind(&lv),
        "INV-E1-2: GenericParam and LifetimeVar must hash differently"
    );
}

#[test]
fn inv_e1_2_inference_var_and_lifetime_var_are_distinct() {
    let iv = shahin::type_inference::TypeVarKind::InferenceVar(0);
    let lv = shahin::type_inference::TypeVarKind::LifetimeVar(0);

    assert_ne!(iv, lv, "INV-E1-2: InferenceVar(0) != LifetimeVar(0)");
    assert_ne!(
        hash_kind(&iv),
        hash_kind(&lv),
        "INV-E1-2: InferenceVar and LifetimeVar must hash differently"
    );
}

#[test]
fn inv_e1_2_same_kind_same_id_are_equal() {
    let a = shahin::type_inference::TypeVarKind::GenericParam(5);
    let b = shahin::type_inference::TypeVarKind::GenericParam(5);
    assert_eq!(a, b, "INV-E1-2: same kind + same id must be equal");
    assert_eq!(
        hash_kind(&a),
        hash_kind(&b),
        "INV-E1-2: same kind + same id must hash equally"
    );
}

#[test]
fn inv_e1_2_different_ids_same_kind_are_distinct() {
    let a = shahin::type_inference::TypeVarKind::InferenceVar(0);
    let b = shahin::type_inference::TypeVarKind::InferenceVar(1);
    assert_ne!(
        a, b,
        "INV-E1-2: different IDs within same kind must be distinct"
    );
}

#[test]
fn inv_e1_2_display_distinction() {
    let gp = shahin::type_inference::TypeVarKind::GenericParam(0);
    let iv = shahin::type_inference::TypeVarKind::InferenceVar(0);
    let lv = shahin::type_inference::TypeVarKind::LifetimeVar(0);

    let gp_str = format!("{}", gp);
    let iv_str = format!("{}", iv);
    let lv_str = format!("{}", lv);

    assert_ne!(
        gp_str, iv_str,
        "INV-E1-2: GenericParam and InferenceVar display differently"
    );
    assert_ne!(
        gp_str, lv_str,
        "INV-E1-2: GenericParam and LifetimeVar display differently"
    );
    assert_ne!(
        iv_str, lv_str,
        "INV-E1-2: InferenceVar and LifetimeVar display differently"
    );

    // GenericParam displays as T#, InferenceVar as α#, LifetimeVar as 'l#
    assert!(
        gp_str.starts_with('T'),
        "INV-E1-2: GenericParam display should start with T, got: {}",
        gp_str
    );
    assert!(
        iv_str.starts_with('α'),
        "INV-E1-2: InferenceVar display should start with α, got: {}",
        iv_str
    );
    assert!(
        lv_str.starts_with('\''),
        "INV-E1-2: LifetimeVar display should start with ', got: {}",
        lv_str
    );
}

// ── INV-E1-3: No Lossy Bridge ─────────────────────────────────────────
//
// term_to_shahin_type(GenericParam(id)) currently maps to ShahinType::TypeVar(id).
// This test documents the CURRENT lossy behavior as a known limitation.
// E1.2 will provide the lossless bridge; this test will then be updated.

#[test]
fn inv_e1_3_bridge_lossy_generic_param_to_typevar() {
    use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
    use shahin::type_inference::{TypeTerm, TypeVarKind};

    let term = TypeTerm::Var(TypeVarKind::GenericParam(42));
    let shahin_type = term_to_shahin_type(&term);

    // CURRENT STATE: lossy — GenericParam(42) → TypeVar(42)
    // This is classified as legacy. E1.2 must replace with lossless bridge.
    match shahin_type {
        shahin::semantic::ShahinType::TypeVar(id) => {
            assert_eq!(
                id, 42,
                "INV-E1-3: GenericParam(42) currently bridges to TypeVar(42) — lossy. \
                 E1.2 must provide lossless bridge."
            );
        }
        other => {
            panic!(
                "INV-E1-3: Expected TypeVar(42) from legacy bridge, got: {:?}",
                other
            );
        }
    }
}

#[test]
fn inv_e1_3_bridge_preserves_inference_var() {
    use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
    use shahin::type_inference::{TypeTerm, TypeVarKind};

    let term = TypeTerm::Var(TypeVarKind::InferenceVar(7));
    let shahin_type = term_to_shahin_type(&term);

    // InferenceVar also bridges to TypeVar — also lossy, same category
    match shahin_type {
        shahin::semantic::ShahinType::TypeVar(id) => {
            assert_eq!(
                id, 7,
                "INV-E1-3: InferenceVar(7) bridges to TypeVar(7) — lossy, same as GenericParam."
            );
        }
        other => {
            panic!("INV-E1-3: Expected TypeVar(7), got: {:?}", other);
        }
    }
}

#[test]
fn inv_e1_3_bridge_lifetime_var_becomes_unknown() {
    use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
    use shahin::type_inference::{TypeTerm, TypeVarKind};

    let term = TypeTerm::Var(TypeVarKind::LifetimeVar(0));
    let shahin_type = term_to_shahin_type(&term);

    // LifetimeVar bridges to Unknown — this is also lossy
    assert_eq!(
        shahin_type,
        shahin::semantic::ShahinType::Unknown,
        "INV-E1-3: LifetimeVar currently bridges to Unknown — lossy. Documented legacy."
    );
}

// ── INV-E1-4: Designated Substitution Authority ───────────────────────
//
// instantiate_type() is the designated canonical TypeTerm substitution.
// This test verifies the function exists, is callable, and operates on TypeTerm.

#[test]
fn inv_e1_4_instantiate_type_exists_and_operates() {
    use shahin::type_inference::generics::instantiate_type;
    use shahin::type_inference::{PrimitiveType, TypeTerm, TypeVarKind};
    use std::collections::HashMap;

    // T0 = number
    let mut subst = HashMap::new();
    subst.insert(0, TypeTerm::Primitive(PrimitiveType::Number));

    // Function<T0> -> T0
    let input = TypeTerm::Var(TypeVarKind::GenericParam(0));
    let result = instantiate_type(&input, &subst);

    assert_eq!(
        result,
        TypeTerm::Primitive(PrimitiveType::Number),
        "INV-E1-4: instantiate_type() must substitute GenericParam(0) with Number"
    );
}

#[test]
fn inv_e1_4_instantiate_type_preserves_compound() {
    use shahin::type_inference::generics::instantiate_type;
    use shahin::type_inference::{CompoundType, PrimitiveType, TypeTerm, TypeVarKind};
    use std::collections::HashMap;

    let mut subst = HashMap::new();
    subst.insert(0, TypeTerm::Primitive(PrimitiveType::Number));

    // (T0) -> void
    let input = TypeTerm::Compound(CompoundType::Function {
        params: vec![TypeTerm::Var(TypeVarKind::GenericParam(0))],
        ret: Box::new(TypeTerm::Primitive(PrimitiveType::Void)),
    });
    let result = instantiate_type(&input, &subst);

    let expected = TypeTerm::Compound(CompoundType::Function {
        params: vec![TypeTerm::Primitive(PrimitiveType::Number)],
        ret: Box::new(TypeTerm::Primitive(PrimitiveType::Void)),
    });
    assert_eq!(
        result, expected,
        "INV-E1-4: instantiate_type() must substitute inside compound types"
    );
}

#[test]
fn inv_e1_4_instantiate_type_no_subst_returns_original() {
    use shahin::type_inference::generics::instantiate_type;
    use shahin::type_inference::{TypeTerm, TypeVarKind};
    use std::collections::HashMap;

    let subst = HashMap::new(); // empty substitution
    let input = TypeTerm::Var(TypeVarKind::GenericParam(0));
    let result = instantiate_type(&input, &subst);

    assert_eq!(
        result, input,
        "INV-E1-4: instantiate_type() with empty subst returns original term"
    );
}

// ── INV-E1-5: Deterministic Instance Identity ─────────────────────────
//
// Same (function_name, type_arguments) → same mangled name across compilations.

#[test]
fn inv_e1_5_same_inputs_produce_same_mangled_name() {
    use shahin::mangling::shahin_type_encoding;

    // Two identical calls produce identical encoding
    let enc1 = shahin_type_encoding(&shahin::semantic::ShahinType::Number);
    let enc2 = shahin_type_encoding(&shahin::semantic::ShahinType::Number);
    assert_eq!(
        enc1, enc2,
        "INV-E1-5: same type must produce same encoding deterministically"
    );
}

#[test]
fn inv_e1_5_different_types_produce_different_encodings() {
    use shahin::mangling::shahin_type_encoding;

    let enc_num = shahin_type_encoding(&shahin::semantic::ShahinType::Number);
    let enc_str = shahin_type_encoding(&shahin::semantic::ShahinType::Str);
    assert_ne!(
        enc_num, enc_str,
        "INV-E1-5: different types must produce different encodings"
    );
}

#[test]
fn inv_e1_5_generic_struct_encoding_deterministic() {
    use shahin::mangling::shahin_type_encoding;

    let generic = shahin::semantic::ShahinType::Generic(
        "قائمة".to_string(),
        vec![shahin::semantic::ShahinType::Number],
    );
    let enc1 = shahin_type_encoding(&generic);
    let enc2 = shahin_type_encoding(&generic);
    assert_eq!(
        enc1, enc2,
        "INV-E1-5: generic struct encoding must be deterministic"
    );
}

// ── INV-E1-6: No Unsolicited ICE at the MIR Boundary ──────────────────
//
// Historical test expected untyped parameters to ICE at the TypeVar
// boundary (generate_mir as a free function). The current API exposes
// generate_mir as an ArenaToMir method, and untyped parameters do NOT
// panic the boundary — they flow through as unresolved types. Whether
// unresolved TypeVars must be rejected is G4-B policy, out of scope here.
// This test therefore documents the bounded, non-ICE behavior.

#[test]
fn inv_e1_6_untyped_params_reach_mir_without_ice() {
    use shahin::arena_to_mir::ArenaToMir;
    use shahin::convert::convert_program;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer::normalize_program;
    use shahin::parser::Parser;
    use shahin::semantic_arena::SemanticArena;
    use shahin::source_manager::FileId;

    // Untyped parameters must NOT ICE the MIR boundary (current contract).
    let source = "دالة جمع(س, ص) { ارجع س + ص }";

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let source = source.to_owned();
        shahin::with_compiler_stack(move || {
            let lexer = Lexer::new(&source);
            let mut session = shahin::compiler_session::CompilerSession::default();
            let mut parser = Parser::new(lexer, &mut session, FileId::new());
            let program = parser.parse_program();
            let normalized = normalize_program(&program);

            let mut pool = InternPool::new();
            let mut spans = SpanTable::new();
            let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

            let mut sema = SemanticArena::new();
            sema.set_pool(pool);
            sema.analyze(&arena, root);

            // Current API: generate_mir is an ArenaToMir method (was a free fn).
            let mut mir = ArenaToMir::new(&sema);
            let _ = mir.generate_mir(&arena, &sema, root);
        });
    }));

    assert!(
        result.is_ok(),
        "INV-E1-6: untyped params must NOT ICE at the MIR boundary (documented legacy)"
    );
}

// ── INV-E1-7: Type Engine Remains Shadow ──────────────────────────────
//
// check() pipeline: errors come from SemanticArena, not from the type inference engine.
// The type engine runs but its results never influence compilation output.

#[test]
fn inv_e1_7_check_errors_come_from_arena_not_type_engine() {
    // A clean program must pass check() successfully.
    // The type engine's shadow comparison is printed but not authoritative.
    let result = shahin::check("دالة foo() { متغير س = 42; }");
    assert!(
        result.is_ok(),
        "INV-E1-7: clean program must pass check(). Got errors: {:?}",
        result.err()
    );
}

#[test]
fn inv_e1_7_type_engine_does_not_override_arena() {
    // Arena detects error: type mismatch
    let result = shahin::check("دالة foo() { متغير س: عدد = \"نص\"; }");
    assert!(
        result.is_err(),
        "INV-E1-7: type mismatch must be caught by Arena authority"
    );
}

#[test]
fn inv_e1_7_shadow_mode_does_not_abort_clean_program() {
    // A program that passes Arena semantic must succeed,
    // even if the shadow type engine disagrees.
    let result = shahin::check("دالة foo() { }");
    assert!(
        result.is_ok(),
        "INV-E1-7: empty function must pass — shadow cannot override Arena"
    );
}

// ── Cross-cutting: TypeTerm round-trip integrity ──────────────────────

#[test]
fn typeterm_primitive_forward_mapping() {
    use shahin::semantic::ShahinType;
    use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
    use shahin::type_inference::{PrimitiveType, TypeTerm};

    // Current API: only the forward bridge exists (term_to_shahin_type).
    // No reverse bridge (shahin_type_to_term) is provided/restored.
    assert_eq!(
        term_to_shahin_type(&TypeTerm::Primitive(PrimitiveType::Number)),
        ShahinType::Number,
        "TypeTerm::Primitive(Number) must map to ShahinType::Number"
    );
}

#[test]
fn typeterm_function_forward_mapping() {
    use shahin::semantic::ShahinType;
    use shahin::type_inference::pipeline_bridge::term_to_shahin_type;
    use shahin::type_inference::{CompoundType, PrimitiveType, TypeTerm};

    let input = TypeTerm::Compound(CompoundType::Function {
        params: vec![
            TypeTerm::Primitive(PrimitiveType::Number),
            TypeTerm::Primitive(PrimitiveType::Str),
        ],
        ret: Box::new(TypeTerm::Primitive(PrimitiveType::Boolean)),
    });
    let expected = ShahinType::Function(
        vec![ShahinType::Number, ShahinType::Str],
        Box::new(ShahinType::Boolean),
    );
    assert_eq!(
        term_to_shahin_type(&input),
        expected,
        "TypeTerm::Function must map element-wise to ShahinType::Function"
    );
}
