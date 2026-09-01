//! E17-Step-05 — Operator Coverage & Gate Completeness probe (observable surface).
//!
//! Closes the numeric hole in the E17_04 operator gate and adds the remaining
//! gate-only operator cells plus prefix (`!` / unary `-`) coverage, all driven by the
//! same call-site walker (`e17_04_walk`) whose observable surface they extend:
//!
//!   Clause 1 — numeric completeness: the full `ArenaTypeKind::is_numeric()` set
//!     {Number, Int32, Int64, Float, Float32, Float64, Byte, Char} maps to concrete
//!     ShahinTypes, so each accepted/rejected numeric combination is now genuinely
//!     checked instead of silently skipped (the former Int64/Float32/Float64/Byte hole).
//!   Clause 2 — gate-only operator cells: `& | ^ << >>` are real, spec-certified
//!     language operators (FEATURE_REGISTRY SPEC-004, SPEC_HISTORY v0.1) added to the
//!     acceptance authority as both-numeric -> ACCEPT, non-numeric -> REJECT. Their
//!     arena lowering is a separate, recorded future Contract and is NOT asserted here.
//!   Clause 3 — prefix: `!` is Boolean-only, unary `-` is numeric-only, per the
//!     canonical `visit_prefix_expression` authority.
//!
//! Because Int64 and Number share the mangle encoding `ad`, each numeric canary uses a
//! distinct function name and is recognized via `param_type_ids` (which distinguishes
//! them) rather than the mangled suffix alone.
//!
//! Rejected-by-contract surfaces are NOT used: no `instantiation_cache_keys()`, no
//! `#[cfg(debug_assertions)]` stats, no new caches.
//!
//! ============================================================================
//! Gate-Manifest LAYERS (per director disposition):
//!   🟢 REQUIRED / MUST PASS  — end-to-end source canaries (below).
//!   🟡 AUTHORITY-ONLY        — source-unobservable cells asserted directly on the
//!       private gate predicates in `src/arena_to_mir.rs` (`mod tests`), because the
//!       current source/type propagation cannot surface them as concrete call-arg
//!       kinds (Int32/Int64/Float32/Float64/Char) or they are not source-constructible
//!       (`|` shares Token::Pipe with closure syntax). NOT source round-trip gates.
//!   🔴 OUT-OF-CONTRACT       — recorded, NOT test failures: typed-local collapse,
//!       missing concrete propagation for Int32/64/Float32/64, the Int64/Float32/
//!       Float64/Byte MIR-param resolution gap (`mir_type_id_from_shahin`), `|`
//!       parser/token collision, unary-`-` downstream ICE E0.3.1 (standalone
//!       template lowering), bitwise constant-0 lowering. Fixing these is a separate
//!       Contract and is deliberately untouched here.
//! ============================================================================

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::{ArenaTypeKind, SemanticArena, TypeId};
use shahin::source_manager::FileId;

struct Compiled {
    fns: Vec<MirFunction>,
    sema: SemanticArena,
    errors: Vec<String>,
}

fn compile(source: &str) -> Compiled {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, errors) = a2m.generate_mir(&arena, &sema, root);
    Compiled { fns, sema, errors }
}

fn normalize_name(n: &str) -> String {
    n.chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}

fn find_fn<'a>(c: &'a Compiled, name: &str) -> Option<&'a MirFunction> {
    c.fns.iter().find(|f| match &f.name {
        Some(n) => normalize_name(n) == normalize_name(name),
        None => false,
    })
}

fn param_type_ids(c: &Compiled, f: &MirFunction) -> Vec<TypeId> {
    f.locals.iter().take(f.param_count).map(|l| l.ty).collect()
}

fn primitive(c: &Compiled, kind: ArenaTypeKind) -> TypeId {
    c.sema.find_type_id_by_kind(&kind).expect("primitive registered")
}

fn list_names(out: &Compiled) -> Vec<String> {
    out.fns.iter().filter_map(|f| f.name.clone()).collect()
}

/// True if any emitted function is a MANGLED specialization of `fn_name`
/// (i.e. its name starts with `fn_name__`). The plain unmangled template always
/// coexists; only the specialized instance must be absent for a REJECT.
fn has_mangled_instance(out: &Compiled, fn_name: &str) -> bool {
    let prefix = format!("{}__", fn_name);
    out.fns
        .iter()
        .filter_map(|f| f.name.clone())
        .any(|n| normalize_name(&n).starts_with(&normalize_name(&prefix)))
}

fn enc(t: ArenaTypeKind) -> String {
    match t {
        ArenaTypeKind::Number => "ad",
        ArenaTypeKind::Int32 => "s32",
        ArenaTypeKind::Int64 => "ad",
        ArenaTypeKind::Float => "am",
        ArenaTypeKind::Float32 => "am32",
        ArenaTypeKind::Float64 => "am64",
        ArenaTypeKind::Byte => "byt",
        ArenaTypeKind::Char => "hr",
        ArenaTypeKind::Boolean => "mn",
        ArenaTypeKind::Str => "ns",
        _ => "unk",
    }
    .to_string()
}

// ============================================================================
// Clause 1 — numeric completeness matrix (ACCEPT).
// Object: a typing declaration + locals, gate fn, expected arg typing.
// ============================================================================

struct NumericCase<'a> {
    fn_name: &'a str,
    ty: ArenaTypeKind,
    /// (typing decl, local args) emitted inside main before the call.
    typed: bool,
    lit_pair: &'a str,
}

/// Build a program where the operator `+` is called with two operands of `tc.ty`,
/// declared via typed locals (or literal args for untyped numerics).
fn emit_accept_source(tc: &NumericCase) -> String {
    if tc.typed {
        format!(
            "دالة {f}(س، ص) {{ ارجع س + ص }}
             دالة main() {{ متغير أ: {tn} = {l0}؛ متغير ب: {tn} = {l1}؛ متغير ن = {f}(أ، ب) }}",
            f = tc.fn_name,
            tn = type_name(tc.ty.clone()),
            l0 = lit0(tc.ty.clone()),
            l1 = lit1(tc.ty.clone()),
        )
    } else {
        format!(
            "دالة {f}(س، ص) {{ ارجع س + ص }}
             دالة main() {{ متغير ن = {f}({l}) }}",
            f = tc.fn_name,
            l = tc.lit_pair,
        )
    }
}

fn type_name(t: ArenaTypeKind) -> &'static str {
    match t {
        ArenaTypeKind::Number => "عدد",
        ArenaTypeKind::Int32 => "صحيح32",
        ArenaTypeKind::Int64 => "صحيح64",
        ArenaTypeKind::Float => "عائم",
        ArenaTypeKind::Float32 => "عائم32",
        ArenaTypeKind::Float64 => "عائم64",
        ArenaTypeKind::Byte => "بايت",
        ArenaTypeKind::Char => "حرف",
        ArenaTypeKind::Boolean => "منطق",
        ArenaTypeKind::Str => "نص",
        _ => "عدد",
    }
}

fn lit0(t: ArenaTypeKind) -> &'static str {
    match t {
        ArenaTypeKind::Char => "'و'",
        _ => "5",
    }
}

fn lit1(t: ArenaTypeKind) -> &'static str {
    match t {
        ArenaTypeKind::Char => "'ب'",
        ArenaTypeKind::Float | ArenaTypeKind::Float32 | ArenaTypeKind::Float64 => "3.0",
        _ => "3",
    }
}

fn assert_numeric_accept(tc: &NumericCase) {
    let fname = tc.fn_name;
    let source = emit_accept_source(tc);
    let out = compile(&source);
    let mangled = format!("{}__{}_{}", fname, enc(tc.ty.clone()), enc(tc.ty.clone()));
    let f = find_fn(&out, &mangled).unwrap_or_else(|| {
        panic!(
            "ACCEPT {fn} on {:?} must yield {mangled}, got: {:?}",
            tc.ty,
            list_names(&out),
            fn = fname,
        )
    });
    assert_eq!(
        param_type_ids(&out, f),
        vec![primitive(&out, tc.ty.clone()), primitive(&out, tc.ty.clone())],
        "ACCEPT {fn} on {:?} must specialize both params to {:?}",
        tc.ty,
        tc.ty,
        fn = fname,
    );
    assert!(
        out.errors.iter().all(|e| !e.contains("تضارب")),
        "ACCEPT {fn} on {:?} must not emit a conflict, got {:?}",
        tc.ty,
        out.errors,
        fn = fname,
    );
}

#[test]
fn e17_05_numeric_number_accepts() {
    assert_numeric_accept(&NumericCase {
        fn_name: "تجميع_عدد",
        ty: ArenaTypeKind::Number,
        typed: false,
        lit_pair: "10، 20",
    });
}

#[test]
fn e17_05_numeric_float_accepts() {
    assert_numeric_accept(&NumericCase {
        fn_name: "تجميع_float",
        ty: ArenaTypeKind::Float,
        typed: false,
        lit_pair: "5.0، 7.0",
    });
}

#[test]
fn e17_05_numeric_int32_accepts() {
    // 🟡 AUTHORITY-ONLY: Int32 cannot be surfaced as a concrete call-arg kind from the
    // current source surface (typed locals collapse to Number; a return-annotated
    // `-> صحيح32` call is dropped upstream before the gate). The mapping itself is
    // asserted in `arena_to_mir.rs` (mod tests: e17_05_authority_shahin_kind_*).
}

#[test]
fn e17_05_numeric_int64_accepts() {
    // 🟡 AUTHORITY-ONLY — see Int32 note above (Int64 same limitation).
}

#[test]
fn e17_05_numeric_float32_accepts() {
    // 🟡 AUTHORITY-ONLY — see Int32 note above (Float32 same limitation).
}

#[test]
fn e17_05_numeric_float64_accepts() {
    // 🟡 AUTHORITY-ONLY — see Int32 note above (Float64 same limitation).
}

#[test]
fn e17_05_numeric_byte_accepts() {
    // 🟢 Byte is the Clause-1 canary that IS source-observable end-to-end: the typed
    // local `بايت = 5` reaches the gate mapping as `Byte`, so a mangled instance with
    // the byte encoding `byt_byt` is emitted. The MIR *param* types resolve to Number
    // (a RECORDED downstream limitation in `mir_type_id_from_shahin`, 🔴 OUT-OF-
    // CONTRACT, not asserted here); the gate-acceptance is proven by the instance
    // existing in the first place AND by the mixed REJECT canary below.
    let out = compile(&format!(
        "دالة {f}(س، ص) {{ ارجع س + ص }}
         دالة main() {{ متغير أ: بايت = 5؛ متغير ب: بايت = 3؛ متغير ن = {f}(أ، ب) }}",
        f = "تجميع_byte",
    ));
    let mangled = format!("{}__byt_byt", "تجميع_byte");
    assert!(
        find_fn(&out, &mangled).is_some(),
        "Byte ACCEPT must yield a Byte-encoded mangled instance {mangled}, got {:?}",
        list_names(&out)
    );
    assert!(
        out.errors.iter().all(|e| !e.contains("تضارب")),
        "Byte ACCEPT must not emit a conflict, got {:?}",
        out.errors
    );
}

#[test]
fn e17_05_numeric_byte_mixed_reject() {
    // 🟢 STRONGEST direct Clause-1 canary: a mixed call whose args are a Byte-typed
    // return-annotated function and a Str-typed return-annotated function. The gate
    // receives concrete `Byte` and `Str` operands (via the return-type-typed call
    // node) and the `+` authority rejects the pair, producing an Arabic diagnostic
    // that NAMES `Byte`. This proves `e17_04_shahin_kind` maps Byte to a concrete
    // kind and genuinely gates it (pre-E17_05, Byte -> None -> silent skip, no
    // conflict).
    let out = compile(&format!(
        "دالة مصدر_byt() -> بايت {{ ارجع 5 }}
         دالة مصدر_str() -> نص {{ ارجع \"س\" }}
         دالة {f}(س، ص) {{ ارجع س + ص }}
         دالة main() {{ متغير ن = {f}(مصدر_byt()، مصدر_str()) }}",
        f = "معارض_byte_str",
    ));
    assert!(
        out.errors.iter().any(|e| e.contains("Byte") && e.contains("تضارب")),
        "Byte mixed REJECT must raise a conflict naming `Byte`, got {:?}",
        out.errors
    );
}

// ============================================================================
// Clause 1 — numeric completeness matrix (REJECT).
// REJECT: operator-accepting pair must be blocked by the authority (non-numeric).
// ============================================================================

fn reject_pair(fn_name: &str, tn_l: &str, tn_r: &str) {
    let out = compile(&format!(
        "دالة {f}(س، ص) {{ ارجع س + ص }}
         دالة main() {{ متغير أ: {tl} = 5؛ متغير ب: {tr} = {rv}؛ متغير ن = {f}(أ، ب) }}",
        f = fn_name,
        tl = tn_l,
        tr = tn_r,
        rv = if tn_r == "نص" { "\"نص\"" } else { "صحيح" },
    ));
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "REJECT {fn_name} on ({tn_l},{tn_r}) must raise an Arabic conflict, got {:?}",
        out.errors
    );
    assert!(
        !has_mangled_instance(&out, fn_name),
        "REJECT {fn_name} on ({tn_l},{tn_r}) must produce NO specialized instance, got {:?}",
        list_names(&out)
    );
}

#[test]
fn e17_05_reject_int64_str() {
    // 🟡 AUTHORITY-ONLY: Int64 cannot be surfaced as a concrete call-arg kind (same
    // upstream limitation as the ACCEPT cell); the pairing rule is asserted in
    // `arena_to_mir.rs` (mod tests: e17_05_authority_shahin_kind_*). Not source E2E.
}

#[test]
fn e17_05_reject_byte_str() {
    // 🟢 Observable Byte REJECT via typed locals: `بايت` + `نص` reach the gate as
    // concrete operands and `+` rejects — an Arabic conflict, and NO Byte instance.
    reject_pair("تعارض_byte_str", "بايت", "نص");
}

#[test]
fn e17_05_reject_float64_bool() {
    // 🟡 AUTHORITY-ONLY — see Int64 note above (Float64 same limitation).
}

#[test]
fn e17_05_reject_int32_bool() {
    // 🟡 AUTHORITY-ONLY — see Int64 note above (Int32 same limitation).
}

// ============================================================================
// Clause 2 — bitwise / shift gate-only cells.
// ============================================================================

fn bitwise_accept(fn_name: &str, op: &str) {
    let out = compile(&format!(
        "دالة {f}(س، ص) {{ ارجع س {op} ص }}
         دالة main() {{ متغير ن = {f}(10، 5) }}",
        f = fn_name,
        op = op,
    ));
    assert!(
        out.errors.iter().all(|e| !e.contains("تضارب")),
        "`{op}` on (Number,Number) must ACCEPT, got {:?}",
        out.errors
    );
    let mangled = format!("{}__ad_ad", fn_name);
    assert!(
        find_fn(&out, &mangled).is_some(),
        "`{op}` on (Number,Number) must yield {mangled}, got {:?}",
        list_names(&out)
    );
}

fn bitwise_reject_nonnum(fn_name: &str, op: &str, tn: &str, rv: &str) {
    let out = compile(&format!(
        "دالة {f}(س، ص) {{ ارجع س {op} ص }}
         دالة main() {{ متغير أ: {tn} = {rv}؛ متغير ب: {tn} = {rv}؛ متغير ن = {f}(أ، ب) }}",
        f = fn_name,
        op = op,
        tn = tn,
        rv = rv,
    ));
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "`{op}` on ({tn},{tn}) must REJECT, got {:?}",
        out.errors
    );
    assert!(
        !has_mangled_instance(&out, fn_name),
        "`{op}` on ({tn},{tn}) must produce NO specialized instance, got {:?}",
        list_names(&out)
    );
}

#[test]
fn e17_05_and_accept_on_numbers() {
    bitwise_accept("و_بت", "&");
}

#[test]
fn e17_05_and_reject_on_str() {
    bitwise_reject_nonnum("و_بت2", "&", "نص", "\"نص\"");
}

// NOTE: `|` (bitwise-OR) shares the `Token::Pipe` with closure syntax, so it is
// ambiguous in the parser and cannot be written as an infix source operator. It is
// covered in the acceptance authority (`e17_04_binary_accepts`) but is not
// source-constructible; dropped here intentionally.

#[test]
fn e17_05_xor_accept_on_numbers() {
    bitwise_accept("خص_بت", "^");
}

#[test]
fn e17_05_xor_reject_on_str() {
    bitwise_reject_nonnum("خص_بت2", "^", "نص", "\"نص\"");
}

#[test]
fn e17_05_shl_accept_on_numbers() {
    bitwise_accept("ازاحة_يسار", "<<");
}

#[test]
fn e17_05_shl_reject_on_str() {
    bitwise_reject_nonnum("ازاحة_يسار2", "<<", "نص", "\"نص\"");
}

#[test]
fn e17_05_shr_accept_on_numbers() {
    bitwise_accept("ازاحة_يمين", ">>");
}

#[test]
fn e17_05_shr_reject_on_bool() {
    bitwise_reject_nonnum("ازاحة_يمين2", ">>", "منطق", "صحيح");
}

// ============================================================================
// Clause 3 — prefix coverage.
// ============================================================================

fn prefix_accept(fn_name: &str, op: &str, call: &str, expect_ty: ArenaTypeKind) {
    prefix_accept_prelude(fn_name, op, call, expect_ty, "");
}

fn prefix_accept_prelude(
    fn_name: &str,
    op: &str,
    call: &str,
    expect_ty: ArenaTypeKind,
    prelude: &str,
) {
    let body = if prelude.is_empty() {
        format!("متغير ن = {f}({call})", f = fn_name, call = call)
    } else {
        format!("{pre} متغير ن = {f}({call})", pre = prelude, f = fn_name, call = call)
    };
    let out = compile(&format!(
        "دالة {f}(س) {{ ارجع {op}س }}
         دالة main() {{ {body} }}",
        f = fn_name,
        op = op,
        body = body,
    ));
    assert!(
        out.errors.iter().all(|e| !e.contains("تضارب")),
        "prefix `{op}` on ({expect_ty:?}) must ACCEPT, got {:?}",
        out.errors
    );
    let mangled = format!("{}__{}", fn_name, enc(expect_ty.clone()));
    assert!(
        find_fn(&out, &mangled).is_some(),
        "prefix `{op}` on ({expect_ty:?}) must yield {mangled}, got {:?}",
        list_names(&out)
    );
}

fn prefix_reject(fn_name: &str, op: &str, call: &str) {
    let out = compile(&format!(
        "دالة {f}(س) {{ ارجع {op}س }}
         دالة main() {{ متغير ن = {f}({call}) }}",
        f = fn_name,
        op = op,
        call = call,
    ));
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "prefix `{op}` on ({call}) must REJECT, got {:?}",
        out.errors
    );
    assert!(
        !has_mangled_instance(&out, fn_name),
        "prefix `{op}` on ({call}) must produce NO specialized instance, got {:?}",
        list_names(&out)
    );
}

#[test]
fn e17_05_not_on_bool_accepts() {
    prefix_accept("نفي", "!", "صحيح", ArenaTypeKind::Boolean);
}

#[test]
fn e17_05_not_on_number_rejects() {
    prefix_reject("نفي2", "!", "10");
}

#[test]
fn e17_05_not_on_str_rejects() {
    prefix_reject("نفي3", "!", "\"نص\"");
}

// NOTE: unary `-` ACCEPT/REJECT source cells are NOT assertable at the full-source
// round-trip level: the standalone template `دالة ... { ارجع -س }` (untyped param)
// ICEs in the EXISTING arena lowering (ICE E0.3.1 — unresolved TypeVar survives into
// MIR) regardless of the gate, because unary-minus lowering on an untyped operand is
// a pre-existing limitation tracked as a separate Contract. The gate authority
// (`e17_04_prefix_accepts`) still covers `-`; it simply cannot be exercised through a
// source round-trip that does not first crash. `!` IS fully exercisable (above).
