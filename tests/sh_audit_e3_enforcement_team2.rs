//! TEAM 2 — E3 Type-Enforcement CONTRACT audit (independent adversarial angle).
//!
//! Focus: the equality/comparison `==`/`!=` enforcement surface and its
//! interaction with Result (نتيجه), Optional (اختياري/بعض/لا_شيء), enums,
//! structs, numerics, generics, and Unknown-masking.
//!
//! KEY INDEPENDENT FINDING (see file:line evidence):
//!   The known-open gate `e3_c15_result_eq_same_type_ok` (ر==ر on نتيجه<عدد،نص>)
//!   does NOT actually fail at the `==` comparison. The decoded diagnostic is
//!   `متغير غير معرّف: نجاح` — the Result-success constructor `نجاح` is an
//!   UNRESOLVED identifier in the arena surface (semantic_arena.rs:3875-3878,
//!   visit_identifier). `v1` (the Result function alone, no comparison at all)
//!   already returns Err. The `==` guard (semantic_arena.rs:4510-4516) never
//!   fires because both `ر` nodes share one stored ArenaTypeKind (they resolve
//!   the same decl node via visit_identifier:3811-3823 -> node_types.get(decl.node)).
//!
//!   DEEPER: ثمن arena does NOT model `نتيجه<...>` as a first-class type at all.
//!   `type_name_to_kind` (2886-2899) and `resolve_annotation_kind` (2341-2357)
//!   recognize Number/Str/... and `مصفوفة`/Optional only — NOT Result. So the
//!   return type `-> نتيجه<عدد،نص>` resolves silently to `Unknown`
//!   (`resolve_named_type` falls back to type_name_to_kind -> Unknown, 2916-2922).
//!   Result has NO constructor handling analogous to `visit_optional_value`
//!   (4750) for `بعض`/`لا_شيء`. This is the UNKNOWN-CONCAT-01 lesson: the
//!   surface (a `==` rejection) misdirects from the root cause (Result typing
//!   absent in the arena).
//!
//!   CONSEQUENCE for the contract: "fixing" only `نجاح` would make the gate
//!   GREEN for the WRONG reason — Result stays Unknown, so same-type vs
//!   cross-type Result equality is UNENFORCIABLE (false-negative masking).
//!
//! HARNESS: prints per-probe, asserts nothing. `expect_ok` encodes MY derived
//! oracle; the coordinator compares against actual results.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;
use std::collections::HashMap;

struct Probe {
    name: &'static str,
    src: &'static str,
    expect_ok: bool,
    note: &'static str,
}

fn full_pipeline(src: &str) -> Vec<String> {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return parser.errors().to_vec();
    }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.set_spans(spans);
    ownership.run(&arena, root, symbol_strings);
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in ownership.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

/// The definitive authority for the failing gate — semantic `check()` only.
fn sem_only(src: &str) -> Vec<String> {
    match shahin::check(src) {
        Ok(_) => vec![],
        Err(e) => e,
    }
}

// ─────────────────────────────────────────────────────────────────────────
// Area 1 — equality / Result typing
// ─────────────────────────────────────────────────────────────────────────

const A1_RESULT_EQ: &[Probe] = &[
    Probe {
        name: "a1_result_eq_same_type_reflexive",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (same Result value, reflexive ==). identical to failing gate e3_c15. GAP: `نجاح` unresolved -> 'متغير غير معرّف: نجاح' (semantic_arena.rs:3876); Result->Unknown so == guard (4510) is actually skipped, not enforced.",
    },
    Probe {
        name: "a1_result_ok_ne",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر != ر; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (same Result, !=). Same نجاح-resolution gap as a1_reflexive.",
    },
    Probe {
        name: "a1_result_cross_ok_vs_fail",
        src: "دالة main() -> عدد { متغير أ = نجاح(1); متغير ب = فشل(\"خطأ\"); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (both نتيجه<عدد،نص> structurally; مقارنة بقيمتين من نفس النوع). SUSPECT: نجاح/فشل unresolved AND if Result=Unknown both sides mask to Unknown -> accepted for wrong reason.",
    },
    Probe {
        name: "a1_optional_eq_same",
        src: "دالة main() -> عدد { متغير أ = بعض(1); متغير ب = بعض(1); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Optional(Number) == Optional(Number)). Both visit_optional_value(4750) intern Number tid -> structurally equal -> guard passes.",
    },
    Probe {
        name: "a1_optional_cross_value",
        src: "دالة main() -> عدد { متغير أ = بعض(1); متغير س = أ == 1; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (Optional(Number) vs Number cross-type; guard 4511: lt!=rt, not both numeric -> error). Verifies Optional is NOT implicitly unwrapped for ==.",
    },
    Probe {
        name: "a1_optional_cross_inner",
        src: "دالة main() -> عدد { متغير أ = بعض(1); متغير ب = بعض(\"نص\"); متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (Optional(Number) vs Optional(Str); structural TypeId differs). Guard relies on structural PartialEq of ArenaTypeKind, so inner-type mismatch must reject.",
    },
    Probe {
        name: "a1_optional_none_eq_none",
        src: "دالة main() -> عدد { متغير أ = لا_شيء(); متغير ب = لا_شيء(); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK on surface (Optional(Unknown)==Optional(Unknown) -> struct-equal). SUSPECT/UNCERTAIN: inner is Unknown so the == is not type-enforced — a masking false-positive vector (Area 4).",
    },
];

// ─────────────────────────────────────────────────────────────────────────
// Area 2 — same-type identity enforcement (distinct-but-equal / canonical)
// ─────────────────────────────────────────────────────────────────────────

const A2_SAME_TYPE: &[Probe] = &[
    Probe {
        name: "a2_struct_same_ok",
        src: "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = نقطة { ص: 1، ع: 2 }; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (both Struct(نقطة,..) structurally equal; e3_c14_struct_eq_same_type_ok already green).",
    },
    Probe {
        name: "a2_struct_diff_reject",
        src: "هيكل نقطة { ص: عدد } هيكل دائرة { نق: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1 }; متغير ب = دائرة { نق: 2 }; متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (different Struct SymbolIds -> != under structural PartialEq -> guard errors). Confirms no cross-struct identity coercion.",
    },
    Probe {
        name: "a2_enum_two_instances_same",
        src: "نوع لون { أحمر، أخضر } دالة main() -> عدد { متغير أ = لون::أحمر; متغير ب = لون::أحمر; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (same Enum(لون) payload -> structurally equal; keyword is `نوع` not `تعداد` per ownership_r4_gates.rs:258). Area: enum identity by ::variant fields, not by occurrence — distinct-but-equal instances must NOT split into two identities.",
    },
    Probe {
        name: "a2_enum_cross_variant_reject",
        src: "نوع لون { أحمر، أخضر } دالة main() -> عدد { متغير أ = لون::أحمر; متغير ب = لون::أخضر; متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (EnumVariant(لون,أحمر) vs EnumVariant(لون,أخضر) -> different variant SymbolIds -> != -> guard errors). NB: spelled-variant identity is sensitive to normalization (Area 3): أ→ا/أ folding must keep أحمر vs أخضر distinct.",
    },
    Probe {
        name: "a2_optional_annotated_two_sites",
        src: "دالة main() -> عدد { متغير أ: اختياري<عدد> = بعض(1); متغير ب: اختياري<عدد> = بعض(1); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (two annotation sites -> both Optional(Number); is_optional_base (2571) resolves; verify canonical instantiation identity E1-INST-3: annotation path produces same Optional(Number) as constructor path).",
    },
];

// ─────────────────────────────────────────────────────────────────────────
// Area 3 — variant spellings: canonical Arabic normalization identity
// ─────────────────────────────────────────────────────────────────────────

const A3_SPELLINGS: &[Probe] = &[
    Probe {
        name: "a3_result_spelling_tehmarbuta",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK regardless of spelling; nتيجة<...> (ه→ة fold) should canonicalize to نتيجه. GAP: neither spelling is an arena type (both->Unknown); billing identity unenforced.",
    },
    Probe {
        name: "a3_option_spelling_merge",
        src: "دالة main() -> عدد { متغير أ: اختياري<عدد> = بعض(1); متغير ب: خيار<عدد> = بعض(1); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (اختياري and خيار both -> Optional(Number) via is_optional_base normalize_arabic_name). Verifies spelling variants MERGE into ONE Optional identity and do not split the type into two (false-positive-split check).",
    },
    Probe {
        name: "a3_option_latin_spelling",
        src: "دالة main() -> عدد { متغير أ: Option<عدد> = بعض(1); متغير ب: Optional<عدد> = بعض(1); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Option/Optional latin both -> Optional(Number)). Same merge identity test as a3_option_spelling_merge, latin pair.",
    },
    Probe {
        name: "a3_bool_spelling",
        src: "دالة main() -> عدد { متغير أ = صحيح; متغير ب = صحيح; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (both Boolean literal). Cross-checks that purely-primitive spelling identity is not affected by the Arabic normalization layer.",
    },
];

// ─────────────────────────────────────────────────────────────────────────
// Area 4 — Unknown / TypeVar masking into equality comparisons
// ─────────────────────────────────────────────────────────────────────────

const A4_UNKNOWN: &[Probe] = &[
    Probe {
        name: "a4_result_masks_cross",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == 1; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT-as-desired (Result vs Number cross-type). SUSPECT (Unknown-masking): arena resolves `نتيجه<...>` to Unknown (resolve_named_type->type_name_to_kind->Unknown, 2916-2922), so lt_unresolved=true (4476) -> guard 4511 SKIPPED -> ACCEPTED (false-negative). ALSO نجاح unresolved. This is the Area-4 coercion/Unknown leak the audit must flag: Result-vs-Number equality would pass silently.",
    },
    Probe {
        name: "a4_result_vs_result",
        src: "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير أ = قدِّر(1); متغير ب = قدِّر(2); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (both Result). UNCERTAIN: if Result->Unknown, both sides Unknown and == is silently type-unenforced — SAME-TYPE accepted but for the WRONG reason (masking, not enforcement). Distinguishes 'enforced OK' from 'masked OK'.",
    },
    Probe {
        name: "a4_typevar_eq_generic_bound",
        src: "دالة يقارن<ت>(x: ت، y: ت) -> منطق { ارجع x == y } دالة main() -> عدد { ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=UNCERTAIN/OK: TypeVar operands are exempt from the == guard (lt/rt_unresolved, 4476-4477) so x==y passes by design. Generic instantiation must ensure both x,y are the SAME ت; if a caller passes عدد for x and نص for y, monomorphization should tighten it (E1-INST-3). Verifies TypeVar == bypass is the contract, deferred to monomorphization.",
    },
];

// ─────────────────────────────────────────────────────────────────────────
// Area 5 — coercion / numeric / optional-wrapping compatibility leakage
// ─────────────────────────────────────────────────────────────────────────

const A5_COERCION: &[Probe] = &[
    Probe {
        name: "a5_num_eq_num",
        src: "دالة main() -> عدد { متغير أ = 5; متغير ب = 6; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Number==Number).",
    },
    Probe {
        name: "a5_num_eq_float_promote",
        src: "دالة main() -> عدد { متغير أ = 5; متغير ب = 5.5; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Number vs Float: guard 4511-4513 exempts both-numeric; numeric promotion). Verifies the numeric-compatibility carve-out is intentional for ==.",
    },
    Probe {
        name: "a5_str_eq_str",
        src: "دالة main() -> عدد { متغير أ = \"أ\"; متغير ب = \"ب\"; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Str==Str).",
    },
    Probe {
        name: "a5_str_eq_num_reject",
        src: "دالة main() -> عدد { متغير أ = \"أ\"; متغير ب = 5; متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (Str vs Number, not both numeric -> guard 4513 error). Confirms no string<->number coercion on ==.",
    },
    Probe {
        name: "a5_optional_wrap_leak",
        src: "دالة main() -> عدد { متغير أ: اختياري<عدد> = بعض(5); متغير ب: اختياري<عدد> = بعض(5); متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (Optional(Number)==Optional(Number)). Tracks that optional-wrapping stays within Optional identity (no implicit unwrap that would let Optional==bare Number pass elsewhere). Pair with a1_optional_cross_value (should reject bare).",
    },
];

// ─────────────────────────────────────────────────────────────────────────
// Area 6 — nested / generic instantiation identity
// ─────────────────────────────────────────────────────────────────────────

const A6_NESTED: &[Probe] = &[
    Probe {
        name: "a6_result_nested",
        src: "دالة قدِّر(x: عدد) -> نتيجه<نتيجه<عدد، نص>، نص> { نجاح(نجاح(x)) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (nested Result self-equality). GAP: Result not modeled -> outer نتيجه<...> -> Unknown; نجاح unresolved -> fails before ==. Documents that nested Result identity cannot be enforced today (E1-INST-3 canonical instantiation absent for Result).",
    },
    Probe {
        name: "a6_array_two_sites_eq",
        src: "دالة main() -> عدد { متغير أ: مصفوفة<عدد> = [1,2]; متغير ب: مصفوفة<عدد> = [1,2]; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=UNCERTAIN/OK on same-type: Array(Number) structurally equal at both sites. Verifies generic/array canonical TypeId identity across two annotation occurrences (E1-INST-3). If Array equality is rejected the gate surfaces a same-type FALSE-POSITIVE rejection.",
    },
    Probe {
        name: "a6_array_diff_elem_reject",
        src: "دالة main() -> عدد { متغير أ: مصفوفة<عدد> = [1,2]; متغير ب: مصفوفة<نص> = [\"أ\"]; متغير س = أ == ب; ارجع 0 }",
        expect_ok: false,
        note: "ORACLE=REJECT (Array(Number) vs Array(Str) -> TypeId differs -> != -> guard errors). Probes whether per-instantiation inner TypeId propagates into the == guard.",
    },
    Probe {
        name: "a6_future_eq",
        src: "دالة main() -> عدد { متغير أ = 1; متغير ب = 1; متغير س = أ == ب; ارجع 0 }",
        expect_ok: true,
        note: "ORACLE=OK (control probe, baseline Number).",
    },
];

// ─────────────────────────────────────────────────────────────────────────

#[test]
fn sh_audit_e3_enforcement_team2() {
    let mut green = 0usize;
    let mut total = 0usize;
    let mut findings: Vec<String> = Vec::new();

    let all: Vec<(&str, &[Probe])> = vec![
        ("A1_RESULT_EQ", A1_RESULT_EQ),
        ("A2_SAME_TYPE", A2_SAME_TYPE),
        ("A3_SPELLINGS", A3_SPELLINGS),
        ("A4_UNKNOWN", A4_UNKNOWN),
        ("A5_COERCION", A5_COERCION),
        ("A6_NESTED", A6_NESTED),
    ];

    eprintln!("===== TEAM2: E3 TYPE-ENFORCEMENT CONTRACT PROBES =====");
    for (group, probes) in &all {
        for p in *probes {
            total += 1;
            let e = full_pipeline(p.src);
            let ok = e.is_empty();
            let match_expect = ok == p.expect_ok;
            if match_expect {
                green += 1;
            } else {
                findings.push(format!("[{}] {}", group, p.name));
            }
            eprintln!(
                "[{}] {:<28} expect_ok={:<5} actual={:<5} {}match",
                group,
                p.name,
                p.expect_ok,
                ok,
                if match_expect { "OK " } else { "MIS" },
            );
            if !ok {
                for msg in e.iter() {
                    eprintln!("        diag: {}", msg);
                }
            }
            eprintln!("        note: {}", p.note);
        }
    }
    eprintln!("===== TEAM2 SUMMARY: {}/{} match =====", green, total);
    if !findings.is_empty() {
        eprintln!("--- TEAM2 FINDINGS (probes whose actual != my oracle) ---");
        for f in findings {
            eprintln!("    {}", f);
        }
    }

    // Authority gate: the failing gate's TRUE root cause, verified via the
    // semantic-only check (the exact `shahin::check` authority the test uses).
    let authoritative = "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }";
    let gate_errs = sem_only(authoritative);
    eprintln!(
        "--- AUTHORITY GATE (sem_only, e3_c15 root): {} errors",
        gate_errs.len()
    );
    for m in gate_errs {
        eprintln!("    sem diag: {}", m);
    }

    // Probe-in-a-vacuum: is the Result FUNCTION alone (no `==` anywhere) clean?
    let fn_only = "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { ارجع 0 }";
    let e2 = sem_only(fn_only);
    eprintln!("--- ISOLATION: Result function w/ نجاح, NO comparison -> {} errors (proves == guard is NOT the trigger)", e2.len());
    for m in e2 {
        eprintln!("    diag: {}", m);
    }
}
