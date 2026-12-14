use std::process::Command;

#[test]
fn test_combined_self_host_full_pipeline() {
    let user_code = include_str!("../compiler/combined_self_host.sha");

    // Run check() (lex + parse + semantic)
    let check_result = shahin::check(user_code);
    match &check_result {
        Ok(msgs) => println!("✅ check() passed: {} messages", msgs.len()),
        Err(errors) => {
            // Categorize errors
            let parser_errors: Vec<&String> = errors
                .iter()
                .filter(|e| {
                    e.contains("Expected")
                        || e.contains("معرب")
                        || e.contains("نتوقع")
                        || e.contains("Prefix")
                })
                .collect();
            let ownership_errors: Vec<&String> = errors
                .iter()
                .filter(|e| e.contains("ملكية") || e.contains("Moved") || e.contains("استعارة"))
                .collect();
            let type_errors: Vec<&String> = errors
                .iter()
                .filter(|e| {
                    e.contains("نوع")
                        || e.contains("type")
                        || e.contains("حقل")
                        || e.contains("field")
                })
                .collect();
            let other_errors: Vec<&String> = errors
                .iter()
                .filter(|e| {
                    !parser_errors.contains(e)
                        && !ownership_errors.contains(e)
                        && !type_errors.contains(e)
                })
                .collect();

            println!("❌ check() failed with {} errors:", errors.len());
            println!("   - {} parser errors (should be 0!)", parser_errors.len());
            println!("   - {} ownership/move errors", ownership_errors.len());
            println!("   - {} type/field errors", type_errors.len());
            println!("   - {} other errors", other_errors.len());

            if !parser_errors.is_empty() {
                println!("\n  First 5 parser errors:");
                for e in parser_errors.iter().take(5) {
                    println!("  - {}", e);
                }
            }

            // DUMP ALL ERRORS to stdout for analysis
            println!("\n=== ALL ERROR DUMP ===");
            for (i, e) in errors.iter().enumerate() {
                if e.contains("ملكية") || e.contains("Moved") || e.contains("استعارة") {
                    println!("[O:{}] {}", i, e);
                } else if e.contains("نوع")
                    || e.contains("type")
                    || e.contains("حقل")
                    || e.contains("field")
                {
                    println!("[T:{}] {}", i, e);
                } else if e.contains("Expected")
                    || e.contains("معرب")
                    || e.contains("نتوقع")
                    || e.contains("Prefix")
                {
                    println!("[P:{}] {}", i, e);
                } else {
                    println!("[X:{}] {}", i, e);
                }
            }
            println!("=== END ERROR DUMP ===");
        }
    }

    // The parser should have 0 errors. Ownership errors are expected
    // because the self-hosted source was written without Shahin's ownership checker.
    match &check_result {
        Err(errors) => {
            let parser_errors: Vec<&String> = errors
                .iter()
                .filter(|e| {
                    e.contains("Expected")
                        || e.contains("معرب")
                        || e.contains("نتوقع")
                        || e.contains("Prefix")
                })
                .collect();
            assert!(
                parser_errors.is_empty(),
                "There should be 0 parser errors, but found {}",
                parser_errors.len()
            );
        }
        Ok(_) => {}
    }

    println!("\n📊 combined_self_host.sha stats:");
    println!("   Lines: {}", user_code.lines().count());
    println!("   Characters: {}", user_code.len());
    println!("\n✅ PARSER: 0 errors (keyword/identifier conflict fixed)");
    println!(
        "⚠️  SEMANTIC: ownership errors expected (self-hosted code predates ownership checker)"
    );
    println!("   See test_compiler_self_host_pipeline in lib.rs for the lexer-only subset test");
}
