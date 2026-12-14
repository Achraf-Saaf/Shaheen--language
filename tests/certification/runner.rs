use std::collections::HashMap;
use std::path::Path;
use std::fs;

pub struct CertificationSuite {
    pub golden_programs: Vec<GoldenProgram>,
    pub reproducers: Vec<Reproducer>,
    pub differential_tests: Vec<DifferentialTest>,
    pub abi_tests: Vec<AbiTest>,
    pub unicode_tests: Vec<UnicodeTest>,
    pub determinism_tests: Vec<DeterminismTest>,
    pub security_tests: Vec<SecurityTest>,
}

pub struct GoldenProgram {
    pub id: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub expected_ir_hash: Option<&'static str>,
}

pub struct Reproducer {
    pub id: &'static str,
    pub bug_id: &'static str,
    pub source: &'static str,
    pub must_fail: bool,
}

pub struct DifferentialTest {
    pub id: &'static str,
    pub source_a: &'static str,
    pub source_b: &'static str,
    pub must_be_equivalent: bool,
}

pub struct AbiTest {
    pub id: &'static str,
    pub source: &'static str,
    pub check: &'static str,
}

pub struct UnicodeTest {
    pub id: &'static str,
    pub source: &'static str,
    pub charset: &'static str,
}

pub struct DeterminismTest {
    pub id: &'static str,
    pub source: &'static str,
    pub runs: usize,
}

pub struct SecurityTest {
    pub id: &'static str,
    pub source: &'static str,
    pub violation: &'static str,
}

impl CertificationSuite {
    pub fn new() -> Self {
        Self {
            golden_programs: Self::load_golden_programs(),
            reproducers: Self::load_reproducers(),
            differential_tests: Self::load_differential_tests(),
            abi_tests: Self::load_abi_tests(),
            unicode_tests: Self::load_unicode_tests(),
            determinism_tests: Self::load_determinism_tests(),
            security_tests: Self::load_security_tests(),
        }
    }

    pub fn total_count(&self) -> usize {
        self.golden_programs.len()
            + self.reproducers.len()
            + self.differential_tests.len()
            + self.abi_tests.len()
            + self.unicode_tests.len()
            + self.determinism_tests.len()
            + self.security_tests.len()
    }

    pub fn summary(&self) -> String {
        format!(
            "Certification Suite Summary:\n\
             - Golden Programs: {}\n\
             - Reproducers: {}\n\
             - Differential Tests: {}\n\
             - ABI Tests: {}\n\
             - Unicode Tests: {}\n\
             - Determinism Tests: {}\n\
             - Security Tests: {}\n\
             - TOTAL: {}",
            self.golden_programs.len(),
            self.reproducers.len(),
            self.differential_tests.len(),
            self.abi_tests.len(),
            self.unicode_tests.len(),
            self.determinism_tests.len(),
            self.security_tests.len(),
            self.total_count()
        )
    }
}
