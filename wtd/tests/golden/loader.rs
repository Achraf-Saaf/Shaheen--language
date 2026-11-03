use crate::golden::expected::ExpectedTestCase;
use std::path::PathBuf;

/// Load a golden test case: returns (source_code, expected_metadata).
pub fn load_golden_test(base_path: &str) -> (String, ExpectedTestCase) {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    let sha_path = manifest.join(format!("{}.sha", base_path));
    let source = std::fs::read_to_string(&sha_path)
        .unwrap_or_else(|e| panic!("Failed to read source file {}: {}", sha_path.display(), e));

    let expected_path = manifest.join(format!("{}.expected.json", base_path));
    let expected_json = std::fs::read_to_string(&expected_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read expected file {}: {}",
            expected_path.display(),
            e
        )
    });
    let expected: ExpectedTestCase = serde_json::from_str(&expected_json)
        .unwrap_or_else(|e| panic!("Failed to parse {}: {}", expected_path.display(), e));

    (source, expected)
}
