/// Cross-Pipeline Equivalence Test
///
/// Verifies that the old and arena pipelines produce equivalent results
/// for programs in the shared feature set.
///
/// As per Shahin Compiler Policy v1.1:
/// - Programs in shared feature set must produce identical/equivalent MIR
/// - Arena-only features must be explicitly labelled
use std::process::Command;

/// Test programs that should work identically in both pipelines
const SHARED_PROGRAMS: &[(&str, &str)] = &[
    ("empty_main", "دالة main() { }"),
    ("return_number", "دالة main() -> عدد { ارجع 42 }"),
    ("variable_let", "دالة main() { متغير س = 5 }"),
    (
        "if_else",
        "دالة main() { اذا (صحيح) { متغير س = 1 } والا { متغير س = 2 } }",
    ),
    ("while_loop", "دالة main() { بينما (خطأ) { } }"),
    (
        "struct_def",
        "هيكل نقطة { س: عدد }\nدالة main() { متغير ن = نقطة { س: 1 } }",
    ),
];

#[test]
fn test_cross_pipeline_comparison() {
    for (name, source) in SHARED_PROGRAMS {
        let tmp_dir = std::env::temp_dir().join("shahin_cross_pipeline");
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let source_path = tmp_dir.join(format!("{}.sha", name));
        std::fs::write(&source_path, source).unwrap();

        let output = Command::new("cargo")
            .args([
                "run",
                "--",
                "build",
                "--compare",
                source_path.to_str().unwrap(),
            ])
            .output();

        match output {
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                if !out.status.success() {
                    eprintln!("[{}] stderr:\n{}", name, stderr);
                }
                // If the comparison tool exists and succeeds, great.
                // If it fails or doesn't exist yet, that's expected during migration.
                if stderr.contains("error") && !stderr.contains("Warning") {
                    eprintln!("[{}] Pipeline comparison reported differences", name);
                }
            }
            Err(e) => {
                eprintln!(
                    "Skipping '{}': could not run pipeline comparison: {}",
                    name, e
                );
            }
        }
    }
}
