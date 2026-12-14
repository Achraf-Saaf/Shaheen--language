//! A declaration without an initialiser must start from a defined value.
//!
//! `متغير س: صندوق` used to leave an indeterminate alloca. Reading `س.ع`
//! loaded a garbage pointer that `تحرير` then freed, and an uninitialised
//! `نص` printed whatever heap bytes happened to sit in the slot (measured on
//! `field_init_ptr_probe` and `p56_uninit_str`).
//!
//! The fix zero-initialises exactly the source locals that can be read before
//! a dominating full write in the entry block. Declarations with an
//! initialiser keep their previous prologue, so the golden IR is unchanged.
//!
//! Cells:
//!   * an uninitialised struct slot is zero-initialised (`zeroinitializer`);
//!   * a declaration with an initialiser emits no `zeroinitializer` store.

use std::collections::HashMap;

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

/// Lower `source` on the production (legacy AST) path and render its LLVM IR.
fn lower_to_ir(source: &str) -> String {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    assert!(
        analyzer.errors().is_empty(),
        "semantic errors: {:?}",
        analyzer
            .errors()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );

    let mut arena = shahin::semantic_arena::SemanticArena::new();
    let programs = [&program];
    let (funcs, _diag): (Vec<MirFunction>, _) = generate_mir_from_program(
        &programs[..],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut arena,
    );
    let empty: HashMap<String, shahin::semantic::ShahinType> = HashMap::new();
    generate_ir_from_mir(
        &funcs,
        "decl_zero_init_module",
        &mut arena,
        &analyzer.get_instantiated_struct_types_snapshot(),
        &empty,
    )
    .expect("generate LLVM IR for declaration zero-init fixture")
}

/// `struct box { p: pointer<number> }` with a declaration that has no
/// initialiser and a read of its field.
#[test]
fn uninitialised_struct_slot_is_zero_initialised() {
    let src = "\u{647}\u{64a}\u{643}\u{644} \u{635}\u{646}\u{62f}\u{648}\u{642} { \u{639}: \u{645}\u{624}\u{634}\u{631}<\u{639}\u{62f}\u{62f}> }\n\
\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n\
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633}: \u{635}\u{646}\u{62f}\u{648}\u{642}\n\
    \u{62a}\u{62d}\u{631}\u{64a}\u{631}(\u{633}.\u{639})\n\
}\n";
    let ir = lower_to_ir(src);
    assert!(
        ir.contains("define void @shahin_main()"),
        "main must be a void function:\n{ir}"
    );
    assert!(
        ir.contains("zeroinitializer, { i64* }*"),
        "an uninitialised struct slot must be zero-initialised at entry:\n{ir}"
    );
}

/// A declaration with an initialiser is fully written by its binding and must
/// not pay for an extra zero store.
#[test]
fn initialised_declaration_emits_no_zero_initialiser() {
    let src = "\u{62f}\u{627}\u{644}\u{629} \u{627}\u{644}\u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {\n\
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = 5\n\
    \u{627}\u{637}\u{628}\u{639}(\u{633})\n\
}\n";
    let ir = lower_to_ir(src);
    assert!(
        !ir.contains("zeroinitializer"),
        "an initialised declaration must not emit a zero initialiser:\n{ir}"
    );
}
