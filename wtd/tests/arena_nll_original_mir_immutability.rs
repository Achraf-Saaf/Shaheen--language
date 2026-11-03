//! Original-MIR immutability under NLL adapter (SH-OWNSEC-NLL-ARENA-02/03).
use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::nll;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn lower(src: &str) -> (Vec<shahin::mir::MirFunction>, SemanticArena) {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (mir, _errs) = a2m.generate_mir(&arena, &sema, root);
    (mir, sema)
}

#[test]
fn original_mir_unchanged_after_adapter() {
    let src = "دالة foo() {\n    متغير ن = \"ق\"\n    متغير ر = &ن\n}\n";
    let (mir, sema) = lower(src);
    assert!(!mir.is_empty());
    let original = &mir[0];
    // Full Debug snapshot covers all fields (instructions, locals, borrows,
    // move_records, drop_records, and every other field).
    let before = format!("{:?}", original);

    let mut adapted = original.clone();
    nll::insert_automatic_drops(&mut adapted, &sema);
    let _errs = nll::validate_nll(&adapted, &sema);

    // The clone must have gained at least one instruction (proving the adapter
    // actually inserted drops, not a no-op).
    let orig_instr: usize = original.blocks.iter().map(|b| b.instructions.len()).sum();
    let adapt_instr: usize = adapted.blocks.iter().map(|b| b.instructions.len()).sum();
    assert!(
        adapt_instr > orig_instr,
        "adapter must insert drops into the clone"
    );

    // The original MIR's full Debug representation must be byte-identical.
    let after = format!("{:?}", original);
    assert_eq!(
        before, after,
        "original MIR must be unchanged by the adapter"
    );
}

#[test]
fn adapter_clone_differs_from_original() {
    let src = "دالة foo() {\n    متغير ن = \"ق\"\n    متغير ر = &ن\n}\n";
    let (mir, sema) = lower(src);
    let original = &mir[0];
    let mut adapted = original.clone();
    nll::insert_automatic_drops(&mut adapted, &sema);
    let orig_instr: usize = original.blocks.iter().map(|b| b.instructions.len()).sum();
    let adapt_instr: usize = adapted.blocks.iter().map(|b| b.instructions.len()).sum();
    assert!(adapt_instr > orig_instr, "clone must gain automatic drops");
    // Full Debug must differ.
    assert_ne!(format!("{:?}", original), format!("{:?}", adapted));
}
