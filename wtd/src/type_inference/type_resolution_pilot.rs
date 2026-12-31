// ═══════════════════════════════════════════════════════════════════════
// E1.3 — Type Resolution Pilot (Incremental Authority).
//
// Runs both legacy (SemanticArena) and new Type Engine side-by-side.
// Classifies results per-fact and produces a ClassificationReport.
//
// The pilot does NOT switch authority. It:
//   1. Runs both engines
//   2. Classifies every fact as MATCH/LEGACY_ONLY/ENGINE_ONLY/
//      SEMANTIC_EQUIVALENT/REAL_DIVERGENCE
//   3. Exposes `promotion_safe()` — true only when zero REAL_DIVERGENCE
//   4. Gates E1.3: if any REAL_DIVERGENCE exists, pilot FAILS
//
// Authority switching is E1.4 scope. E1.3 proves the engines agree
// before we dare to promote.
// ═══════════════════════════════════════════════════════════════════════

use crate::ast_arena::Node;
use crate::intern::{Arena, InternPool, NodeId, SpanTable};
use crate::semantic_arena::SemanticArena;
use crate::shadow_mode::{run_shadow, extract_old_facts};
use crate::type_inference::pipeline_bridge::{
    CanonicalFact, ClassificationReport, classify_all, FactClassification,
};

/// Result of the Type Resolution Pilot dual execution.
#[derive(Debug, Clone)]
pub struct PilotResult {
    /// Per-fact classification report.
    pub classification: ClassificationReport,
    /// Canonical facts from the legacy engine.
    pub legacy_facts: Vec<CanonicalFact>,
    /// Canonical facts from the new engine.
    pub engine_facts: Vec<CanonicalFact>,
    /// Whether the pilot passed (zero REAL_DIVERGENCE).
    pub passed: bool,
}

/// Run the Type Resolution Pilot on a parsed program.
///
/// Executes both engines, classifies all facts, and returns a PilotResult.
/// The pilot does NOT change any compilation behavior — it only observes
/// and classifies.
pub fn run_pilot(
    arena: &Arena<Node>,
    root: NodeId,
    pool: &InternPool,
    sema: &SemanticArena,
    trait_registry: &crate::type_inference::trait_registry::TraitRegistry,
) -> PilotResult {
    // Run shadow (new engine)
    let mut registry = trait_registry.clone();
    let shadow = run_shadow(arena, root, pool, &mut registry);

    // Extract legacy facts
    let legacy_facts = extract_old_facts(sema, trait_registry);

    // Classify all facts
    let classification = classify_all(&legacy_facts, &shadow.new_facts);
    let passed = classification.promotion_safe();

    PilotResult {
        classification,
        legacy_facts,
        engine_facts: shadow.new_facts,
        passed,
    }
}

/// Convenience: run the pilot from source code.
/// Used by gate tests.
pub fn run_pilot_from_source(source: &str) -> PilotResult {
    use crate::convert::convert_program;
    use crate::lexer::Lexer;
    use crate::normalizer::normalize_program;
    use crate::parser::Parser;
    use crate::compiler_session::CompilerSession;
    use crate::source_manager::FileId;
    use crate::shadow_mode::run_shadow;
    use crate::type_inference::trait_registry::build_std_trait_registry;

    let source = source.to_owned();
    crate::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        // Run new engine (shadow)
        let mut registry = build_std_trait_registry();
        let shadow = run_shadow(&arena, root, &pool, &mut registry);

        // Run legacy engine
        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        // Extract legacy facts
        let legacy_facts = extract_old_facts(&sema, &registry);

        // Classify
        let classification = classify_all(&legacy_facts, &shadow.new_facts);
        let passed = classification.promotion_safe();

        PilotResult {
            classification,
            legacy_facts,
            engine_facts: shadow.new_facts,
            passed,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pilot_clean_program_runs() {
        let result = run_pilot_from_source("دالة foo() { }");
        assert!(result.passed, "pilot must pass for clean program");
    }

    #[test]
    fn test_pilot_returns_classification() {
        let result = run_pilot_from_source("دالة foo() { متغير س = 5; }");
        assert!(result.classification.total() > 0, "must classify at least one fact");
    }
}
