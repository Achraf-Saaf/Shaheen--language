use digest::Digest;
use md5::Md5;
use std::collections::HashMap;

use crate::ast::Program;
use crate::metrics::CompilerMetrics;
use crate::pass_manager::{DebugFlags, PassContext, PassManager};
use crate::semantic_arena::SemanticArena;

#[derive(Clone)]
pub struct DeterminismReport {
    pub input_hash: String,
    pub ast_hash: String,
    pub normalized_ast_hash: String,
    pub semantic_hash: String,
    pub mir_hash: String,
    pub mir_opt_hash: String,
    pub llvm_ir_hash: String,
    pub llvm_ir_error: Option<String>,
}

pub fn hash_bytes(data: &[u8]) -> String {
    format!("{:x}", Md5::digest(data))
}

pub fn hash_str(s: &str) -> String {
    hash_bytes(s.as_bytes())
}

pub fn hash_map_sorted<K: Ord + std::fmt::Debug, V: std::fmt::Debug>(
    map: &HashMap<K, V>,
) -> String {
    let mut pairs: Vec<(&K, &V)> = map.iter().collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    hash_str(&format!("{:?}", pairs))
}

pub fn canonicalize_mir_names(mir_functions: &mut [crate::mir::MirFunction]) {
    for func in mir_functions.iter_mut() {
        for (i, local) in func.locals.iter_mut().enumerate() {
            local.name = Some(format!("v{}", i));
        }
    }
}

pub fn run_determinism_pipeline(source: &str) -> DeterminismReport {
    let input_hash = hash_str(source);

    let l = crate::lexer::Lexer::new(source);
    let mut session = crate::compiler_session::CompilerSession::default();
    let mut parser =
        crate::parser::Parser::new(l, &mut session, crate::source_manager::FileId::new());
    let program = parser.parse_program();
    let ast_json = crate::serializer::program_to_json(&program);
    let ast_hash = hash_str(&ast_json);

    let normalized_program = crate::normalizer::normalize_program(&program);
    let norm_json = crate::serializer::program_to_json(&normalized_program);
    let normalized_ast_hash = hash_str(&norm_json);

    let mut analyzer = crate::semantic::SemanticAnalyzer::new();
    analyzer.analyze(&normalized_program);
    let semantic_hash = hash_str(&format!(
        "structs={};enums={}",
        hash_map_sorted(&analyzer.get_structs_snapshot()),
        hash_map_sorted(&analyzer.get_enums_snapshot()),
    ));

    let all_programs: Vec<&Program> = vec![&normalized_program];
    let mut semantic = SemanticArena::new();
    let (mut mir_functions, _) = crate::ast_to_mir::generate_mir_from_program(
        &all_programs[..],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut semantic,
    );

    canonicalize_mir_names(&mut mir_functions);
    let mir_hash = hash_str(&format!("{:?}", mir_functions));

    let mir_opt_hash = {
        let mut pass_mgr = PassManager::new(mir_functions.len());
        pass_mgr.register_default_pipelines();
        let mut diagnostics: Vec<String> = Vec::new();
        let mut metrics = CompilerMetrics::default();
        let debug_flags = DebugFlags::default();
        let mut pm_ctx = PassContext::new(
            &mut mir_functions,
            &mut metrics,
            &mut diagnostics,
            &debug_flags,
        );
        pm_ctx.pipeline_stage = "mir-pipeline".to_string();
        pass_mgr.run_pass("canonicalize", &mut pm_ctx);
        pass_mgr.run_pass("constant-fold", &mut pm_ctx);
        pass_mgr.run_pass("dce", &mut pm_ctx);
        pass_mgr.run_pass("copy-propagation", &mut pm_ctx);
        pass_mgr.run_pass("gvn", &mut pm_ctx);
        pass_mgr.run_pass("licm", &mut pm_ctx);
        let mut opt_funcs = pm_ctx.mir_functions.clone();
        canonicalize_mir_names(&mut opt_funcs);
        hash_str(&format!("{:?}", opt_funcs))
    };

    // The backend resolves MIR `TypeId`s through this arena, so it must be the
    // one that produced them (`semantic`, above). A fresh arena would resolve
    // the same `TypeId` against a different table and fabricate a type.
    let (llvm_ir_hash, llvm_ir_error) = match crate::mir_to_ir::generate_ir_from_mir(
        &mir_functions,
        "determinism_test",
        &mut semantic,
        &analyzer.get_instantiated_struct_types_snapshot(),
        &analyzer.get_function_return_types_snapshot(),
    ) {
        Ok(ir) => (hash_str(&ir), None),
        Err(e) => (String::new(), Some(e)),
    };

    DeterminismReport {
        input_hash,
        ast_hash,
        normalized_ast_hash,
        semantic_hash,
        mir_hash,
        mir_opt_hash,
        llvm_ir_hash,
        llvm_ir_error,
    }
}

pub fn assert_reports_equal(a: &DeterminismReport, b: &DeterminismReport) {
    assert_eq!(a.input_hash, b.input_hash, "input_hash differs");
    assert_eq!(a.ast_hash, b.ast_hash, "ast_hash differs");
    assert_eq!(
        a.normalized_ast_hash, b.normalized_ast_hash,
        "normalized_ast_hash differs"
    );
    assert_eq!(a.semantic_hash, b.semantic_hash, "semantic_hash differs");
    assert_eq!(a.mir_hash, b.mir_hash, "mir_hash differs");
    assert_eq!(a.mir_opt_hash, b.mir_opt_hash, "mir_opt_hash differs");
    assert!(
        a.llvm_ir_error.is_none(),
        "backend IR generation failed: {:?}",
        a.llvm_ir_error
    );
    assert!(
        b.llvm_ir_error.is_none(),
        "backend IR generation failed: {:?}",
        b.llvm_ir_error
    );
    assert_eq!(a.llvm_ir_hash, b.llvm_ir_hash, "llvm_ir_hash differs");
    assert_eq!(a.llvm_ir_error, b.llvm_ir_error, "llvm_ir_error differs");
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_PROGRAM: &str = r#"
        دالة مضاعف(س: عدد) -> عدد {
            رجع س * 2
        }

        دالة رئيسي() {
            ع ن = مضاعف(21)
            ع م = 0
            بينما م < ن {
                م = م + 1
            }
            إذا م == 42 {
                اطبع("تمام")
            }
        }
    "#;

    #[test]
    fn test_determinism_identical_runs() {
        let runs: usize = std::env::var("DETERMINISM_ITERATIONS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);

        let first = run_determinism_pipeline(TEST_PROGRAM);
        for _i in 1..runs {
            let next = run_determinism_pipeline(TEST_PROGRAM);
            assert_reports_equal(&first, &next);
        }
    }

    #[test]
    fn test_determinism_small_program() {
        let source = r#"دالة رئيسي() { اطبع("سلام") }"#;
        let runs = 10;
        let first = run_determinism_pipeline(source);
        for _ in 1..runs {
            let next = run_determinism_pipeline(source);
            assert_reports_equal(&first, &next);
        }
    }

    #[test]
    fn test_determinism_math_program() {
        let source = r#"
            دالة رئيسي() {
                ع أ = 10
                ع ب = 20
                ع ج = (أ + ب) * (ب - أ) / 2
                اطبع(ج)
            }
        "#;
        let runs = 10;
        let first = run_determinism_pipeline(source);
        for _ in 1..runs {
            let next = run_determinism_pipeline(source);
            assert_reports_equal(&first, &next);
        }
    }

    #[test]
    fn test_stress_determinism() {
        let runs: usize = std::env::var("DETERMINISM_STRESS_ITERATIONS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1000);

        let source = r#"دالة رئيسي() { اطبع("سلام") }"#;
        let first = run_determinism_pipeline(source);
        for _ in 1..runs {
            let next = run_determinism_pipeline(source);
            assert_reports_equal(&first, &next);
        }
    }
}
