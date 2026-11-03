// Phase 2: Only Lexer → Parser → AST → Validator → Printer
use crate::compiler_session::CompilerSession;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::serializer::{program_to_json, validate_ast};
use shahin::source_manager::FileId;
use std::env;
use std::fs;

pub fn run_phase2() {
    let args: Vec<String> = env::args().collect();
    let input_path = if args.len() > 2 {
        &args[2]
    } else {
        "test_phase2.sha"
    };

    let input = fs::read_to_string(input_path)
        .unwrap_or_else(|_| panic!("Could not read file: {}", input_path));

    println!("=== Phase 2: Lexer → Parser → AST → Validator → Printer ===");
    println!();

    let lexer = Lexer::new(&input);
    let mut session = CompilerSession::default();
    let file_id_num = session
        .diagnostics
        .register_file(input.clone(), "[phase2]".to_string());
    let mut parser = Parser::new(lexer, &mut session, FileId::from_u32(file_id_num as u32));
    let program = parser.parse_program();

    if !parser.errors().is_empty() {
        println!("Parser Errors:");
        for err in parser.errors() {
            println!("  - {}", err);
        }
        std::process::exit(1);
    }
    println!("✅ Parser completed without errors");

    match validate_ast(&program) {
        Ok(_) => println!("✅ AST validation passed"),
        Err(errs) => {
            println!("❌ AST validation failed:");
            for err in errs {
                println!("  - {}", err);
            }
            std::process::exit(1);
        }
    }

    println!();
    println!("=== AST Output (JSON) ===");
    println!("{}", program_to_json(&program));
}
