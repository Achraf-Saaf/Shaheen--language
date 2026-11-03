// ═══════════════════════════════════════════════════════════════════════
// C3.4 — Super Traits + Method Resolution Gate Tests
// ═══════════════════════════════════════════════════════════════════════

use shahin::type_inference::error::{PrimitiveType, TypeTerm};
use shahin::type_inference::trait_registry::{
    TraitDefinition, TraitMethodInfo, TraitRegistry, TraitResolution,
};

fn tinfo(name: &str, methods: Vec<&str>, super_traits: Vec<&str>) -> TraitDefinition {
    TraitDefinition {
        name: name.to_string(),
        methods: methods
            .into_iter()
            .map(|m| TraitMethodInfo {
                name: m.to_string(),
                params: vec![],
                return_type: "Void".to_string(),
            })
            .collect(),
        has_default_impl: false,
        super_traits: super_traits.into_iter().map(|s| s.to_string()).collect(),
        associated_types: vec![],
    }
}

fn solved() -> TraitResolution {
    TraitResolution::Solved
}
fn unsatisfied(type_name: &str, trait_name: &str) -> TraitResolution {
    TraitResolution::Unsatisfied {
        type_name: type_name.to_string(),
        trait_name: trait_name.to_string(),
    }
}

// ─── G0: Direct super trait ────────────────────────────────────────

#[test]
fn g34_g0_direct_super_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Equatable", vec!["equals"], vec![]));
    r.register_trait(tinfo("Hashable", vec!["hash"], vec!["Equatable"]));
    r.register_impl("Hashable", "Key");

    assert_eq!(r.check_trait("Key", "Hashable"), solved());
    assert_eq!(r.check_trait("Key", "Equatable"), solved());
}

#[test]
fn g34_g0_no_super_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("A", vec![], vec![]));
    r.register_trait(tinfo("B", vec![], vec![]));
    r.register_impl("A", "X");

    assert_eq!(r.check_trait("X", "B"), unsatisfied("X", "B"));
}

// ─── G1: Transitive super trait ────────────────────────────────────

#[test]
fn g34_g1_transitive_super_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Root", vec![], vec![]));
    r.register_trait(tinfo("Mid", vec![], vec!["Root"]));
    r.register_trait(tinfo("Leaf", vec![], vec!["Mid"]));
    r.register_impl("Leaf", "Obj");

    assert_eq!(r.check_trait("Obj", "Leaf"), solved());
    assert_eq!(r.check_trait("Obj", "Mid"), solved());
    assert_eq!(r.check_trait("Obj", "Root"), solved());
}

// ─── G2: Cycle detection ───────────────────────────────────────────

#[test]
fn g34_g2_cycle_detection() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("A", vec![], vec!["B"]));
    r.register_trait(tinfo("B", vec![], vec!["A"]));
    r.register_impl("A", "Cyclic");

    // Cyclic implements A, and A: B → Cyclic satisfies B via super trait.
    assert_eq!(r.check_trait("Cyclic", "A"), solved());
    assert_eq!(r.check_trait("Cyclic", "B"), solved());

    // D only implements B — B: A but A: B would create cycle.
    r.register_impl("B", "D");
    assert_eq!(r.check_trait("D", "B"), solved());
    assert_eq!(r.check_trait("D", "A"), solved());
}

// ─── G3: Super trait traversal with TypeTerm ────────────────────────

#[test]
fn g34_g3_typeterm_super_trait() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Readable", vec!["read"], vec![]));
    r.register_trait(tinfo("Writable", vec!["write"], vec!["Readable"]));
    r.register_impl("Writable", "File");

    let term_str = TypeTerm::Primitive(PrimitiveType::Str);
    assert_eq!(
        r.check_type_term(&term_str, "Readable"),
        unsatisfied("نص", "Readable")
    );

    let term_file = TypeTerm::Compound(shahin::type_inference::error::CompoundType::Named {
        name: "File".to_string(),
        args: vec![],
    });
    assert_eq!(r.check_type_term(&term_file, "Readable"), solved());
    assert_eq!(r.check_type_term(&term_file, "Writable"), solved());
}

// ─── G4: Method resolution — direct impl ───────────────────────────

#[test]
fn g34_g4_resolve_direct_method() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Math", vec!["add", "sub"], vec![]));
    r.register_impl("Math", "Num");

    let add = TraitMethodInfo {
        name: "add".to_string(),
        params: vec!["x".to_string()],
        return_type: "Num".to_string(),
    };
    let sub = TraitMethodInfo {
        name: "sub".to_string(),
        params: vec!["x".to_string()],
        return_type: "Num".to_string(),
    };
    r.register_impl_method("Math", "Num", add);
    r.register_impl_method("Math", "Num", sub);

    let resolved = r.resolve_method("Math", "Num", "add");
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().params, vec!["x".to_string()]);

    assert!(r.resolve_method("Math", "Num", "sub").is_some());
}

// ─── G5: Method resolution — via super trait ───────────────────────

#[test]
fn g34_g5_resolve_super_trait_method() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Equatable", vec!["equals"], vec![]));
    r.register_trait(tinfo("Hashable", vec!["hash"], vec!["Equatable"]));

    r.register_impl("Hashable", "Key");
    r.register_impl("Equatable", "Key");

    let equals = TraitMethodInfo {
        name: "equals".to_string(),
        params: vec!["other".to_string()],
        return_type: "boolean".to_string(),
    };
    r.register_impl_method("Equatable", "Key", equals);

    let resolved = r.resolve_method("Hashable", "Key", "equals");
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().params, vec!["other".to_string()]);
}

// ─── G6: Method resolution — deep super trait chain ────────────────

#[test]
fn g34_g6_resolve_deep_chain() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Root", vec!["root_method"], vec![]));
    r.register_trait(tinfo("Mid", vec![], vec!["Root"]));
    r.register_trait(tinfo("Leaf", vec!["leaf_method"], vec!["Mid"]));
    r.register_impl("Leaf", "DeepObj");

    let root_method = TraitMethodInfo {
        name: "root_method".to_string(),
        params: vec![],
        return_type: "void".to_string(),
    };
    r.register_impl_method("Root", "DeepObj", root_method);

    let resolved = r.resolve_method("Leaf", "DeepObj", "root_method");
    assert!(resolved.is_some());
    assert_eq!(resolved.unwrap().name, "root_method");
}

// ─── G7: Method resolution — not found ─────────────────────────────

#[test]
fn g34_g7_method_not_found() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("A", vec!["a_method"], vec![]));
    r.register_impl("A", "X");

    assert!(r.resolve_method("A", "X", "nonexistent").is_none());
}

#[test]
fn g34_g7_method_not_found_different_type() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("A", vec!["a_method"], vec![]));
    r.register_impl("A", "X");

    let m = TraitMethodInfo {
        name: "a_method".to_string(),
        params: vec![],
        return_type: "void".to_string(),
    };
    r.register_impl_method("A", "X", m);

    assert!(r.resolve_method("A", "Y", "a_method").is_none());
}

// ─── G8: has_method_in_hierarchy ───────────────────────────────────

#[test]
fn g34_g8_has_method_in_hierarchy() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Base", vec!["base_method"], vec![]));
    r.register_trait(tinfo("Derived", vec!["derived_method"], vec!["Base"]));

    assert!(r.has_method_in_hierarchy("Derived", "base_method"));
    assert!(r.has_method_in_hierarchy("Derived", "derived_method"));
    assert!(!r.has_method_in_hierarchy("Base", "derived_method"));
}

#[test]
fn g34_g8_has_method_deep_chain() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("A", vec!["a1"], vec![]));
    r.register_trait(tinfo("B", vec!["b1"], vec!["A"]));
    r.register_trait(tinfo("C", vec!["c1"], vec!["B"]));

    assert!(r.has_method_in_hierarchy("C", "a1"));
    assert!(r.has_method_in_hierarchy("C", "b1"));
    assert!(r.has_method_in_hierarchy("C", "c1"));
    assert!(!r.has_method_in_hierarchy("A", "c1"));
}

// ─── G9: Mixed — multiple types, multiple traits ───────────────────

#[test]
fn g34_g9_mixed_scenario() {
    let mut r = TraitRegistry::new();
    r.register_trait(tinfo("Printable", vec!["print"], vec![]));
    r.register_trait(tinfo(
        "Debuggable",
        vec!["debug", "print"],
        vec!["Printable"],
    ));

    r.register_impl("Printable", "A");
    r.register_impl_method(
        "Printable",
        "A",
        TraitMethodInfo {
            name: "print".to_string(),
            params: vec![],
            return_type: "void".to_string(),
        },
    );

    r.register_impl("Debuggable", "B");
    r.register_impl_method(
        "Debuggable",
        "B",
        TraitMethodInfo {
            name: "debug".to_string(),
            params: vec![],
            return_type: "void".to_string(),
        },
    );
    r.register_impl_method(
        "Printable",
        "B",
        TraitMethodInfo {
            name: "print".to_string(),
            params: vec![],
            return_type: "void".to_string(),
        },
    );

    assert_eq!(r.check_trait("A", "Printable"), solved());
    assert_eq!(
        r.check_trait("A", "Debuggable"),
        unsatisfied("A", "Debuggable")
    );

    assert_eq!(r.check_trait("B", "Debuggable"), solved());
    assert_eq!(r.check_trait("B", "Printable"), solved());

    assert!(r.resolve_method("Debuggable", "B", "debug").is_some());
    assert!(r.resolve_method("Debuggable", "B", "print").is_some());
    assert!(r.resolve_method("Printable", "A", "print").is_some());
}
