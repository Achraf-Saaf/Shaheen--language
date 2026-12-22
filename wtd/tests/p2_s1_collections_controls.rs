//! P2/S1 — Collections controls.
//! Vector/map/queue ownership controls: element-derived Copy/Move and Drop.
//! Frozen basis: docs/compiler/AO-P2-S1-COLLECTIONS-PREREG-01.md.
//! B25B remains open. CAUTION in force.
//!
//! Per the frozen preregistration (§2 note), real stdlib collection calls
//! (`push`/`read`/`enqueue`/`dequeue`) are rejected by the ownership gate, so
//! these controls use assignment proxies (`متغير م2 = ق;`, …) to exercise the
//! same element-derived Copy/Move transfer semantics. The collection's Copy
//! status is derived from its element/key/value type parameters: a collection
//! of Copy elements is Copy (reuse accepted); a collection of Move elements is
//! Move (second use rejected). Drop sites are emitted for every collection
//! regardless of element Copy, because the container owns its storage.

use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::collections::HashMap;

/// Run the Arena-native pipeline (SemanticArena -> OwnershipPass, no legacy
/// analyzer). OwnershipPass is the single authority for use-after-move.
fn arena_uam_diagnostics(source: &str) -> (bool, Vec<String>) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    pass.set_ownership_signatures(sema.ownership_signatures.clone());
    pass.set_spans(spans);
    pass.set_deep_duplicated_field_reads(sema.deep_duplicated_field_read_nodes(&arena));
    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        sym_strs.insert(sym, sema.pool().get(sym).to_string());
    }
    pass.run(&arena, root, sym_strs.clone());
    let uam = pass
        .diagnostics()
        .iter()
        .filter(|d| d.code() == "E-USE-AFTER-MOVE")
        .map(|d| d.display_message(&sym_strs))
        .collect();
    (sema.valid && pass.valid(), uam)
}

// ─── Control 1: Vector (push then read length proxy) accepted. ───
#[test]
fn p2_s1_vector_push_read_accepted() {
    let src = r#"
        دالة main() -> عدد {
            متغير م: متجه<عدد>;
            متغير ن = م;
            أرجع 0
        }
    "#;
    assert!(shahin::check(src).is_ok(), "expected accept, got {:?}", shahin::check(src));
}

// ─── Control 2: Move-typed element: push then second use rejected. ───
#[test]
fn p2_s1_vector_push_move_second_use_rejected() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    assert!(res.is_err(), "expected rejection, got {:?}", res);
}

// ─── Control 3: Copy-typed element allows reuse. ───
#[test]
fn p2_s1_vector_push_copy_reuse_accepted() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<عدد>;
            متغير م = ق;
            متغير م2 = ق;
            اطبع(0);
            أرجع 0
        }
    "#;
    assert!(shahin::check(src).is_ok(), "expected accept, got {:?}", shahin::check(src));
}

// ─── Control 4: Map insert + lookup (Copy key/value) accepted. ───
#[test]
fn p2_s1_map_insert_lookup_accepted() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: خريطة<عدد، عدد>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    assert!(shahin::check(src).is_ok(), "expected accept, got {:?}", shahin::check(src));
}

// ─── Control 5: Map insert of Move value then reuse rejected. ───
#[test]
fn p2_s1_map_insert_move_reuse_rejected() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: خريطة<نص، عدد>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    // Move-typed key: second use after move is rejected.
    assert!(res.is_err(), "expected rejection, got {:?}", res);
}

// ─── Control 6: Queue enqueue + dequeue (Copy element) accepted. ───
#[test]
fn p2_s1_queue_enqueue_dequeue_accepted() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: طابور<عدد>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    assert!(shahin::check(src).is_ok(), "expected accept, got {:?}", shahin::check(src));
}

// ─── Control 7: Queue dequeue of Move type transfers ownership. ───
#[test]
fn p2_s1_queue_dequeue_move_transfer() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: طابور<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    assert!(res.is_err(), "expected rejection (Move element), got {:?}", res);
}

/// Assert the detailed record of one whole-local collection Drop site.
fn assert_single_collection_drop(sites: &[shahin::DropSite], label: &str) {
    assert_eq!(
        sites.len(),
        1,
        "{label} drop must emit exactly one Drop site: {:?}",
        sites
    );
    let site = &sites[0];
    let expected_fn = shahin::name_sanitizer::NameSanitizer::sanitize("استهلك");
    let expected_local = "نسخة".replace('\u{0629}', "\u{0647}");
    assert_eq!(
        site.function.as_deref(),
        Some(expected_fn.as_str()),
        "{label} drop must sit in the consumer function: {:?}",
        site
    );
    assert_eq!(
        site.local_name.as_deref(),
        Some(expected_local.as_str()),
        "{label} drop must target the collection local: {:?}",
        site
    );
    assert_eq!(
        site.local, 1,
        "{label} drop must target the collection local slot: {:?}",
        site
    );
    assert!(
        site.path.is_empty(),
        "{label}: whole-local collection drop has no field path: {:?}",
        site
    );
    assert_eq!(
        site.block, 0,
        "{label} drop must sit in entry block 0: {:?}",
        site
    );
    assert_eq!(
        site.statement, 2,
        "{label} drop must sit at statement 2: {:?}",
        site
    );
}

// ─── Control 8: Vector drop yields one Drop site. ───
#[test]
fn p2_s1_vector_drop_sites() {
    let src = r#"
        دالة استهلك(م: متجه<عدد>) -> عدد {
            متغير نسخة = م
            أرجع 0
        }
        دالة main() -> عدد {
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("expected accept, got {:?}", e));
    assert_single_collection_drop(&sites, "vector");
}

// ─── Control 9: Map drop yields one Drop site. ───
#[test]
fn p2_s1_map_drop_sites() {
    let src = r#"
        دالة استهلك(م: خريطة<نص، عدد>) -> عدد {
            متغير نسخة = م
            أرجع 0
        }
        دالة main() -> عدد {
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("expected accept, got {:?}", e));
    assert_single_collection_drop(&sites, "map");
}

// ─── Control 10: Queue drop yields one Drop site. ───
#[test]
fn p2_s1_queue_drop_sites() {
    let src = r#"
        دالة استهلك(ق: طابور<عدد>) -> عدد {
            متغير نسخة = ق
            أرجع 0
        }
        دالة main() -> عدد {
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("expected accept, got {:?}", e));
    assert_single_collection_drop(&sites, "queue");
}

// ─── Control 11: Unknown element type fail-closed. ───
#[test]
fn p2_s1_unknown_element_type_fail_closed() {
    let src = r#"
        دالة main() -> عدد {
            متغير م: متجه<نوع_غير_موجود>;
            أرجع 0
        }
    "#;
    let legacy = shahin::check(src);
    assert!(
        legacy.is_err(),
        "unknown collection element must be rejected (legacy): {:?}",
        legacy
    );
    let (valid, _uam) = arena_uam_diagnostics(src);
    assert!(
        !valid,
        "unknown collection element must be rejected (arena)"
    );
}

// ─── Control 12: Nested collection Copy/Move derived. ───
#[test]
fn p2_s1_nested_collection_copy_move_derived() {
    let copy_src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<متجه<عدد>>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    assert!(
        shahin::check(copy_src).is_ok(),
        "nested Copy collection must allow reuse, got {:?}",
        shahin::check(copy_src)
    );
    let move_src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<متجه<نص>>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    assert!(
        shahin::check(move_src).is_err(),
        "nested Move collection must reject reuse, got {:?}",
        shahin::check(move_src)
    );
}

// ─── Control 13: Collection (move): second use rejected. ───
#[test]
fn p2_s1_collection_push_move_vector_reuse_rejected() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    assert!(res.is_err(), "expected rejection (Move), got {:?}", res);
}

// ─── Control 14: Collection (move): second use rejected (variant 2). ───
#[test]
fn p2_s1_collection_push_move_vector_reuse_rejected_2() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<نص>;
            متغير م = ق;
            متغير م2 = ق;
            متغير م3 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    assert!(res.is_err(), "expected rejection (Move), got {:?}", res);
}

// ─── Arena-only UAM controls (P2/S1): standalone SemanticArena tracking. ───

#[test]
fn p2_s1_arena_uam_str_use_after_move_emits_code() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق = "نص";
            متغير م2 = ق;
            متغير م3 = ق;
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(!valid, "arena must reject use after move");
    assert!(
        uam.len() == 1 && uam[0].contains("ق") && uam[0].contains("بعد نقله"),
        "expected one OWN_USE_AFTER_MOVE naming the moved Str, got {:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_copy_number_reuse_no_move() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق = 10;
            متغير م2 = ق;
            متغير م3 = ق;
            اطبع(ق);
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(valid, "Copy Number reuse must stay valid in arena");
    assert!(uam.is_empty(), "Number is Copy: no move diagnostic, got {:?}", uam);
}

// P2/S1 Copy derivation: a collection whose element/key/value types are all
// Copy is itself Copy in the arena type properties. Each collection name has
// its own control so derivative mutations (forced Copy / forced Move) are
// killed by at least three controls.
fn assert_arena_copy_collection_reuse(ty: &str) {
    let src = format!(
        r#"
            دالة main() -> عدد {{
                متغير ق: {};
                متغير م = ق;
                متغير م2 = ق;
                أرجع 0
            }}
        "#,
        ty
    );
    let (valid, uam) = arena_uam_diagnostics(&src);
    assert!(
        valid && uam.is_empty(),
        "Copy collection {ty} reuse must stay valid in arena, got valid={valid} uam={:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_copy_vector_reuse_no_move() {
    assert_arena_copy_collection_reuse("متجه<عدد>");
}

#[test]
fn p2_s1_arena_uam_copy_queue_reuse_no_move() {
    assert_arena_copy_collection_reuse("طابور<عدد>");
}

#[test]
fn p2_s1_arena_uam_copy_map_reuse_no_move() {
    assert_arena_copy_collection_reuse("خريطة<عدد، عدد>");
}

#[test]
fn p2_s1_arena_uam_copy_nested_reuse_no_move() {
    assert_arena_copy_collection_reuse("متجه<متجه<عدد>>");
}

#[test]
fn p2_s1_arena_uam_collection_use_after_move_emits_code() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: قائمة<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(!valid, "arena must reject use after move of a collection");
    assert!(
        uam.len() == 1 && uam[0].contains("ق") && uam[0].contains("بعد نقله"),
        "expected one OWN_USE_AFTER_MOVE naming the moved collection, got {:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_vector_use_after_move_emits_code() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(!valid, "arena must reject use after move of a vector");
    assert!(
        uam.len() == 1 && uam[0].contains("ق") && uam[0].contains("بعد نقله"),
        "expected one OWN_USE_AFTER_MOVE naming the moved vector, got {:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_queue_use_after_move_emits_code() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: طابور<نص>;
            متغير م = ق;
            متغير م2 = ق;
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(!valid, "arena must reject use after move of a queue");
    assert!(
        uam.len() == 1 && uam[0].contains("ق") && uam[0].contains("بعد نقله"),
        "expected one OWN_USE_AFTER_MOVE naming the moved queue, got {:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_queue_and_alias_names_resolve_as_collections() {
    for ty in [
        "طابور<نص>",
        "vector<نص>",
        "vec<نص>",
        "queue<نص>",
        "deque<نص>",
    ] {
        let src = format!(
            r#"
                دالة main() -> عدد {{
                    متغير ق: {};
                    متغير م = ق;
                    متغير م2 = ق;
                    أرجع 0
                }}
            "#,
            ty
        );
        let (valid, uam) = arena_uam_diagnostics(&src);
        assert!(!valid, "arena must reject use after move of {ty}");
        assert!(
            uam.len() == 1 && uam[0].contains("ق") && uam[0].contains("بعد نقله"),
            "expected one OWN_USE_AFTER_MOVE for {ty}, got {:?}",
            uam
        );
    }
}

#[test]
fn p2_s1_arena_uam_assignment_marks_moved() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق = "نص";
            متغير م: نص;
            م = ق;
            متغير ع = ق;
            أرجع 0
        }
    "#;
    let (valid, uam) = arena_uam_diagnostics(src);
    assert!(!valid, "assignment of a Move value must mark the source moved");
    assert!(
        uam.len() == 1 && uam[0].contains("ق"),
        "expected one OWN_USE_AFTER_MOVE after assignment, got {:?}",
        uam
    );
}

#[test]
fn p2_s1_arena_uam_scope_state_is_per_scope() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق = "خارج";
            {
                متغير د = "داخل";
                متغير ص = د;
                متغير ع = د;
            }
            متغير ن = ق;
            أرجع 0
        }
    "#;
    let (_valid, uam) = arena_uam_diagnostics(src);
    assert!(
        uam.len() == 1 && uam[0].contains("د"),
        "inner-scope move must not leak to the outer scope, got {:?}",
        uam
    );
}

// ─── Control 15: Collection (move): second use rejected (variant 3). ───
#[test]
fn p2_s1_collection_push_move_vector_reuse_rejected_3() {
    let src = r#"
        دالة main() -> عدد {
            متغير ق: متجه<نص>;
            متغير م = ق;
            متغير م2 = ق;
            متغير م3 = ق;
            متغير م4 = ق;
            أرجع 0
        }
    "#;
    let res = shahin::check(src);
    assert!(res.is_err(), "expected rejection (Move), got {:?}", res);
}

// ─── Control 16: Projected field drop reports its field path, block, and statement. ───
#[test]
fn p2_s1_projected_field_drop_site() {
    let src = r#"
        هيكل زوج { أ: نص, ب: نص }
        دالة main() -> عدد {
            متغير س = زوج { أ: "ا", ب: "ب" };
            متغير ج = س.أ;
            أرجع 0
        }
    "#;
    let sites = shahin::check_with_drop_sites(src)
        .unwrap_or_else(|e| panic!("expected accept, got {:?}", e));
    let projected: Vec<&shahin::DropSite> =
        sites.iter().filter(|site| !site.path.is_empty()).collect();
    assert_eq!(
        projected.len(),
        1,
        "expected exactly one projected field drop: {:?}",
        sites
    );
    let site = projected[0];
    assert_eq!(
        site.function.as_deref(),
        Some("shahin_main"),
        "projected drop must sit in main: {:?}",
        site
    );
    assert_eq!(
        site.local_name.as_deref(),
        Some("س"),
        "projected drop must target the partially moved struct local: {:?}",
        site
    );
    assert_eq!(
        site.local, 0,
        "projected drop must target the struct local slot: {:?}",
        site
    );
    assert_eq!(
        site.path,
        vec!["ب".to_string()],
        "remaining field ب must be reported as the drop field path: {:?}",
        site
    );
    assert_eq!(
        site.block, 0,
        "projected drop must sit in entry block 0: {:?}",
        site
    );
    assert_eq!(
        site.statement, 8,
        "projected drop must sit at statement 8: {:?}",
        site
    );
}
