use crate::lsp::analysis::AnalysisResult;
use crate::lsp::analysis::ToolingDiagnostic;

pub struct ShahinDocument {
    pub uri: String,
    pub text: String,
    pub analysis_result: Option<AnalysisResult>,
}

impl ShahinDocument {
    pub fn new(uri: String, text: String) -> Self {
        Self {
            uri,
            text,
            analysis_result: None,
        }
    }

    pub fn update_text(&mut self, text: String) {
        self.text = text;
    }

    /// DX-2.2/2.4: run the real compiler pipeline and ALWAYS keep a result.
    /// `diagnostics` is empty exactly when the source is valid — the caller
    /// must publish an empty list so stale errors get cleared in the editor.
    pub fn analyze(&mut self) {
        let file_id = crate::source_manager::FileId::new();
        let diags = crate::lsp::lint::analyze(&self.text, &self.uri);
        self.analysis_result = Some(AnalysisResult::new(file_id, self.text.clone(), diags));
    }

    pub fn diagnostics(&self) -> Vec<ToolingDiagnostic> {
        self.analysis_result
            .as_ref()
            .map(|r| r.diagnostics.clone())
            .unwrap_or_default()
    }
}
