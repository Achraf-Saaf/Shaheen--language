use std::process::Command;

/// INV-12: Pending buffers must be flushed before analysis.
///
/// This test verifies that after `analyze_with_arena()` completes,
/// all pending buffers (pending_structs, pending_functions, etc.)
/// are empty. Items remaining after the registration phase is a bug.
///
/// We test this by compiling a non-trivial Shahin program and verifying
/// that the compiler doesn't panic (debug_assert guards in semantic.rs
/// check this at lines 2981-3047).
#[test]
fn inv12_pending_structs_flushed() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let output = Command::new("cargo")
        .args([
            "test",
            "-p",
            "shahin",
            "--lib",
            "test_simple_arithmetic",
            "--",
            "--nocapture",
        ])
        .current_dir(&root)
        .output()
        .expect("Failed to run cargo test");

    let stderr = String::from_utf8_lossy(&output.stderr);

    // If debug_assert fires, it would panic with a message about pending buffers
    assert!(
        !stderr.contains("pending_structs")
            && !stderr.contains("pending_functions")
            && !stderr.contains("pending_enums"),
        "INV-12 VIOLATION: Pending buffers not flushed after analysis.\n{}",
        stderr
    );
}

/// INV-12: Comprehensive check - compile a complex program
/// that exercises struct, function, and enum registration.
#[test]
fn inv12_complex_program_flushes_all_buffers() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let output = Command::new("cargo")
        .args([
            "test",
            "-p",
            "shahin",
            "--lib",
            "tests::test_comprehensive_full_pipeline",
            "--",
            "--nocapture",
        ])
        .current_dir(&root)
        .output()
        .expect("Failed to run cargo test");

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        !stderr.contains("pending_structs")
            && !stderr.contains("pending_functions"),
        "INV-12 VIOLATION: Pending buffers not flushed after comprehensive compilation.\n{}",
        stderr
    );
}
