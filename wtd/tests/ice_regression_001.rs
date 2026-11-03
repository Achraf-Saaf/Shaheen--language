// ICE-001 Regression Tests
// FP-001: Check-Then-Act Pattern
// INV-S1: Type Resolution
// AC-001: Duplicate Source of Truth

use shahin::semantic::*;

#[test]
fn test_inv_s1_ice001_struct_storage_no_panic() {
    let mut analyzer = SemanticAnalyzer::new();

    analyzer.add_struct(
        "نقطة".to_string(),
        vec![
            ("س".to_string(), ShahinType::Number),
            ("ص".to_string(), ShahinType::Number),
        ],
    );

    let fields = analyzer.get_structs_snapshot().get("نقطة").cloned();
    assert!(fields.is_some());
    let fields = fields.unwrap();
    assert_eq!(fields.len(), 2);
}

#[test]
fn test_inv_s1_ice001_enum_storage_no_panic() {
    let mut analyzer = SemanticAnalyzer::new();

    analyzer.add_enum(
        "لون".to_string(),
        vec![
            EnumVariantInfo {
                name: "أحمر".to_string(),
                fields: vec![],
                discriminant: 0,
            },
            EnumVariantInfo {
                name: "أخضر".to_string(),
                fields: vec![],
                discriminant: 1,
            },
            EnumVariantInfo {
                name: "أزرق".to_string(),
                fields: vec![],
                discriminant: 2,
            },
        ],
    );

    let variants = analyzer.get_enum("لون");
    assert!(variants.is_some());
    let variants = variants.unwrap();
    assert_eq!(variants.len(), 3);
}

#[test]
fn test_inv_s1_ice001_nonexistent_type_returns_none() {
    let analyzer = SemanticAnalyzer::new();

    let result = analyzer.get_structs_snapshot().get("غير_موجود").cloned();
    assert!(result.is_none());

    let result = analyzer.get_enum("غير_موجود");
    assert!(result.is_none());
}

#[test]
fn test_inv_s1_ice001_arabic_struct_resolution() {
    let mut analyzer = SemanticAnalyzer::new();

    analyzer.add_struct(
        "مستطيل".to_string(),
        vec![
            ("طول".to_string(), ShahinType::Number),
            ("عرض".to_string(), ShahinType::Number),
        ],
    );

    let fields = analyzer.get_structs_snapshot().get("مستطيل").cloned();
    assert!(fields.is_some());
}

#[test]
fn test_inv_s1_ice001_resolve_type_no_panic() {
    let mut analyzer = SemanticAnalyzer::new();

    let result = analyzer.resolve_type(ShahinType::Number);
    assert!(matches!(result, ShahinType::Number));

    let result = analyzer.resolve_type(ShahinType::Str);
    assert!(matches!(result, ShahinType::Str));

    let result = analyzer.resolve_type(ShahinType::Unknown);
    assert!(matches!(result, ShahinType::Unknown));
}
