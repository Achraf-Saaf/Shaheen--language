// Compiler Metrics Dashboard
// Tracks engineering metrics for Shahin compiler

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CompilerMetrics {
    // Safety metrics
    pub unsafe_blocks: usize,
    pub unsafe_functions: usize,
    
    // Memory metrics
    pub arena_allocations: usize,
    pub arena_deallocations: usize,
    pub peak_arena_usage: usize,
    
    // Type system metrics
    pub typevars_remaining: usize,
    pub typevars_resolved: usize,
    pub generic_depth_max: usize,
    pub generic_depth_avg: f64,
    
    // ABI metrics
    pub abi_mismatches: usize,
    pub runtime_abi_version: String,
    pub compiler_abi_version: String,
    
    // MIR metrics
    pub mir_instructions_total: usize,
    pub mir_functions_total: usize,
    pub mir_cfg_size_max: usize,
    pub mir_cfg_size_avg: f64,
    
    // Borrow checker metrics
    pub borrow_chain_max: usize,
    pub borrow_chain_avg: f64,
    pub borrow_regions_total: usize,
    
    // Monomorphization metrics
    pub monomorphizations_total: usize,
    pub monomorphizations_unique: usize,
    
    // Compilation metrics
    pub compilation_time_ms: u64,
    pub peak_memory_mb: usize,
}

impl CompilerMetrics {
    pub fn new() -> Self {
        CompilerMetrics {
            unsafe_blocks: 0,
            unsafe_functions: 0,
            arena_allocations: 0,
            arena_deallocations: 0,
            peak_arena_usage: 0,
            typevars_remaining: 0,
            typevars_resolved: 0,
            generic_depth_max: 0,
            generic_depth_avg: 0.0,
            abi_mismatches: 0,
            runtime_abi_version: "0.0.0".to_string(),
            compiler_abi_version: "0.0.0".to_string(),
            mir_instructions_total: 0,
            mir_functions_total: 0,
            mir_cfg_size_max: 0,
            mir_cfg_size_avg: 0.0,
            borrow_chain_max: 0,
            borrow_chain_avg: 0.0,
            borrow_regions_total: 0,
            monomorphizations_total: 0,
            monomorphizations_unique: 0,
            compilation_time_ms: 0,
            peak_memory_mb: 0,
        }
    }
    
    pub fn collect_from_codebase() -> Self {
        let mut metrics = Self::new();
        
        // This would scan the codebase and collect actual metrics
        // For now, return placeholder metrics
        metrics
    }
    
    pub fn display(&self) {
        println!("=== Compiler Metrics Dashboard ===\n");
        
        println!("--- Safety Metrics ---");
        println!("Unsafe blocks: {}", self.unsafe_blocks);
        println!("Unsafe functions: {}", self.unsafe_functions);
        
        println!("\n--- Memory Metrics ---");
        println!("Arena allocations: {}", self.arena_allocations);
        println!("Arena deallocations: {}", self.arena_deallocations);
        println!("Peak arena usage: {}", self.peak_arena_usage);
        
        println!("\n--- Type System Metrics ---");
        println!("TypeVars remaining: {}", self.typevars_remaining);
        println!("TypeVars resolved: {}", self.typevars_resolved);
        println!("Generic depth (max): {}", self.generic_depth_max);
        println!("Generic depth (avg): {:.2}", self.generic_depth_avg);
        
        println!("\n--- ABI Metrics ---");
        println!("ABI mismatches: {}", self.abi_mismatches);
        println!("Runtime ABI version: {}", self.runtime_abi_version);
        println!("Compiler ABI version: {}", self.compiler_abi_version);
        
        println!("\n--- MIR Metrics ---");
        println!("MIR instructions total: {}", self.mir_instructions_total);
        println!("MIR functions total: {}", self.mir_functions_total);
        println!("CFG size (max): {}", self.mir_cfg_size_max);
        println!("CFG size (avg): {:.2}", self.mir_cfg_size_avg);
        
        println!("\n--- Borrow Checker Metrics ---");
        println!("Borrow chain (max): {}", self.borrow_chain_max);
        println!("Borrow chain (avg): {:.2}", self.borrow_chain_avg);
        println!("Borrow regions total: {}", self.borrow_regions_total);
        
        println!("\n--- Monomorphization Metrics ---");
        println!("Monomorphizations total: {}", self.monomorphizations_total);
        println!("Monomorphizations unique: {}", self.monomorphizations_unique);
        
        println!("\n--- Compilation Metrics ---");
        println!("Compilation time: {} ms", self.compilation_time_ms);
        println!("Peak memory: {} MB", self.peak_memory_mb);
    }
    
    pub fn to_markdown(&self) -> String {
        format!(
            r#"# Compiler Metrics Dashboard

## Safety Metrics
| Metric | Value |
|--------|-------|
| Unsafe blocks | {} |
| Unsafe functions | {} |

## Memory Metrics
| Metric | Value |
|--------|-------|
| Arena allocations | {} |
| Arena deallocations | {} |
| Peak arena usage | {} |

## Type System Metrics
| Metric | Value |
|--------|-------|
| TypeVars remaining | {} |
| TypeVars resolved | {} |
| Generic depth (max) | {} |
| Generic depth (avg) | {:.2} |

## ABI Metrics
| Metric | Value |
|--------|-------|
| ABI mismatches | {} |
| Runtime ABI version | {} |
| Compiler ABI version | {} |

## MIR Metrics
| Metric | Value |
|--------|-------|
| MIR instructions total | {} |
| MIR functions total | {} |
| CFG size (max) | {} |
| CFG size (avg) | {:.2} |

## Borrow Checker Metrics
| Metric | Value |
|--------|-------|
| Borrow chain (max) | {} |
| Borrow chain (avg) | {:.2} |
| Borrow regions total | {} |

## Monomorphization Metrics
| Metric | Value |
|--------|-------|
| Monomorphizations total | {} |
| Monomorphizations unique | {} |

## Compilation Metrics
| Metric | Value |
|--------|-------|
| Compilation time | {} ms |
| Peak memory | {} MB |
"#,
            self.unsafe_blocks,
            self.unsafe_functions,
            self.arena_allocations,
            self.arena_deallocations,
            self.peak_arena_usage,
            self.typevars_remaining,
            self.typevars_resolved,
            self.generic_depth_max,
            self.generic_depth_avg,
            self.abi_mismatches,
            self.runtime_abi_version,
            self.compiler_abi_version,
            self.mir_instructions_total,
            self.mir_functions_total,
            self.mir_cfg_size_max,
            self.mir_cfg_size_avg,
            self.borrow_chain_max,
            self.borrow_chain_avg,
            self.borrow_regions_total,
            self.monomorphizations_total,
            self.monomorphizations_unique,
            self.compilation_time_ms,
            self.peak_memory_mb
        )
    }
}

impl Default for CompilerMetrics {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_creation() {
        let metrics = CompilerMetrics::new();
        assert_eq!(metrics.unsafe_blocks, 0);
        assert_eq!(metrics.typevars_remaining, 0);
    }

    #[test]
    fn test_metrics_display() {
        let metrics = CompilerMetrics::new();
        metrics.display();
    }

    #[test]
    fn test_metrics_to_markdown() {
        let metrics = CompilerMetrics::new();
        let md = metrics.to_markdown();
        assert!(md.contains("Compiler Metrics Dashboard"));
        assert!(md.contains("Safety Metrics"));
    }
}
