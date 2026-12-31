use std::collections::HashMap;

pub struct ShahinWorkspace {
    documents: HashMap<String, crate::lsp::document::ShahinDocument>,
}

impl ShahinWorkspace {
    pub fn new() -> Self {
        Self {
            documents: HashMap::new(),
        }
    }

    pub fn document_opened(&mut self, uri: String, text: String) {
        let mut doc = crate::lsp::document::ShahinDocument::new(uri.clone(), text);
        doc.analyze();
        self.documents.insert(uri, doc);
    }

    pub fn document_changed(&mut self, uri: String, text: String) {
        if let Some(doc) = self.documents.get_mut(&uri) {
            doc.update_text(text);
            doc.analyze();
        }
    }

    pub fn document_closed(&mut self, uri: &str) {
        self.documents.remove(uri);
    }

    pub fn get_document(&self, uri: &str) -> Option<&crate::lsp::document::ShahinDocument> {
        self.documents.get(uri)
    }

    /// DX-5: every open document as (uri, source text) pairs, for cross-file
    /// go-to-definition fallback.
    pub fn all_documents(&self) -> Vec<(String, String)> {
        self.documents
            .iter()
            .map(|(uri, doc)| (uri.clone(), doc.text.clone()))
            .collect()
    }

    /// DX-2.3: the current tooling diagnostics for a document.
    /// Empty when the document is valid (or unknown) — publish as-is to clear
    /// stale diagnostics from the editor.
    pub fn diagnostics_for(&self, uri: &str) -> Vec<crate::lsp::analysis::ToolingDiagnostic> {
        self.documents
            .get(uri)
            .map(|d| d.diagnostics())
            .unwrap_or_default()
    }
}
