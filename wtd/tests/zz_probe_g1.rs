//! Temporary probe: what does e3_c15 fail with post-G1-fix?

#[test]
fn probe_e3_c15_error() {
    let src = "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) } دالة main() -> عدد { متغير ر = قدِّر(1); متغير س = ر == ر; ارجع 0 }";
    match shahin::check(src) {
        Ok(_) => println!("PROBE_C15 = OK"),
        Err(e) => {
            for err in &e {
                let cp: Vec<u32> = err.chars().map(|c| c as u32).collect();
                println!("PROBE_C15_ERR cp={:?}", cp);
            }
            println!("PROBE_C15_ERR text=[{}]", e.join("; "));
        }
    }
}

#[test]
fn probe_e3_c15_parse_level() {
    // Re-stringify the annotation to see if the parser still produces the same
    // `نتيجه<عدد, نص>` text as before the fix.
    use shahin::ast::FunctionStatement;
    use shahin::compiler_session::CompilerSession;
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    let src = "دالة قدِّر(x: عدد) -> نتيجه<عدد، نص> { نجاح(x) }";
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(Lexer::new(src), &mut session, FileId::new());
    let program = parser.parse_program();
    println!("PROBE_C15_PARSE_ERRORS={}", parser.errors().len());
    let mut texts: Vec<String> = Vec::new();
    for s in &program.statements {
        if let Some(f) = s.as_any().downcast_ref::<FunctionStatement>() {
            let ret = f
                .return_type
                .as_ref()
                .map(|t| t.value.clone())
                .unwrap_or_default();
            texts.push(format!("ret=[{}]", ret));
        }
    }
    for t in &texts {
        let cp: Vec<u32> = t.chars().map(|c| c as u32).collect();
        println!("PROBE_STR cp={:?}", cp);
    }
    println!("PROBE_STR [{:?}]", texts);
}
