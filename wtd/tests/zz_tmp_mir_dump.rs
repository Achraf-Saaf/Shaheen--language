use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn dump(source: &str) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    let errs: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(errs.is_empty(), "semantic errors: {:?}", errs);
    let mut sema = SemanticArena::new();
    let (mir, collector) = generate_mir_from_program(
        &[&program],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let merrs: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    println!("MIR diagnostics: {:?}", merrs);
    for f in &mir {
        println!(
            "FUNC {:?} params={} locals={}",
            f.name,
            f.param_count,
            f.locals.len()
        );
        for (i, b) in f.blocks.iter().enumerate() {
            println!("  block {}:", i);
            for (j, ins) in b.instructions.iter().enumerate() {
                println!("    [{}] {:?}", j, ins);
            }
            println!("    term {:?}", b.terminator);
        }
        for (i, borrow) in f.borrows.iter().enumerate() {
            println!("  borrow[{}] = {:?}", i, borrow);
        }
    }
}

#[test]
fn dump_borrow_probe() {
    let source = include_str!("b23_probe_borrow.sha");
    println!("=== b23_probe_borrow ===");
    dump(source);
}

#[test]
fn dump_dangling_return() {
    let source = r#"
    دالة يرجع_مرجع() -> &عدد {
        متغير س = 5;
        ارجع &س;
    }
    "#;
    println!("=== dangling return ===");
    dump(source);
}
