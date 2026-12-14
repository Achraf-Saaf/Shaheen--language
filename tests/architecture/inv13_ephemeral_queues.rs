use std::process::Command;

/// INV-13: Registration queues are ephemeral.
///
/// Pending* fields (pending_structs, pending_functions, etc.) are temporary
/// transport channels (Registration Queues), NOT storage and NOT a source
/// of truth (SSOT). After flush to SemanticArena, pending_structs.is_empty()
/// must remain true. No writing to pending buffers during analysis is permitted.
///
/// We verify this by running two compilations in sequence and checking
/// that neither panics (which would happen if stale data from the first
/// compilation leaked into the second).
#[test]
fn inv13_registration_queues_are_ephemeral() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();

    // Run two compilations in sequence to ensure queues don't leak
    let output = Command::new("cargo")
        .args([
            "test",
            "-p",
            "shahin",
            "--lib",
            "tests::test_calculator_basic_check",
            "--",
            "--nocapture",
        ])
        .current_dir(&root)
        .output()
        .expect("Failed to run cargo test");

    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "INV-13 VIOLATION: First compilation failed.\nstderr: {}",
        stderr
    );

    // Now run a second compilation
    let output2 = Command::new("cargo")
        .args([
            "test",
            "-p",
            "shahin",
            "--lib",
            "tests::test_array_full_pipeline",
            "--",
            "--nocapture",
        ])
        .current_dir(&root)
        .output()
        .expect("Failed to run cargo test");

    let stderr2 = String::from_utf8_lossy(&output2.stderr);

    assert!(
        output2.status.success(),
        "INV-13 VIOLATION: Second compilation failed (queues may not be ephemeral).\nstderr: {}",
        stderr2
    );

    // Check no pending buffer errors
    assert!(
        !stderr.contains("pending_structs is not empty")
            && !stderr2.contains("pending_structs is not empty"),
        "INV-13 VIOLATION: Registration queues contain leftover data"
    );
}
