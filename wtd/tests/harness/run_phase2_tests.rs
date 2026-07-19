
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("=== Phase 1: Running all Parser Tests ===");
    // First, let's get all the test files in tests directory!
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests");

    let test_dirs = &[
        base.join("harness").join("inputs").join("parser"),
        base.join("basics"),
        base.join("features"),
    ];

    let mut all_passed = true;

    for dir in test_dirs {
        println!("\nTesting directory: {:?}", dir);
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension() {
                    if ext == "sha" || ext == "shahin" || ext == "wtd" {
                        println!("\nTest: {:?}", path.file_name().unwrap());
                        // Now run the test with phase2!
                        // We'll use the built shahin.exe!
                        let output = std::process::Command::new("target/debug/shahin.exe")
                            .arg("--phase2")
                            .arg(path.to_str().unwrap())
                            .output();
                        match output {
                            Ok(out) => {
                                if out.status.success() {
                                    println!("✅ PASS");
                                } else {
                                    eprintln!("❌ FAIL (exit code: {:?})", out.status.code());
                                    eprintln!("Stderr:\n{}", String::from_utf8_lossy(&out.stderr));
                                    all_passed = false;
                                }
                            }
                            Err(e) => {
                                eprintln!("❌ ERROR executing test: {}", e);
                                all_passed = false;
                            }
                        }
                    }
                }
            }
        }
    }

    if all_passed {
        println!("\n✅ All Tests Passed!");
    } else {
        eprintln!("\n❌ Some Tests Failed!");
        std::process::exit(1);
    }
}
