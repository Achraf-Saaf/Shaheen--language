//! # Transfer-source predicate — one answer for every ownership door
//!
//! A transfer host (binding, assignment, struct-field value, return) may move
//! ownership out of a place only when the source expression actually names
//! that place's value. Three source shapes are value READS instead:
//!
//! * `&x` — a non-owning pointer value;
//! * `م[i]` — the backend deep-duplicates the element into the destination,
//!   so the container keeps its own element;
//! * `س.أسماء` — an array-typed field read that the backend deep-duplicates.
//!
//! Those rules used to be a separate shape test at every door: the canonical
//! AST carrier (`SemanticArena::materialize_move_facts_ast`), the arena
//! materializer, and the front end's whole-local bookkeeping. Every door now
//! asks this module, so a rule change lands in one place.
//!
//! The type-dependent half — can the backend duplicate the value? — stays
//! with the caller's type authority. `duplicates_element` and
//! `duplicates_array_field` are that authority's answers; `None` means it
//! could not resolve the type, which keeps the transfer promise (fail-closed)
//! instead of silently downgrading it to a read.

use crate::ast::Expression;

/// The shape of a source expression as far as transfer eligibility is
/// concerned. Both AST doors and the arena-node materializer can produce it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceShape {
    /// `&x`
    Reference,
    /// `م[i]`
    Index,
    /// `س.حقل`
    Field,
    /// An identifier or anything that is not one of the shapes above.
    Other,
}

/// Why a source expression reads a value instead of transferring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueReadReason {
    /// `&x` binds a non-owning pointer; ownership never transfers.
    Reference,
    /// An indexed read whose element the backend deep-duplicates.
    DuplicatedElement,
    /// An array-typed field read whose elements the backend deep-duplicates.
    DuplicatedArrayField,
}

impl ValueReadReason {
    pub fn describe_ar(self) -> &'static str {
        match self {
            ValueReadReason::Reference => "مرجع غير مالك",
            ValueReadReason::DuplicatedElement => "قراءة عنصر تُنسخ نسخًا عميقًا",
            ValueReadReason::DuplicatedArrayField => "قراءة حقل مصفوفة تُنسخ نسخًا عميقًا",
        }
    }
}

/// Supply the shape of an AST source expression.
pub fn source_shape(source: &dyn Expression) -> SourceShape {
    let any = source.as_any();
    if any.is::<crate::ast::ReferenceExpression>() {
        SourceShape::Reference
    } else if any.is::<crate::ast::IndexExpression>() {
        SourceShape::Index
    } else if any.is::<crate::ast::FieldAccess>() {
        SourceShape::Field
    } else {
        SourceShape::Other
    }
}

/// THE source-side transfer predicate.
///
/// `duplicates_element` answers "is the element of this indexed read deeply
/// duplicable?" and `duplicates_array_field` answers "is this field read an
/// array whose elements are deeply duplicable?". Callers pass `None` for the
/// question their shape does not ask (or cannot resolve); `None` keeps the
/// transfer promise.
pub fn classify_value_read_shape(
    shape: SourceShape,
    duplicates_element: Option<bool>,
    duplicates_array_field: Option<bool>,
) -> Option<ValueReadReason> {
    match shape {
        SourceShape::Reference => Some(ValueReadReason::Reference),
        SourceShape::Index if duplicates_element.unwrap_or(false) => {
            Some(ValueReadReason::DuplicatedElement)
        }
        SourceShape::Field if duplicates_array_field.unwrap_or(false) => {
            Some(ValueReadReason::DuplicatedArrayField)
        }
        SourceShape::Index | SourceShape::Field | SourceShape::Other => None,
    }
}

/// AST adapter for [`classify_value_read_shape`].
pub fn classify_value_read_source(
    source: &dyn Expression,
    duplicates_element: Option<bool>,
    duplicates_array_field: Option<bool>,
) -> Option<ValueReadReason> {
    classify_value_read_shape(
        source_shape(source),
        duplicates_element,
        duplicates_array_field,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Expression;

    fn parse_expr(source: &str) -> Box<dyn Expression> {
        let lexer = crate::lexer::Lexer::new(source);
        let mut session = crate::compiler_session::CompilerSession::default();
        let mut parser =
            crate::parser::Parser::new(lexer, &mut session, crate::source_manager::FileId::new());
        let program = parser.parse_program();
        program
            .statements
            .iter()
            .find_map(|s| {
                s.as_any()
                    .downcast_ref::<crate::ast::ExpressionStatement>()
                    .and_then(|es| es.expression.clone())
            })
            .expect("expression statement")
    }

    #[test]
    fn identifier_is_not_a_value_read() {
        let expr = parse_expr("س;");
        assert_eq!(
            classify_value_read_source(expr.as_ref(), Some(true), Some(true)),
            None
        );
    }

    #[test]
    fn reference_is_a_value_read_without_type_answers() {
        let expr = parse_expr("&س;");
        assert_eq!(
            classify_value_read_source(expr.as_ref(), None, None),
            Some(ValueReadReason::Reference)
        );
    }

    #[test]
    fn indexed_read_is_a_value_read_only_when_the_element_is_duplicable() {
        let expr = parse_expr("م[0];");
        assert_eq!(
            classify_value_read_source(expr.as_ref(), Some(true), None),
            Some(ValueReadReason::DuplicatedElement)
        );
        assert_eq!(
            classify_value_read_source(expr.as_ref(), Some(false), None),
            None
        );
        assert_eq!(classify_value_read_source(expr.as_ref(), None, None), None);
    }

    #[test]
    fn array_field_read_is_a_value_read_only_when_its_elements_are_duplicable() {
        let expr = parse_expr("س.أسماء;");
        assert_eq!(
            classify_value_read_source(expr.as_ref(), None, Some(true)),
            Some(ValueReadReason::DuplicatedArrayField)
        );
        assert_eq!(
            classify_value_read_source(expr.as_ref(), None, Some(false)),
            None
        );
        assert_eq!(classify_value_read_source(expr.as_ref(), None, None), None);
    }

    #[test]
    fn source_shape_does_not_confuse_shapes() {
        assert_eq!(
            source_shape(parse_expr("&س;").as_ref()),
            SourceShape::Reference
        );
        assert_eq!(
            source_shape(parse_expr("م[0];").as_ref()),
            SourceShape::Index
        );
        assert_eq!(
            source_shape(parse_expr("س.ص;").as_ref()),
            SourceShape::Field
        );
        assert_eq!(source_shape(parse_expr("س;").as_ref()), SourceShape::Other);
    }
}
