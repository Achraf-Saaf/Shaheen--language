// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Error Explainer
// Reads and displays error explanations from docs/errors/
// ═══════════════════════════════════════════════════════════════════════

use crate::diagnostic::error_codes;

// ═══════════════════════════════════════════════════════════════════════
// Error Explainer
// ═══════════════════════════════════════════════════════════════════════

const EMBEDDED_DOCS: &[(&str, &str)] = &[
    ("E20001", include_str!("../docs/errors/E20001.md")),
    ("E20002", include_str!("../docs/errors/E20002.md")),
    ("E20003", include_str!("../docs/errors/E20003.md")),
    ("E20013", include_str!("../docs/errors/E20013.md")),
    ("E20014", include_str!("../docs/errors/E20014.md")),
    ("E20015", include_str!("../docs/errors/E20015.md")),
    ("E20016", include_str!("../docs/errors/E20016.md")),
    ("E20017", include_str!("../docs/errors/E20017.md")),
    ("E30001", include_str!("../docs/errors/E30001.md")),
    ("E30002", include_str!("../docs/errors/E30002.md")),
    ("E30003", include_str!("../docs/errors/E30003.md")),
    ("E40001", include_str!("../docs/errors/E40001.md")),
    ("E40002", include_str!("../docs/errors/E40002.md")),
];

fn embedded_doc(code: &str) -> Option<&'static str> {
    let code = code.to_uppercase();
    EMBEDDED_DOCS.iter().find(|(c, _)| *c == code).map(|(_, content)| *content)
}

fn generated_explanation(code: &str) -> String {
    format!(
        "# {code}: شرح مولّد\n\n## Error ID\n{code}\n\n## Stage\nالمترجم\n\n## Severity\nError\n\n## Source\nمترجم شاهين\n\n## Description\nهذا شرح مولّد لرمز التشخيص المسجّل {code}.\nلا تتوفر وثيقة مفصّلة بعد.\n\n## Fix\n- راجع تشخيص المترجم وموقع المصدر المُبلغ عنه.\n- صحّح مشكلة الكود الأساسية التي يشير إليها {code}.\n\n## الاسم الثابت\n{code}\n"
    )
}

pub struct ErrorExplainer;

impl ErrorExplainer {
    pub fn new() -> Self {
        Self
    }

    /// Explain an error code using embedded docs first.
    pub fn explain(&self, error_code: &str) -> Result<String, ExplainError> {
        let code = error_code.to_uppercase();
        if let Some(content) = embedded_doc(&code) {
            return Ok(content.to_string());
        }

        // Generated fallback for registered codes without a detailed document.
        if error_codes::ALL.iter().any(|c| c.as_str() == code) {
            return Ok(generated_explanation(&code));
        }

        Err(ExplainError::FileNotFound(error_code.to_string()))
    }

    /// List all available error codes with explanations
    pub fn list_available(&self) -> Result<Vec<String>, ExplainError> {
        let mut codes: Vec<String> = EMBEDDED_DOCS.iter().map(|(c, _)| c.to_string()).collect();
        for code in error_codes::ALL {
            let s = code.as_str().to_string();
            if !codes.contains(&s) {
                codes.push(s);
            }
        }

        if codes.is_empty() {
            return Err(ExplainError::FileNotFound("no documented codes".to_string()));
        }

        codes.sort();
        Ok(codes)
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
    InvalidErrorCode(String),
}

impl std::fmt::Display for ExplainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExplainError::FileNotFound(code) => {
                write!(f, "Error explanation not found for code: {}", code)
            }
            ExplainError::InvalidErrorCode(code) => {
                write!(f, "Invalid error code format: {}", code)
            }
        }
    }
}

impl std::error::Error for ExplainError {}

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
        let _explainer = ErrorExplainer::new();
    }

    #[test]
    fn test_error_code_formatting() {
        let code = "e20001";
        let filename = format!("{}.md", code.to_uppercase());
        assert_eq!(filename, "E20001.md");
    }
}
