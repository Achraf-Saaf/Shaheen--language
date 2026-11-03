//! D2-A (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 3.3) - the legacy AST carrier
//! must null-initialise every owned slot it destroys at function entry.
//!
//! Why: the AST carrier is the carrier that runs the `Conditional` drop machinery,
//! and its drops are emitted unguarded (`DropStyle::Conditional` pushes the drop
//! unconditionally; no drop flag is created in production). The S6 prologue that
//! makes a drop of an unwritten slot a no-op used to be compiled out for that
//! carrier (`typed_locals_count == 0`), so an unguarded scope-exit `Drop` of a
//! never-written slot could call `shahin_free` on indeterminate alloca contents.
//!
//! The cells assert the codegen invariant directly on the emitted LLVM IR:
//!   * a function that destroys an owned local emits a `store <ptr> null` in its
//!     prologue (before the branch to the first MIR block);
//!   * a function that destroys nothing emits none (the prologue stays clean, so
//!     the guard is scoped to actual destruction sites).
//!
//! Non-vacuity: on the pre-fix tree (`typed_locals_count > 0` gate only) the first
//! cell's prologue contains **no** null store -- measured with the pre-fix binary
//! (`p11_preD2A.txt` = 0, `p11_postD2A.txt` = 1 in the package evidence).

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
        "d2a_module",
        &mut arena,
        &analyzer.get_instantiated_struct_types_snapshot(),
        &empty,
    )
    .expect("generate LLVM IR for entry null-init fixture")
}

/// The function body's prologue: every line of `define ... @name() {` up to (and
/// excluding) the branch into the first MIR block.
fn prologue_of<'a>(ir: &'a str, fn_name: &str) -> Vec<&'a str> {
    let header = format!("define void @{}", fn_name);
    let mut out = Vec::new();
    let mut inside = false;
    for line in ir.lines() {
        if !inside {
            if line.trim_start().starts_with(&header) {
                inside = true;
                out.push(line);
            }
            continue;
        }
        out.push(line);
        if line.trim_start().starts_with("br label %block_") {
            break;
        }
    }
    assert!(
        inside,
        "function {fn_name} not found in the emitted IR:\n{ir}"
    );
    out
}

fn count_null_stores(lines: &[&str]) -> usize {
    lines
        .iter()
        .filter(|l| l.contains("store") && l.contains(" null"))
        .count()
}

/// A loop whose body declares a `string` local that is destroyed inside the loop:
/// the carrier destroys an owned local, so its slot must start null.
///
/// Source (escaped below): `function foo() { for i from 0 to 2 { var s = "a"; print_str(s) } }`
#[test]
fn d2a_function_destroying_an_owned_local_null_initialises_its_slot() {
    let src = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = \"\u{623}\"\n        \u{627}\u{637}\u{628}\u{639}_\u{646}\u{635}(\u{633})\n    }\n}\n";
    let ir = lower_to_ir(src);
    assert!(
        ir.contains("declare void @shahin_free(i8*)"),
        "the module must have the free declaration:\n{ir}"
    );
    let prologue = prologue_of(&ir, "w_foo");
    assert!(
        count_null_stores(&prologue) >= 1,
        "a function that destroys an owned local must null-initialise its slot at entry; prologue was:\n{}",
        prologue.join("\n")
    );
}

/// The same shape without the destruction (`StorageDead` is not a destruction):
/// the prologue must stay free of null stores, so the guard is scoped.
///
/// A `number`-only loop destroys nothing at all.
///
/// Source (escaped below): `function foo() { for i from 0 to 2 { print(i) } }`
#[test]
fn d2a_function_destroying_nothing_keeps_a_clean_prologue() {
    let src = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{627}\u{637}\u{628}\u{639}(i)\n    }\n}\n";
    let ir = lower_to_ir(src);
    let prologue = prologue_of(&ir, "w_foo");
    assert_eq!(
        count_null_stores(&prologue),
        0,
        "a function that destroys nothing must not pay for the guard; prologue was:\n{}",
        prologue.join("\n")
    );
}
