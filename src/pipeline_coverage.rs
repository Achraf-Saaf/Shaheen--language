//! Pipeline Coverage Tracking
//!
//! Tracks which compiler pipeline stages are exercised by tests.
//! Each stage represents a phase in the compilation pipeline.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipelineStage {
    Lexer,
    Parser,
    Normalizer,
    SemanticAnalysis,
    NameResolution,
    TypeChecking,
    BorrowChecking,
    OwnershipChecking,
    MIRGeneration,
    MIROptimization,
    LLVMIRGeneration,
    CodeGeneration,
    Runtime,
}

impl PipelineStage {
    pub fn name(&self) -> &'static str {
        match self {
            PipelineStage::Lexer => "Lexer",
            PipelineStage::Parser => "Parser",
            PipelineStage::Normalizer => "Normalizer",
            PipelineStage::SemanticAnalysis => "Semantic Analysis",
            PipelineStage::NameResolution => "Name Resolution",
            PipelineStage::TypeChecking => "Type Checking",
            PipelineStage::BorrowChecking => "Borrow Checking",
            PipelineStage::OwnershipChecking => "Ownership Checking",
            PipelineStage::MIRGeneration => "MIR Generation",
            PipelineStage::MIROptimization => "MIR Optimization",
            PipelineStage::LLVMIRGeneration => "LLVM IR Generation",
            PipelineStage::CodeGeneration => "Code Generation",
            PipelineStage::Runtime => "Runtime",
        }
    }

    pub fn all() -> &'static [PipelineStage] {
        &[
            PipelineStage::Lexer,
            PipelineStage::Parser,
            PipelineStage::Normalizer,
            PipelineStage::SemanticAnalysis,
            PipelineStage::NameResolution,
            PipelineStage::TypeChecking,
            PipelineStage::BorrowChecking,
            PipelineStage::OwnershipChecking,
            PipelineStage::MIRGeneration,
            PipelineStage::MIROptimization,
            PipelineStage::LLVMIRGeneration,
            PipelineStage::CodeGeneration,
            PipelineStage::Runtime,
        ]
    }
}

#[derive(Debug, Clone, Default)]
pub struct PipelineCoverageTracker {
    covered_stages: HashSet<PipelineStage>,
}

impl PipelineCoverageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, stage: PipelineStage) {
        self.covered_stages.insert(stage);
    }

    pub fn record_multiple(&mut self, stages: &[PipelineStage]) {
        for stage in stages {
            self.covered_stages.insert(*stage);
        }
    }

    pub fn report(&self) -> (usize, usize, f64) {
        let total = PipelineStage::all().len();
        let covered = self.covered_stages.len();
        let percentage = if total > 0 {
            (covered as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        (covered, total, percentage)
    }

    pub fn missing(&self) -> Vec<PipelineStage> {
        PipelineStage::all()
            .iter()
            .filter(|stage| !self.covered_stages.contains(stage))
            .copied()
            .collect()
    }

    pub fn print_report(&self) {
        let (covered, total, percentage) = self.report();
        println!("=== Pipeline Coverage ===\n");
        println!(
            "Stages Covered: {} / {} ({:.1}%)",
            covered, total, percentage
        );

        println!("\n--- Covered Stages ---");
        for stage in PipelineStage::all() {
            let status = if self.covered_stages.contains(stage) {
                "✅"
            } else {
                "❌"
            };
            println!("  {} {}", status, stage.name());
        }

        let missing = self.missing();
        if !missing.is_empty() {
            println!("\n--- Missing Stages ---");
            for stage in &missing {
                println!("  ❌ {}", stage.name());
            }
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_tracking() {
        let mut tracker = PipelineCoverageTracker::new();
        tracker.record(PipelineStage::Lexer);
        tracker.record(PipelineStage::Parser);

        let (covered, total, percentage) = tracker.report();
        assert_eq!(covered, 2);
        assert_eq!(total, 13);
        assert!((percentage - 15.38).abs() < 0.01);
    }

    #[test]
    fn test_missing_stages() {
        let mut tracker = PipelineCoverageTracker::new();
        tracker.record(PipelineStage::Lexer);

        let missing = tracker.missing();
        assert_eq!(missing.len(), 12);
        assert!(!missing.contains(&PipelineStage::Lexer));
    }
}
