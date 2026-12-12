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

/// One `خارجي` declaration read from the prelude text, as the parser produced it.
///
/// `return_type` is the declared type *spelling* (`عدد`, `نص`, `-> ` absent for
/// a declaration that names none), never a `TypeId`: this module stays a reader
/// of the header, and the engine that owns types turns the spelling into a kind.
#[derive(Debug, Clone)]
pub struct ExternDecl {
    pub name: String,
    pub return_type: Option<String>,
}

/// Every `خارجي` declaration the header carries, in source order.
///
/// This is the single reader of prelude declarations: `unsupported_declarations`
/// and the arena's AO-EXTERN-RETURN-TYPE-UNKNOWN-01 registration both come
/// through here, so the two views of the same text cannot drift apart.
pub fn extern_declarations(header: &str) -> Vec<ExternDecl> {
    if header.is_empty() {
        return Vec::new();
    }
    // The lexer folds hamza / taa-marbuta / alef-maqsura inside identifiers, so
    // parsing the header yields the same spelling call sites carry.
    let lexer = crate::lexer::Lexer::new(header);
    let mut session = crate::compiler_session::CompilerSession::default();
    let mut parser = crate::parser::Parser::new(lexer, &mut session, Default::default());
    let program = parser.parse_program();
    program
        .statements
        .iter()
        .filter_map(|stmt| {
            let ext = stmt
                .as_any()
                .downcast_ref::<crate::ast::ExternStatement>()?;
            Some(ExternDecl {
                name: ext.name.value.clone(),
                return_type: ext
                    .return_type
                    .as_ref()
                    .map(|r| r.value.clone())
                    .filter(|text| !text.is_empty()),
            })
        })
        .collect()
}

/// Every `خارجي` name declared by the given stdlib header that the current
/// build does not support.
///
/// The header is the exact prelude text the analyzer/arena was built with, so
/// the classification always matches what the program can see. An empty header
/// means "no prelude" (library/test callers) and classifies nothing.
pub fn unsupported_declarations(header: &str) -> HashSet<String> {
    extern_declarations(header)
        .into_iter()
        .filter(|decl| !builtin_registry::is_builtin(&decl.name))
        .map(|decl| decl.name)
        .collect()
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
                      خارجي دالة نص_حرر(النص: مؤشر) -> لا_شيء\n";
        let unsupported = unsupported_declarations(header);
        assert!(
            !unsupported.contains("نص_ابحث"),
            "a registered builtin must stay supported: {:?}",
            unsupported
        );
        assert!(
            unsupported.contains("نص_حرر"),
            "an unregistered declaration must be classified: {:?}",
            unsupported
        );
    }

    #[test]
    fn empty_header_classifies_nothing() {
        assert!(unsupported_declarations("").is_empty());
    }

    /// AO-EXTERN-RETURN-TYPE-UNKNOWN-01: the same reader carries the declared
    /// return-type spelling, so the arena can type a call result without a
    /// second parser. A declaration that names no return type stays `None`
    /// rather than being guessed.
    #[test]
    fn declarations_carry_the_declared_return_type() {
        let header = "خارجي دالة طول_نص(النص: نص) -> عدد\n\
                      خارجي دالة اطبع(النص: نص)\n";
        let decls = extern_declarations(header);
        assert_eq!(decls.len(), 2);
        let strlen = decls
            .iter()
            .find(|d| d.name == "طول_نص")
            .expect("the declared name is read");
        assert_eq!(
            strlen.return_type.as_deref(),
            Some("عدد"),
            "the return type must survive the read: {:?}",
            strlen
        );
        let void = decls
            .iter()
            .find(|d| d.name == "اطبع")
            .expect("the declared name is read");
        assert!(
            void.return_type.is_none(),
            "a declaration with no return type must not be guessed: {:?}",
            void
        );
    }
}
