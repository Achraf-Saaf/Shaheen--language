// ═══════════════════════════════════════════════════════════════════════
// Shahin Self-Host Infrastructure
// Framework for compiling the compiler itself in Shahin
// ═══════════════════════════════════════════════════════════════════════

use std::path::PathBuf;
use std::process::Command;

// ═══════════════════════════════════════════════════════════════════════
// Self-Host Configuration
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct SelfHostConfig {
    pub shahin_source_dir: PathBuf,
    pub bootstrap_dir: PathBuf,
    pub stage1_compiler: PathBuf,
    pub stage2_compiler: PathBuf,
    pub stage3_compiler: PathBuf,
}

impl SelfHostConfig {
    pub fn new(source_dir: PathBuf) -> Self {
        let bootstrap_dir = source_dir.join("bootstrap");
        let stage1_compiler = bootstrap_dir.join("stage1").join("shahin");
        let stage2_compiler = bootstrap_dir.join("stage2").join("shahin");
        let stage3_compiler = bootstrap_dir.join("stage3").join("shahin");

        Self {
            shahin_source_dir: source_dir,
            bootstrap_dir,
            stage1_compiler,
            stage2_compiler,
            stage3_compiler,
        }
    }

    pub fn setup_directories(&self) -> Result<(), std::io::Error> {
        std::fs::create_dir_all(&self.bootstrap_dir)?;
        std::fs::create_dir_all(self.bootstrap_dir.join("stage1"))?;
        std::fs::create_dir_all(self.bootstrap_dir.join("stage2"))?;
        std::fs::create_dir_all(self.bootstrap_dir.join("stage3"))?;
        Ok(())
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Bootstrap Stage
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootstrapStage {
    Stage0, // Host compiler (Rust)
    Stage1, // First self-compiled compiler
    Stage2, // Second self-compiled compiler
    Stage3, // Third self-compiled compiler (for verification)
}

impl BootstrapStage {
    pub fn next(&self) -> Option<Self> {
        match self {
            BootstrapStage::Stage0 => Some(BootstrapStage::Stage1),
            BootstrapStage::Stage1 => Some(BootstrapStage::Stage2),
            BootstrapStage::Stage2 => Some(BootstrapStage::Stage3),
            BootstrapStage::Stage3 => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            BootstrapStage::Stage0 => "stage0",
            BootstrapStage::Stage1 => "stage1",
            BootstrapStage::Stage2 => "stage2",
            BootstrapStage::Stage3 => "stage3",
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Bootstrap Result
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct BootstrapResult {
    pub stage: BootstrapStage,
    pub compiler_path: PathBuf,
    pub success: bool,
    pub duration_ms: u64,
    pub output_size: usize,
    pub mir_hash: Option<String>,
    pub llvm_ir_hash: Option<String>,
    pub binary_hash: Option<String>,
}

impl BootstrapResult {
    pub fn new(
        stage: BootstrapStage,
        compiler_path: PathBuf,
        success: bool,
        duration_ms: u64,
        output_size: usize,
    ) -> Self {
        Self {
            stage,
            compiler_path,
            success,
            duration_ms,
            output_size,
            mir_hash: None,
            llvm_ir_hash: None,
            binary_hash: None,
        }
    }

    pub fn with_hashes(
        mut self,
        mir_hash: Option<String>,
        llvm_ir_hash: Option<String>,
        binary_hash: Option<String>,
    ) -> Self {
        self.mir_hash = mir_hash;
        self.llvm_ir_hash = llvm_ir_hash;
        self.binary_hash = binary_hash;
        self
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Self-Host Compiler
// ═══════════════════════════════════════════════════════════════════════

pub struct SelfHostCompiler {
    config: SelfHostConfig,
}

impl SelfHostCompiler {
    pub fn new(config: SelfHostConfig) -> Self {
        Self { config }
    }

    pub fn bootstrap_stage0_to_stage1(&self) -> Result<BootstrapResult, BootstrapError> {
        // Stage0: Use Rust compiler to build Shahin
        // Stage1: Use Stage0 compiler to compile Shahin source in Shahin (if available)
        // For now, we just build with Rust

        let start = std::time::Instant::now();

        let output = Command::new("cargo")
            .args(["build", "--release"])
            .current_dir(&self.config.shahin_source_dir)
            .output()?;

        let duration_ms = start.elapsed().as_millis() as u64;
        let success = output.status.success();

        let compiler_path = self
            .config
            .shahin_source_dir
            .join("target")
            .join("release")
            .join("shahin.exe");
        let output_size = std::fs::metadata(&compiler_path)
            .map(|m| m.len() as usize)
            .unwrap_or(0);

        let result = BootstrapResult::new(
            BootstrapStage::Stage1,
            compiler_path,
            success,
            duration_ms,
            output_size,
        );

        if !success {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BootstrapError::CompilationFailed(stderr.to_string()));
        }

        Ok(result)
    }

    pub fn bootstrap_stage1_to_stage2(&self) -> Result<BootstrapResult, BootstrapError> {
        // Stage1 compiler compiles Shahin source
        // This requires Shahin to be written in Shahin (not yet implemented)

        Err(BootstrapError::NotImplemented(
            "Stage1->Stage2 bootstrap requires Shahin to be written in Shahin".to_string(),
        ))
    }

    pub fn bootstrap_stage2_to_stage3(&self) -> Result<BootstrapResult, BootstrapError> {
        // Stage2 compiler compiles Shahin source
        // Stage3 is used for verification

        Err(BootstrapError::NotImplemented(
            "Stage2->Stage3 bootstrap requires Stage2 compiler".to_string(),
        ))
    }

    pub fn full_bootstrap(&self) -> Result<Vec<BootstrapResult>, BootstrapError> {
        let mut results = Vec::new();

        // Stage0 -> Stage1
        let stage1_result = self.bootstrap_stage0_to_stage1()?;
        results.push(stage1_result);

        // Stage1 -> Stage2 (not yet implemented)
        // let stage2_result = self.bootstrap_stage1_to_stage2()?;
        // results.push(stage2_result);

        // Stage2 -> Stage3 (not yet implemented)
        // let stage3_result = self.bootstrap_stage2_to_stage3()?;
        // results.push(stage3_result);

        Ok(results)
    }

    pub fn verify_bootstrap(&self, results: &[BootstrapResult]) -> BootstrapVerification {
        let mut verification = BootstrapVerification::new();

        for result in results {
            verification.add_stage_result(result.clone());
        }

        // Verify that stage2 and stage3 produce identical outputs
        // This requires both stages to be implemented
        if results.len() >= 3 {
            let stage2 = &results[1];
            let stage3 = &results[2];

            if stage2.binary_hash == stage3.binary_hash {
                verification.passed = true;
                verification.message =
                    "Bootstrap verification passed: Stage2 and Stage3 produce identical binaries"
                        .to_string();
            } else {
                verification.passed = false;
                verification.message =
                    "Bootstrap verification failed: Stage2 and Stage3 produce different binaries"
                        .to_string();
            }
        } else {
            verification.message =
                "Bootstrap verification incomplete: need at least 3 stages".to_string();
        }

        verification
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Bootstrap Verification
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
pub struct BootstrapVerification {
    pub passed: bool,
    pub message: String,
    pub stage_results: Vec<BootstrapResult>,
}

impl BootstrapVerification {
    pub fn new() -> Self {
        Self {
            passed: false,
            message: "Not verified".to_string(),
            stage_results: Vec::new(),
        }
    }

    pub fn add_stage_result(&mut self, result: BootstrapResult) {
        self.stage_results.push(result);
    }

    pub fn print_report(&self) {
        println!("═══════════════════════════════════════════════════════════");
        println!("                    Bootstrap Verification");
        println!("═══════════════════════════════════════════════════════════");
        println!();
        println!(
            "  Status: {}",
            if self.passed {
                "✅ PASSED"
            } else {
                "❌ FAILED"
            }
        );
        println!();
        println!("  Message: {}", self.message);
        println!();
        println!("  Stages:");
        for result in &self.stage_results {
            println!(
                "    {}: {} ({} ms, {} bytes)",
                result.stage.as_str(),
                if result.success { "✅" } else { "❌" },
                result.duration_ms,
                result.output_size
            );
        }
        println!("═══════════════════════════════════════════════════════════");
    }
}

impl Default for BootstrapVerification {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Errors
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug)]
pub enum BootstrapError {
    CompilationFailed(String),
    IoError(std::io::Error),
    NotImplemented(String),
    VerificationFailed(String),
}

impl From<std::io::Error> for BootstrapError {
    fn from(e: std::io::Error) -> Self {
        BootstrapError::IoError(e)
    }
}

impl std::fmt::Display for BootstrapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BootstrapError::CompilationFailed(msg) => {
                write!(f, "Compilation failed: {}", msg)
            }
            BootstrapError::IoError(e) => {
                write!(f, "IO error: {}", e)
            }
            BootstrapError::NotImplemented(msg) => {
                write!(f, "Not implemented: {}", msg)
            }
            BootstrapError::VerificationFailed(msg) => {
                write!(f, "Verification failed: {}", msg)
            }
        }
    }
}

impl std::error::Error for BootstrapError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BootstrapError::IoError(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bootstrap_stage() {
        let stage = BootstrapStage::Stage0;
        assert_eq!(stage.next(), Some(BootstrapStage::Stage1));
        assert_eq!(stage.as_str(), "stage0");
    }

    #[test]
    fn test_self_host_config() {
        let config = SelfHostConfig::new(PathBuf::from("."));
        assert_eq!(config.bootstrap_dir, PathBuf::from("./bootstrap"));
    }

    #[test]
    fn test_bootstrap_result() {
        let result = BootstrapResult::new(
            BootstrapStage::Stage1,
            PathBuf::from("shahin"),
            true,
            1000,
            1024,
        );
        assert_eq!(result.stage, BootstrapStage::Stage1);
        assert!(result.success);
    }

    #[test]
    fn test_bootstrap_verification() {
        let verification = BootstrapVerification::new();
        assert!(!verification.passed);
        assert_eq!(verification.stage_results.len(), 0);
    }
}
