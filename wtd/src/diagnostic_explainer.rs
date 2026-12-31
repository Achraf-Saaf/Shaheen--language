// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Error Explainer
// Reads and displays error explanations from docs/errors/
// ═══════════════════════════════════════════════════════════════════════

use std::fs;
use std::path::Path;

// ═══════════════════════════════════════════════════════════════════════
// Error Explainer
// ═══════════════════════════════════════════════════════════════════════

pub struct ErrorExplainer {
    docs_path: String,
}

impl ErrorExplainer {
    pub fn new() -> Self {
        Self {
            docs_path: "docs/errors".to_string(),
        }
    }

    pub fn with_docs_path(path: impl Into<String>) -> Self {
        Self {
            docs_path: path.into(),
        }
    }

    /// Explain an error code by reading its markdown file
    pub fn explain(&self, error_code: &str) -> Result<String, ExplainError> {
        let filename = format!("{}.md", error_code.to_uppercase());
        let filepath = Path::new(&self.docs_path).join(&filename);

        if !filepath.exists() {
            return Err(ExplainError::FileNotFound(error_code.to_string()));
        }

        let content = fs::read_to_string(&filepath)
            .map_err(|e| ExplainError::ReadError(filepath.to_string_lossy().to_string(), e))?;

        Ok(content)
    }

    /// Check if an error code has an explanation
    pub fn has_explanation(&self, error_code: &str) -> bool {
        let filename = format!("{}.md", error_code.to_uppercase());
        let filepath = Path::new(&self.docs_path).join(&filename);
        filepath.exists()
    }

    /// List all available error codes with explanations
    pub fn list_available(&self) -> Result<Vec<String>, ExplainError> {
        let docs_path = Path::new(&self.docs_path);

        if !docs_path.exists() {
            return Err(ExplainError::DocsPathNotFound(self.docs_path.clone()));
        }

        let mut error_codes = Vec::new();

        let entries = fs::read_dir(docs_path)
            .map_err(|e| ExplainError::ReadError(docs_path.to_string_lossy().to_string(), e))?;

        for entry in entries {
            let entry = entry
                .map_err(|e| ExplainError::ReadError(docs_path.to_string_lossy().to_string(), e))?;
            let path = entry.path();

            if path.extension().map_or(false, |ext| ext == "md") {
                if let Some(stem) = path.file_stem() {
                    if let Some(code) = stem.to_str() {
                        if code != "README" {
                            error_codes.push(code.to_uppercase());
                        }
                    }
                }
            }
        }

        error_codes.sort();
        Ok(error_codes)
    }

    /// Get a summary of an error (first paragraph)
    pub fn explain_summary(&self, error_code: &str) -> Result<String, ExplainError> {
        let full = self.explain(error_code)?;

        // Extract first paragraph after the title
        let lines: Vec<&str> = full.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.starts_with("## الوصف") {
                if let Some(next) = lines.get(i + 1) {
                    return Ok(next.trim().to_string());
                }
            }
        }

        Ok("No summary available".to_string())
    }

    /// Format explanation for terminal display
    pub fn format_for_terminal(&self, error_code: &str) -> Result<String, ExplainError> {
        let content = self.explain(error_code)?;
        Ok(self.format_markdown(&content))
    }

    fn format_markdown(&self, content: &str) -> String {
        let mut output = String::new();
        let mut in_code_block = false;

        for line in content.lines() {
            if line.starts_with("```") {
                in_code_block = !in_code_block;
                output.push_str("─────────────────────────────────────────────────────────────\n");
                continue;
            }

            if in_code_block {
                output.push_str(line);
                output.push('\n');
                continue;
            }

            // Format headers
            if line.starts_with("# ") {
                output.push_str("\n");
                output.push_str(&format!(
                    "═══════════════════════════════════════════════════════════\n"
                ));
                output.push_str(&format!("{}\n", &line[2..]));
                output.push_str("═══════════════════════════════════════════════════════════\n");
            } else if line.starts_with("## ") {
                output.push_str("\n");
                output.push_str(&format!("▶ {}\n", &line[3..]));
            } else if line.starts_with("### ") {
                output.push_str(&format!("  • {}\n", &line[4..]));
            } else if line.starts_with("- ") {
                output.push_str(&format!("  - {}\n", &line[2..]));
            } else if line.starts_with("### ❌") {
                output.push_str(&format!("  ❌ {}\n", &line[5..]));
            } else if line.starts_with("### ✅") {
                output.push_str(&format!("  ✅ {}\n", &line[5..]));
            } else if !line.is_empty() {
                output.push_str(line);
                output.push('\n');
            }
        }

        output
    }
}

impl Default for ErrorExplainer {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Errors
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug)]
pub enum ExplainError {
    FileNotFound(String),
    DocsPathNotFound(String),
    ReadError(String, std::io::Error),
    InvalidErrorCode(String),
}

impl std::fmt::Display for ExplainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExplainError::FileNotFound(code) => {
                write!(f, "Error explanation not found for code: {}", code)
            }
            ExplainError::DocsPathNotFound(path) => {
                write!(f, "Error documentation path not found: {}", path)
            }
            ExplainError::ReadError(path, e) => {
                write!(f, "Failed to read error documentation from {}: {}", path, e)
            }
            ExplainError::InvalidErrorCode(code) => {
                write!(f, "Invalid error code format: {}", code)
            }
        }
    }
}

impl std::error::Error for ExplainError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ExplainError::ReadError(_, e) => Some(e),
            _ => None,
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Explain by Compiler Stage
// ═══════════════════════════════════════════════════════════════════════

pub struct StageExplainer {
    base: ErrorExplainer,
}

impl StageExplainer {
    pub fn new() -> Self {
        Self {
            base: ErrorExplainer::new(),
        }
    }

    /// Explain error with focus on specific compiler stage
    pub fn explain_stage(
        &self,
        error_code: &str,
        stage: CompilerStage,
    ) -> Result<String, ExplainError> {
        let content = self.base.explain(error_code)?;
        Ok(self.extract_stage_info(&content, stage))
    }

    fn extract_stage_info(&self, content: &str, stage: CompilerStage) -> String {
        let stage_header = match stage {
            CompilerStage::NameResolution => "### 1. Name Resolution",
            CompilerStage::AST => "### 2. AST",
            CompilerStage::MIR => "### 3. MIR",
            CompilerStage::Ownership => "### 4. Ownership",
            CompilerStage::BorrowChecker => "### 4. Borrow Checker",
        };

        let lines: Vec<&str> = content.lines().collect();
        let mut output = String::new();
        let mut in_section = false;

        for line in lines {
            if line.contains(stage_header) {
                in_section = true;
                output.push_str(line);
                output.push('\n');
                continue;
            }

            if in_section {
                if line.starts_with("### ") && !line.contains(stage_header) {
                    break;
                }
                output.push_str(line);
                output.push('\n');
            }
        }

        if output.is_empty() {
            format!("No information available for stage: {:?}", stage)
        } else {
            output
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum CompilerStage {
    NameResolution,
    AST,
    MIR,
    Ownership,
    BorrowChecker,
}

impl Default for StageExplainer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_explainer_new() {
        let explainer = ErrorExplainer::new();
        assert_eq!(explainer.docs_path, "docs/errors");
    }

    #[test]
    fn test_explainer_with_path() {
        let explainer = ErrorExplainer::with_docs_path("custom/path");
        assert_eq!(explainer.docs_path, "custom/path");
    }

    #[test]
    fn test_error_code_formatting() {
        let code = "e20001";
        let filename = format!("{}.md", code.to_uppercase());
        assert_eq!(filename, "E20001.md");
    }
}
