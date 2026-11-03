// ═══════════════════════════════════════════════════════════════════════
// Shahin Compiler Session - Unified Compilation Context
// ═══════════════════════════════════════════════════════════════════════

use crate::diagnostic_collector::DiagnosticCollector;
use crate::error_recovery::RecoveryManager;
use crate::intern::InternPool;
use std::collections::HashMap;
use std::path::PathBuf;

/// Compilation target platform
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    X86_64Windows,
    X86_64Linux,
    X86_64MacOS,
    AArch64Linux,
    AArch64MacOS,
}

impl Target {
    pub fn default() -> Self {
        #[cfg(target_os = "windows")]
        return Target::X86_64Windows;
        #[cfg(target_os = "linux")]
        return Target::X86_64Linux;
        #[cfg(target_os = "macos")]
        return Target::X86_64MacOS;
    }

    pub fn triple(&self) -> &'static str {
        match self {
            Target::X86_64Windows => "x86_64-pc-windows-msvc",
            Target::X86_64Linux => "x86_64-unknown-linux-gnu",
            Target::X86_64MacOS => "x86_64-apple-darwin",
            Target::AArch64Linux => "aarch64-unknown-linux-gnu",
            Target::AArch64MacOS => "aarch64-apple-darwin",
        }
    }
}

/// Compiler configuration
#[derive(Clone, Debug)]
pub struct CompilerConfig {
    pub optimization_level: OptLevel,
    pub debug_info: bool,
    pub target: Target,
    pub enable_lints: bool,
    pub allow_warnings: bool,
    pub error_recovery: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptLevel {
    O0, // No optimization
    O1, // Basic optimization
    O2, // Standard optimization
    O3, // Aggressive optimization,
    Os, // Optimize for size
}

impl Default for CompilerConfig {
    fn default() -> Self {
        Self {
            optimization_level: OptLevel::O0,
            debug_info: true,
            target: Target::default(),
            enable_lints: true,
            allow_warnings: false,
            error_recovery: true,
        }
    }
}

/// Source file management
pub struct SourceManager {
    files: HashMap<usize, SourceFile>,
    next_file_id: usize,
}

#[derive(Clone, Debug)]
pub struct SourceFile {
    pub id: usize,
    pub path: PathBuf,
    pub content: String,
    pub line_starts: Vec<usize>,
}

impl SourceManager {
    pub fn new() -> Self {
        Self {
            files: HashMap::new(),
            next_file_id: 0,
        }
    }

    pub fn add_file(&mut self, path: PathBuf, content: String) -> usize {
        let id = self.next_file_id;
        self.next_file_id += 1;

        let line_starts = Self::compute_line_starts(&content);

        let file = SourceFile {
            id,
            path,
            content,
            line_starts,
        };

        self.files.insert(id, file);
        id
    }

    pub fn get_file(&self, id: usize) -> Option<&SourceFile> {
        self.files.get(&id)
    }

    pub fn get_file_content(&self, id: usize) -> Option<&str> {
        self.files.get(&id).map(|f| f.content.as_str())
    }

    fn compute_line_starts(content: &str) -> Vec<usize> {
        let mut line_starts = vec![0];
        for (i, c) in content.char_indices() {
            if c == '\n' {
                line_starts.push(i + 1);
            }
        }
        line_starts
    }

    pub fn line_col_to_byte_offset(
        &self,
        file_id: usize,
        line: usize,
        col: usize,
    ) -> Option<usize> {
        let file = self.files.get(&file_id)?;
        let line_start = file.line_starts.get(line)?;
        let byte_offset = line_start + col;
        if byte_offset < file.content.len() {
            Some(byte_offset)
        } else {
            None
        }
    }

    pub fn byte_offset_to_line_col(
        &self,
        file_id: usize,
        byte_offset: usize,
    ) -> Option<(usize, usize)> {
        let file = self.files.get(&file_id)?;
        let line_idx = file
            .line_starts
            .partition_point(|&start| start <= byte_offset)
            .saturating_sub(1);
        let line_start = file.line_starts.get(line_idx)?;
        let col = byte_offset - line_start;
        Some((line_idx, col))
    }

    pub fn get_line(&self, file_id: usize, line: usize) -> Option<&str> {
        let file = self.files.get(&file_id)?;
        let line_start = file.line_starts.get(line)?;
        let line_end = file
            .line_starts
            .get(line + 1)
            .copied()
            .unwrap_or(file.content.len());
        Some(&file.content[*line_start..line_end])
    }
}

/// Unified Compiler Session
pub struct CompilerSession {
    /// Source file management
    pub source_manager: SourceManager,
    /// Diagnostic collection
    pub diagnostics: DiagnosticCollector,
    /// String interning
    pub interner: InternPool,
    /// Symbol table (for semantic analysis)
    pub symbol_table: HashMap<String, usize>,
    /// Compiler configuration
    pub config: CompilerConfig,
    /// Compilation target
    pub target: Target,
    /// Arena for allocations (optional, for future use)
    pub arena: Option<()>,
    /// Error recovery manager
    pub recovery: RecoveryManager,
}

impl CompilerSession {
    pub fn new(config: CompilerConfig) -> Self {
        Self {
            source_manager: SourceManager::new(),
            diagnostics: DiagnosticCollector::new(),
            interner: InternPool::new(),
            symbol_table: HashMap::new(),
            target: config.target,
            config,
            arena: None,
            recovery: RecoveryManager::new(),
        }
    }

    pub fn default() -> Self {
        Self::new(CompilerConfig::default())
    }

    /// Add a source file to the session
    pub fn add_source_file(&mut self, path: PathBuf, content: String) -> usize {
        let file_id = self.source_manager.add_file(path.clone(), content.clone());
        self.diagnostics
            .register_file(content, path.to_string_lossy().to_string());
        file_id
    }

    /// Check if compilation should continue (no errors or error recovery enabled)
    pub fn should_continue(&self) -> bool {
        !self.diagnostics.has_errors() || self.config.error_recovery
    }

    /// Get the number of errors
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .diagnostics()
            .iter()
            .filter(|d| d.severity == crate::diagnostic::Severity::Error)
            .count()
    }

    /// Get the number of warnings
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .diagnostics()
            .iter()
            .filter(|d| d.severity == crate::diagnostic::Severity::Warning)
            .count()
    }

    /// Reset the session for a new compilation
    pub fn reset(&mut self) {
        self.diagnostics = DiagnosticCollector::new();
        self.symbol_table.clear();
    }

    /// Check if there are any error diagnostics
    pub fn has_errors(&self) -> bool {
        self.diagnostics.has_errors()
    }
}

impl Default for CompilerSession {
    fn default() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_source_manager_add_file() {
        let mut sm = SourceManager::new();
        let path = PathBuf::from("test.sh");
        let content = "line1\nline2\nline3".to_string();
        let id = sm.add_file(path.clone(), content);

        assert_eq!(id, 0);
        let file = sm.get_file(id).unwrap();
        assert_eq!(file.path, path);
        assert_eq!(file.content, "line1\nline2\nline3");
    }

    #[test]
    fn test_source_manager_line_col_to_byte_offset() {
        let mut sm = SourceManager::new();
        let content = "line1\nline2\nline3".to_string();
        let id = sm.add_file(PathBuf::from("test.sh"), content);

        // Line 0, col 0 -> byte offset 0
        assert_eq!(sm.line_col_to_byte_offset(id, 0, 0), Some(0));
        // Line 1, col 0 -> byte offset 6 (after "line1\n")
        assert_eq!(sm.line_col_to_byte_offset(id, 1, 0), Some(6));
    }

    #[test]
    fn test_compiler_session_creation() {
        let session = CompilerSession::default();
        assert!(!session.diagnostics.has_errors());
        assert_eq!(session.error_count(), 0);
        assert_eq!(session.warning_count(), 0);
    }

    #[test]
    fn test_compiler_session_add_source() {
        let mut session = CompilerSession::default();
        let path = PathBuf::from("test.sh");
        let content = "var x = 42".to_string();
        session.add_source_file(path, content);

        assert_eq!(session.source_manager.files.len(), 1);
    }

    #[test]
    fn test_target_triple() {
        assert_eq!(Target::X86_64Windows.triple(), "x86_64-pc-windows-msvc");
        assert_eq!(Target::X86_64Linux.triple(), "x86_64-unknown-linux-gnu");
        assert_eq!(Target::X86_64MacOS.triple(), "x86_64-apple-darwin");
    }
}
