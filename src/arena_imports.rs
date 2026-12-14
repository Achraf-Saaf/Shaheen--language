//! AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 (#19, ast.sha lowering completeness).
//!
//! The Arena route used to convert only the main program: `convert_program`
//! turned an `استورد` into a `Node::ImportStatement` and `SemanticArena`'s
//! `visit_import_statement` only checked that the file exists (the
//! AO-ARENA-IMPORT-NOTFOUND-01 verdict). The imported module was never read,
//! parsed, analyzed, or lowered, so its functions never entered the Arena
//! analysis/ownership path. Measured on `compiler/ast.sha` (imports
//! `compiler/span`): legacy lowers 4 module functions, Arena lowered only a
//! synthesised `shahin_main` — part of the program was silently unanalyzed.
//!
//! Legacy loads imported modules in `SemanticAnalyzer::analyze_import_statement`
//! (`src/semantic/mod.rs`) into `imported_programs`, which `main.rs` merges into
//! `all_programs` (imported first) for `generate_mir_from_program`. This module
//! is the Arena-side mirror of that loading step. It reuses the ONE shared
//! import resolver (`import_paths`, D-4 single authority) and the same parse
//! service, parses each module's OWN source (the stdlib prelude already lives in
//! the main arena program, so it is not re-prepended here), resolves nested
//! imports relative to the importing file (D-5/#85), guards cycles, and dedups
//! diamond imports by canonical path. The expanded declarations are converted
//! into the arena root so `SemanticArena.analyze` registers their ownership
//! signatures and `ArenaToMir.generate_mir` lowers them — imported first, exactly
//! like legacy.
//!
//! This is an evidence-completeness repair, not an ownership-rule change: no
//! rule is weakened, no diagnostic silenced. The unresolvable-import fail-closed
//! verdict is preserved (the main program's `ImportStatement` nodes are kept, so
//! `visit_import_statement` still emits `تعذر إيجاد الملف`), and loading failures
//! here are returned as fail-closed errors.

use crate::ast::{ImportStatement, Program, Statement};
use crate::compiler_session::CompilerSession;
use crate::lexer::Lexer;
use crate::normalizer::normalize_program;
use crate::parser::Parser;
use crate::source_manager::SourceManager;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Expand `program` with the declarations of every reachable imported module.
///
/// Imported modules' own (non-import) declarations are placed FIRST, in
/// dependency order (a module's imports before the module), deduped by canonical
/// path and cycle-guarded — mirroring legacy's `all_programs` ordering so imported
/// function signatures precede the main program's calls. The main program's own
/// statements are preserved unchanged at the end, **including its
/// `ImportStatement` nodes**, which keep the fail-closed notfound verdict.
///
/// `sources` must be the same manager used by the caller's span resolver.
/// Each imported source is registered before parsing, so its AST byte ranges
/// retain a resolvable file identity through conversion and ownership analysis.
///
/// Returns the expanded program plus any fail-closed loading errors (missing
/// file, circular import, read failure, parse failure). The caller must treat a
/// non-empty error list as a hard barrier, exactly like the legacy analyzer.
pub fn expand_program_imports(
    program: &Program,
    import_base: Option<&Path>,
    sources: &mut SourceManager,
) -> (Program, Vec<String>) {
    let mut visited: HashSet<PathBuf> = HashSet::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    let mut imported: Vec<Box<dyn Statement>> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    load_recursive(
        program,
        import_base,
        true,
        &mut visited,
        &mut stack,
        &mut imported,
        &mut errors,
        sources,
    );

    let mut statements = imported;
    statements.extend(program.statements.iter().map(|s| s.clone()));
    (
        Program {
            statements,
            span: program.span,
        },
        errors,
    )
}

#[allow(clippy::too_many_arguments)]
fn load_recursive(
    program: &Program,
    base: Option<&Path>,
    is_root: bool,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
    out: &mut Vec<Box<dyn Statement>>,
    errors: &mut Vec<String>,
    sources: &mut SourceManager,
) {
    for stmt in &program.statements {
        let Some(imp) = stmt.as_any().downcast_ref::<ImportStatement>() else {
            continue;
        };
        let path = imp.path.value.clone();

        let Some(full) = crate::import_paths::resolve_import_path_from(&path, base) else {
            // A root-level unresolvable import is already reported fail-closed by
            // `SemanticArena::visit_import_statement` (the main program keeps its
            // `ImportStatement` nodes); do not duplicate that diagnostic. Nested
            // imports have their `ImportStatement` stripped during inlining, so
            // the loader must report them here.
            if !is_root {
                errors.push(format!("تعذر إيجاد الملف: {}", path));
            }
            continue;
        };
        let full = PathBuf::from(full);
        let canon = full.canonicalize().unwrap_or_else(|_| full.clone());

        // A path already on the current recursion chain is a genuine cycle.
        if stack.contains(&canon) {
            errors.push(format!("استيراد دائري: {}", path));
            continue;
        }
        // Already loaded via another branch (diamond import): include it once.
        if !visited.insert(canon.clone()) {
            continue;
        }

        let Ok(src) = std::fs::read_to_string(&full) else {
            errors.push(format!("تعذر قراءة الملف المستورد: {}", path));
            continue;
        };

        // Parse the imported file's OWN source only — do NOT prepend the stdlib
        // header here. Design (a) inlines these declarations into the main arena
        // program, which already carries the stdlib prelude (`combined_source`),
        // so the imported functions resolve stdlib symbols against that single
        // prelude during `SemanticArena.analyze`. Prepending the header would
        // parse the whole prelude as part of the module and inline it into the
        // root (measured: stdlib structs/functions leaked + spurious extern-unsafe
        // diagnostics). Legacy prepends only because it analyzes the module in
        // isolation; the inline path does not. AO-IMPORT-AUTHORITY-SCOPE-01: the
        // boundary is the file's own declarations, which is exactly what we parse.
        // A fresh but unregistered FileId loses every imported position in
        // conversion. Use the caller's source authority, not a detached session.
        let file_id = sources.add_file(canon.clone(), src.clone());
        let lexer = Lexer::new(&src);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let imported_program = parser.parse_program();
        if !parser.errors().is_empty() {
            errors.push(format!("خطأ في تحليل الملف المستورد: {}", path));
            continue;
        }
        let imported_program = normalize_program(&imported_program);

        // D-5/#85: an import inside the imported file resolves relative to THAT
        // file's directory, not the process working directory.
        let nested_base = full.parent().map(|p| p.to_path_buf());

        stack.push(canon);
        load_recursive(
            &imported_program,
            nested_base.as_deref(),
            false,
            visited,
            stack,
            out,
            errors,
            sources,
        );
        stack.pop();

        // Inline this module's own declarations. Its `ImportStatement` nodes are
        // dropped: their content was already inlined by the recursion above, and
        // keeping them would re-run the existence check under the wrong base.
        for s in &imported_program.statements {
            if s.as_any().downcast_ref::<ImportStatement>().is_none() {
                out.push(s.clone());
            }
        }
    }
}
