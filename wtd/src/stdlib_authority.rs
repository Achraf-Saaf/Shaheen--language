//! AO-STDLIB-UNSUPPORTED-BOUNDARY-01 — the honest half of the stdlib surface.
//!
//! The nine auto-loaded stdlib files declare 128 `خارجي` functions. Only the
//! ones the front end registered in `builtin_registry` are backed by an
//! ownership signature, a lowering mapping and a runtime definition. The rest
//! are promises this build cannot keep.
//!
//! Before this module a call to any of them was rejected with `E30010`
//! ("توقيع الملكية مفقود") on the legacy path or `متغير غير معرّف` on the arena
//! path. Both are fail-closed, but both blame the wrong thing: the declaration
//! exists and is well formed; this build simply does not implement it.
//!
//! The authority is `builtin_registry::is_builtin` itself, so the supported and
//! unsupported halves cannot drift: registering a name moves it from one side
//! to the other in the same edit.

use std::collections::HashSet;

use crate::builtin_registry;

/// Every `خارجي` name declared by the given stdlib header that the current
/// build does not support.
///
/// The header is the exact prelude text the analyzer/arena was built with, so
/// the classification always matches what the program can see. An empty header
/// means "no prelude" (library/test callers) and classifies nothing.
pub fn unsupported_declarations(header: &str) -> HashSet<String> {
    let mut unsupported = HashSet::new();
    if header.is_empty() {
        return unsupported;
    }

    // The lexer folds hamza / taa-marbuta / alef-maqsura inside identifiers, so
    // parsing the header yields the same spelling call sites carry.
    let lexer = crate::lexer::Lexer::new(header);
    let mut session = crate::compiler_session::CompilerSession::default();
    let mut parser = crate::parser::Parser::new(lexer, &mut session, Default::default());
    let program = parser.parse_program();

    for stmt in &program.statements {
        if let Some(ext) = stmt.as_any().downcast_ref::<crate::ast::ExternStatement>() {
            let name = ext.name.value.clone();
            if !builtin_registry::is_builtin(&name) {
                unsupported.insert(name);
            }
        }
    }

    unsupported
}

/// One sentence for every pipeline, so the legacy analyzer and the arena report
/// the same truth about the same name.
pub fn unsupported_message(name: &str) -> String {
    format!(
        "الدالة '{}' معلنة في المكتبة القياسية لكنها غير مدعومة في هذه النسخة: \
         لا يوجد تنفيذ أو نموذج ملكية مسجَّل لها",
        name
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A registered builtin is supported even when the header declares it; a
    /// declaration that was never registered is not. Neither side is a
    /// hardcoded list.
    #[test]
    fn classification_follows_the_registry() {
        let header = "خارجي دالة نص_ابحث(النص: نص, الجزء: نص) -> عدد\n\
                      خارجي دالة نص_كرر(النص: نص, العدد: عدد) -> نص\n";
        let unsupported = unsupported_declarations(header);
        assert!(
            !unsupported.contains("نص_ابحث"),
            "a registered builtin must stay supported: {:?}",
            unsupported
        );
        assert!(
            unsupported.contains("نص_كرر"),
            "an unregistered declaration must be classified: {:?}",
            unsupported
        );
    }

    #[test]
    fn empty_header_classifies_nothing() {
        assert!(unsupported_declarations("").is_empty());
    }
}
