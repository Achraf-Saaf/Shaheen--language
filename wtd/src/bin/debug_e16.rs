use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    mir_names: Vec<String>,
    errors: Vec<String>,
    cache_keys: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    let cache_keys = a2m.instantiation_cache_keys();
    Output {
        mir_names,
        errors,
        cache_keys,
    }
}

fn normalize_name(n: &str) -> String {
    n.chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}
fn count_specializations(mir_names: &[String], base: &str) -> usize {
    let nb = normalize_name(base);
    mir_names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&format!("{}__", nb)))
        .count()
}

fn main() {
    // p14
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = 1 }
    "#,
    );
    println!("P14 errors: {:?}", out.errors);
    println!("P14 mir_names: {:?}", out.mir_names);
    println!(
        "P14 count جمع: {}",
        count_specializations(&out.mir_names, "جمع")
    );
    println!(
        "P14 has plain جمع: {}",
        out.mir_names.iter().any(|n| normalize_name(n) == "جمع")
    );

    // p16
    let out2 = compile(
        r#"
        دالة مزيج(س: عدد، ص) { ارجع س + ص }
        دالة main() { متغير أ = مزيج("نص"، 2) }
    "#,
    );
    println!("P16 errors: {:?}", out2.errors);
    println!("P16 mir_names: {:?}", out2.mir_names);
    println!(
        "P16 count مزيج: {}",
        count_specializations(&out2.mir_names, "مزيج")
    );
}
