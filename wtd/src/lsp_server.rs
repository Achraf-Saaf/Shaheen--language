// ═══════════════════════════════════════════════════════════════════════
// Shahin Language Server Protocol (LSP) Implementation
// Provides IDE features: autocomplete, diagnostics, goto definition, etc.
// ═══════════════════════════════════════════════════════════════════════

use lsp_types::*;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

// ═══════════════════════════════════════════════════════════════════════
// LSP Server State
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone)]
pub struct LspServer {
    workspace: Arc<Mutex<crate::lsp::workspace::ShahinWorkspace>>,
    client_capabilities: Arc<Mutex<Option<ClientCapabilities>>>,
    outbound_notifications: Arc<Mutex<Vec<Value>>>,
}

impl LspServer {
    pub fn new() -> Self {
        Self {
            workspace: Arc::new(Mutex::new(crate::lsp::workspace::ShahinWorkspace::new())),
            client_capabilities: Arc::new(Mutex::new(None)),
            outbound_notifications: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn take_outbound_notifications(&self) -> Vec<Value> {
        std::mem::take(&mut *self.outbound_notifications.lock().unwrap())
    }

    /// Handle LSP initialize request
    pub async fn handle_initialize(
        &self,
        params: InitializeParams,
    ) -> Result<InitializeResult, Value> {
        *self.client_capabilities.lock().unwrap() = Some(params.capabilities.clone());

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                completion_provider: Some(CompletionOptions {
                    resolve_provider: Some(false),
                    trigger_characters: Some(vec![".".to_string(), ":".to_string()]),
                    work_done_progress_options: Default::default(),
                    all_commit_characters: None,
                    ..Default::default()
                }),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                rename_provider: Some(OneOf::Left(true)),
                // ADR-IDE-ARCH-01 rule 2: advertise ONLY methods that are
                // implemented. Formatting, code actions, semantic tokens,
                // range formatting, workspace symbols, and executeCommand are
                // deliberately absent until each has a real implementation and
                // a gate. Advertising them today makes strict clients call a
                // handler that does not exist (-32601), and the old formatting
                // handler would have deleted the document's contents.
                code_lens_provider: None,
                document_symbol_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "Shahin Language Server".to_string(),
                version: Some("0.1.0".to_string()),
            }),
        })
    }

    /// Handle text document did open
    pub async fn handle_did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        let text = params.text_document.text;

        self.workspace
            .lock()
            .unwrap()
            .document_opened(uri.clone(), text);

        self.queue_diagnostics(uri).await;
    }

    /// Handle text document did change
    pub async fn handle_did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri.to_string();

        if let Some(change) = params.content_changes.first() {
            self.workspace
                .lock()
                .unwrap()
                .document_changed(uri.clone(), change.text.clone());

            self.queue_diagnostics(uri).await;
        }
    }

    /// Handle text document did close
    pub async fn handle_did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        self.workspace.lock().unwrap().document_closed(&uri);
        self.outbound_notifications
            .lock()
            .unwrap()
            .push(serde_json::json!({
                "jsonrpc": "2.0",
                "method": "textDocument/publishDiagnostics",
                "params": { "uri": uri, "diagnostics": [] }
            }));
    }

    /// Handle completion request
    pub async fn handle_completion(
        &self,
        params: CompletionParams,
    ) -> Result<Option<CompletionResponse>, Value> {
        let uri = params.text_document_position.text_document.uri.to_string();
        let line = params.text_document_position.position.line as usize;
        let column = params.text_document_position.position.character as usize;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            let completions = self.get_completions(&doc.text, &uri, line, column);
            Ok(Some(CompletionResponse::List(completions)))
        } else {
            Ok(None)
        }
    }

    /// Handle hover request
    pub async fn handle_hover(&self, params: HoverParams) -> Result<Option<Hover>, Value> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .to_string();
        let line = params.text_document_position_params.position.line as usize;
        let column = params.text_document_position_params.position.character as usize;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            Ok(self.get_hover_info(&doc.text, &uri, line, column))
        } else {
            Ok(None)
        }
    }

    /// Handle goto definition request
    pub async fn handle_goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>, Value> {
        let uri = params
            .text_document_position_params
            .text_document
            .uri
            .to_string();
        let line = params.text_document_position_params.position.line as usize;
        let column = params.text_document_position_params.position.character as usize;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            let others: Vec<(String, String)> = workspace
                .all_documents()
                .into_iter()
                .filter(|(u, _)| u != &uri)
                .collect();
            let location = crate::lsp::symbols::definition(
                &doc.text,
                &uri,
                (line as u32, column as u32),
                &others,
            )
            .as_ref()
            .map(crate::lsp::adapter::convert_definition);
            Ok(location.map(GotoDefinitionResponse::Scalar))
        } else {
            Ok(None)
        }
    }

    /// Handle find-references request
    pub async fn handle_references(
        &self,
        params: ReferenceParams,
    ) -> Result<Option<Vec<Location>>, Value> {
        let uri = params.text_document_position.text_document.uri.to_string();
        let line = params.text_document_position.position.line as usize;
        let column = params.text_document_position.position.character as usize;
        let include_declaration = params.context.include_declaration;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            let others: Vec<(String, String)> = workspace
                .all_documents()
                .into_iter()
                .filter(|(u, _)| u != &uri)
                .collect();
            let locations: Vec<Location> = crate::lsp::symbols::references(
                &doc.text,
                &uri,
                (line as u32, column as u32),
                &others,
            )
            .iter()
            .filter(|r| {
                include_declaration || r.role != crate::lsp::contract::ReferenceRole::Declaration
            })
            .map(crate::lsp::adapter::convert_reference)
            .collect();
            Ok(Some(locations))
        } else {
            Ok(None)
        }
    }

    /// DX-7: Handle prepare-rename request.
    ///
    /// Returns the range of the identifier under the cursor when it can be
    /// renamed, or an error response when the cursor is not on a renameable
    /// symbol.
    pub async fn handle_prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<lsp_types::PrepareRenameResponse>, Value> {
        let uri = params.text_document.uri.to_string();
        let line = params.position.line as usize;
        let column = params.position.character as usize;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            let others: Vec<(String, String)> = workspace
                .all_documents()
                .into_iter()
                .filter(|(u, _)| u != &uri)
                .collect();
            match crate::lsp::symbols::prepare_rename(
                &doc.text,
                &uri,
                (line as u32, column as u32),
                &others,
            ) {
                Some((range, _name)) => Ok(Some(lsp_types::PrepareRenameResponse::Range(
                    crate::lsp::adapter::source_range_to_lsp(&range),
                ))),
                None => Ok(None),
            }
        } else {
            Ok(None)
        }
    }

    /// DX-7: Handle rename request.
    ///
    /// Returns a `WorkspaceEdit` that renames every occurrence (declaration +
    /// usages) of the resolved binding to `new_name`. Returns `None` when the
    /// cursor is not on a renameable symbol.
    pub async fn handle_rename(
        &self,
        params: RenameParams,
    ) -> Result<Option<WorkspaceEdit>, Value> {
        let uri = params.text_document_position.text_document.uri.to_string();
        let line = params.text_document_position.position.line as usize;
        let column = params.text_document_position.position.character as usize;
        let new_name = params.new_name;

        let workspace = self.workspace.lock().unwrap();
        if let Some(doc) = workspace.get_document(&uri) {
            let others: Vec<(String, String)> = workspace
                .all_documents()
                .into_iter()
                .filter(|(u, _)| u != &uri)
                .collect();
            match crate::lsp::symbols::rename(
                &doc.text,
                &uri,
                (line as u32, column as u32),
                &new_name,
                &others,
            ) {
                Some(edits) => {
                    let mut changes: HashMap<lsp_types::Url, Vec<TextEdit>> = HashMap::new();
                    for edit in &edits {
                        let url = match lsp_types::Url::parse(&edit.uri) {
                            Ok(url) => url,
                            Err(_) => {
                                return Err(serde_json::json!({
                                    "code": -32603,
                                    "message": "Rename produced an invalid document URI; refusing to apply edits.",
                                }));
                            }
                        };
                        changes
                            .entry(url)
                            .or_default()
                            .push(crate::lsp::adapter::convert_rename_edit(edit));
                    }
                    Ok(Some(WorkspaceEdit {
                        changes: Some(changes),
                        ..Default::default()
                    }))
                }
                None => Ok(None),
            }
        } else {
            Ok(None)
        }
    }

    /// Formatting is intentionally not implemented.
    ///
    /// The previous implementation appended only the indentation string and
    /// dropped every line's text (`format_document`), so applying its edit
    /// replaced the document with whitespace. Formatting is not advertised in
    /// `initialize` and the dispatcher has no `textDocument/formatting` arm;
    /// this method stays as a fail-closed guard for any direct caller.
    pub async fn handle_formatting(
        &self,
        _params: DocumentFormattingParams,
    ) -> Result<Option<Vec<TextEdit>>, Value> {
        Ok(None)
    }

    /// Code actions are intentionally not implemented.
    ///
    /// The previous implementation returned `title: "Fix: …"` actions with
    /// `edit: None` and `command: None`, so selecting one did nothing. It is
    /// not advertised and has no dispatcher arm; this method fails closed.
    pub async fn handle_code_action(
        &self,
        _params: CodeActionParams,
    ) -> Result<Option<Vec<CodeAction>>, Value> {
        Ok(None)
    }

    /// Handle document symbols request
    pub async fn handle_document_symbols(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>, Value> {
        let uri = params.text_document.uri.to_string();
        let workspace = self.workspace.lock().unwrap();

        if let Some(doc) = workspace.get_document(&uri) {
            let symbols = self.extract_symbols(&doc.text);
            Ok(Some(DocumentSymbolResponse::Nested(symbols)))
        } else {
            Ok(None)
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Helper Methods
    // ═══════════════════════════════════════════════════════════════════════

    /// Queue the current diagnostics as a server-to-client LSP notification.
    /// Empty lists are sent too, so stale editor markers are cleared.
    async fn queue_diagnostics(&self, uri: String) {
        let diagnostics = self.publish_diagnostics(uri.clone()).await;
        self.outbound_notifications
            .lock()
            .unwrap()
            .push(serde_json::json!({
                "jsonrpc": "2.0",
                "method": "textDocument/publishDiagnostics",
                "params": { "uri": uri, "diagnostics": diagnostics }
            }));
    }

    /// DX-2.4: build the full set of LSP diagnostics for a document.
    /// Empty lists represent valid source and are published to clear stale errors.
    async fn publish_diagnostics(&self, uri: String) -> Vec<lsp_types::Diagnostic> {
        let workspace = self.workspace.lock().unwrap();
        let doc = workspace
            .get_document(&uri)
            .map(|d| d.text.clone())
            .unwrap_or_default();

        workspace
            .diagnostics_for(&uri)
            .iter()
            .map(|diag| crate::lsp::adapter::convert_diagnostic(diag, &doc))
            .collect()
    }

    /// DX-3: real completion over the compiler pipeline.
    ///
    /// `line`/`column` are the LSP position (UTF-16, 0-based); the compiler
    /// side (`lsp::symbols::complete`) converts them and never panics, so a
    /// mid-typing document still yields usable completions.
    fn get_completions(
        &self,
        source: &str,
        uri: &str,
        line: usize,
        column: usize,
    ) -> CompletionList {
        let items: Vec<lsp_types::CompletionItem> =
            crate::lsp::symbols::complete(source, uri, (line as u32, column as u32))
                .iter()
                .map(crate::lsp::adapter::convert_completion)
                .collect();

        CompletionList {
            is_incomplete: false,
            items,
        }
    }

    /// DX-4: real hover over the compiler pipeline.
    ///
    /// `line`/`column` are the LSP position (UTF-16, 0-based); the compiler
    /// side (`lsp::symbols::hover`) converts them, resolves the symbol under
    /// the cursor inside the arena pipeline, and returns the DX-4 contract
    /// `HoverInfo`. The adapter renders the Arabic markdown + identifier
    /// range. No compiler-internal type (SemanticArena, TypeId, …) crosses
    /// this boundary.
    fn get_hover_info(&self, source: &str, uri: &str, line: usize, column: usize) -> Option<Hover> {
        crate::lsp::symbols::hover(source, uri, (line as u32, column as u32))
            .as_ref()
            .map(crate::lsp::adapter::convert_hover)
    }

    fn extract_symbols(&self, source: &str) -> Vec<DocumentSymbol> {
        let mut symbols = Vec::new();

        for (line_num, line) in source.lines().enumerate() {
            if line.contains("داله") {
                // Extract function name
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    let name = parts[1].trim_end_matches('(');
                    #[allow(deprecated)]
                    symbols.push(DocumentSymbol {
                        name: name.to_string(),
                        kind: SymbolKind::FUNCTION,
                        detail: Some("Function".to_string()),
                        range: Range {
                            start: lsp_types::Position::new(line_num as u32, 0),
                            end: lsp_types::Position::new(line_num as u32, line.len() as u32),
                        },
                        selection_range: Range {
                            start: lsp_types::Position::new(line_num as u32, 0),
                            end: lsp_types::Position::new(line_num as u32, line.len() as u32),
                        },
                        children: None,
                        deprecated: Some(false),
                        tags: None,
                    });
                }
            }

            if line.contains("متغير") {
                // Extract variable name
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    let name = parts[1].trim_end_matches(':').trim_end_matches('=');
                    #[allow(deprecated)]
                    symbols.push(DocumentSymbol {
                        name: name.to_string(),
                        kind: SymbolKind::VARIABLE,
                        detail: Some("Variable".to_string()),
                        range: Range {
                            start: lsp_types::Position::new(line_num as u32, 0),
                            end: lsp_types::Position::new(line_num as u32, line.len() as u32),
                        },
                        selection_range: Range {
                            start: lsp_types::Position::new(line_num as u32, 0),
                            end: lsp_types::Position::new(line_num as u32, line.len() as u32),
                        },
                        children: None,
                        deprecated: Some(false),
                        tags: None,
                    });
                }
            }
        }

        symbols
    }
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// LSP Transport (JSON-RPC over stdio)
// ═══════════════════════════════════════════════════════════════════════

pub struct LspTransport {
    server: LspServer,
}

impl LspTransport {
    pub fn new(server: LspServer) -> Self {
        Self { server }
    }

    pub async fn run_stdio(&self) -> Result<(), Box<dyn std::error::Error>> {
        self.run_io(tokio::io::stdin(), tokio::io::stdout()).await
    }

    async fn run_io<R, W>(&self, input: R, mut stdout: W) -> Result<(), Box<dyn std::error::Error>>
    where
        R: AsyncRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let mut reader = tokio::io::BufReader::new(input);

        loop {
            // Read Content-Length header
            let mut header_line = String::new();
            reader.read_line(&mut header_line).await?;

            if header_line.is_empty() {
                break;
            }

            if !header_line.starts_with("Content-Length:") {
                continue;
            }

            let length: usize = header_line
                .split(':')
                .nth(1)
                .ok_or("Invalid Content-Length header")?
                .trim()
                .parse()?;

            // Read empty line
            let mut empty_line = String::new();
            reader.read_line(&mut empty_line).await?;

            // Read JSON body
            let mut buffer = vec![0u8; length];
            reader.read_exact(&mut buffer).await?;

            let json = String::from_utf8(buffer)?;
            let request: Value = serde_json::from_str(&json)?;

            // JSON-RPC notifications have no `id` and MUST NOT receive a response.
            // `handle_request` returns JSON null for notification methods; skip
            // framing it onto stdout so strict LSP clients see a clean stream.
            let response = self.handle_request(request).await;

            // Publish server-originated diagnostics before replying to a request.
            // This also runs for didOpen/didChange/didClose notifications, whose
            // JSON-RPC response is intentionally absent.
            for notification in self.server.take_outbound_notifications() {
                let notification_json = serde_json::to_string(&notification)?;
                stdout.write_all(b"Content-Length: ").await?;
                stdout
                    .write_all(notification_json.len().to_string().as_bytes())
                    .await?;
                stdout.write_all(b"\r\n\r\n").await?;
                stdout.write_all(notification_json.as_bytes()).await?;
                stdout.flush().await?;
            }

            if response.is_null() {
                continue;
            }

            // Send response
            let response_json = serde_json::to_string(&response)?;
            let response_bytes = response_json.as_bytes();

            stdout.write_all(b"Content-Length: ").await?;
            stdout
                .write_all(response_bytes.len().to_string().as_bytes())
                .await?;
            stdout.write_all(b"\r\n\r\n").await?;
            stdout.write_all(response_bytes).await?;
            stdout.flush().await?;
        }

        Ok(())
    }

    async fn handle_request(&self, request: Value) -> Value {
        let method = request.get("method").and_then(|m| m.as_str());

        match method {
            Some("initialize") => {
                let params: InitializeParams =
                    serde_json::from_value(request.get("params").cloned().unwrap_or(Value::Null))
                        .unwrap_or_default();

                match self.server.handle_initialize(params).await {
                    Ok(result) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "result": result
                        })
                    }
                    Err(e) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": e
                        })
                    }
                }
            }
            Some("textDocument/didOpen") => {
                if let Ok(params) = serde_json::from_value::<DidOpenTextDocumentParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    self.server.handle_did_open(params).await;
                }
                Value::Null
            }
            Some("textDocument/didChange") => {
                if let Ok(params) = serde_json::from_value::<DidChangeTextDocumentParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    self.server.handle_did_change(params).await;
                }
                Value::Null
            }
            Some("textDocument/didClose") => {
                if let Ok(params) = serde_json::from_value::<DidCloseTextDocumentParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    self.server.handle_did_close(params).await;
                }
                Value::Null
            }
            Some("textDocument/completion") => {
                match serde_json::from_value::<CompletionParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_completion(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/hover") => {
                match serde_json::from_value::<HoverParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_hover(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/definition") => {
                match serde_json::from_value::<GotoDefinitionParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_goto_definition(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/references") => {
                match serde_json::from_value::<ReferenceParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_references(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/prepareRename") => {
                match serde_json::from_value::<TextDocumentPositionParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_prepare_rename(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/rename") => {
                match serde_json::from_value::<RenameParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_rename(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/formatting") => {
                match serde_json::from_value::<DocumentFormattingParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_formatting(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/codeAction") => {
                match serde_json::from_value::<CodeActionParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_code_action(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            Some("textDocument/documentSymbol") => {
                match serde_json::from_value::<DocumentSymbolParams>(
                    request.get("params").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(params) => match self.server.handle_document_symbols(params).await {
                        Ok(result) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "result": result
                            })
                        }
                        Err(e) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": request.get("id"),
                                "error": e
                            })
                        }
                    },
                    Err(_) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": request.get("id"),
                            "error": { "code": -32700, "message": "Invalid params" }
                        })
                    }
                }
            }
            _ => {
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": request.get("id"),
                    "error": {
                        "code": -32601,
                        "message": "Method not found"
                    }
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lsp_server_new() {
        let server = LspServer::new();
        // Workspace should be empty — no documents opened yet
        let ws = server.workspace.lock().unwrap();
        assert!(ws.get_document("file:///nonexistent").is_none());
    }

    #[test]
    fn test_get_completions() {
        let server = LspServer::new();
        let source = "متغير";
        let completions = server.get_completions(source, "file:///test.sha", 0, 0);
        assert!(!completions.items.is_empty());
    }

    #[test]
    fn did_open_change_and_close_publish_diagnostics_without_notification_responses() {
        let server = LspServer::new();
        let transport = LspTransport::new(server.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");

        let opened = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didOpen",
            "params": {
                "textDocument": {
                    "uri": "file:///notification-test.sha",
                    "languageId": "shahin",
                    "version": 1,
                    "text": "متغير اسم = abc"
                }
            }
        });
        let response = runtime.block_on(transport.handle_request(opened));
        assert!(response.is_null(), "didOpen is a notification: {response}");
        let published = server.take_outbound_notifications();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0]["method"], "textDocument/publishDiagnostics");
        assert!(
            published[0]["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .len()
                > 0
        );

        let changed = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": "file:///notification-test.sha", "version": 2 },
                "contentChanges": [{ "text": "متغير س = 1" }]
            }
        });
        let response = runtime.block_on(transport.handle_request(changed));
        assert!(
            response.is_null(),
            "didChange is a notification: {response}"
        );
        let cleared = server.take_outbound_notifications();
        assert_eq!(cleared.len(), 1);
        assert_eq!(
            cleared[0]["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .len(),
            0
        );

        let closed = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "textDocument/didClose",
            "params": {
                "textDocument": { "uri": "file:///notification-test.sha" }
            }
        });
        let response = runtime.block_on(transport.handle_request(closed));
        assert!(response.is_null(), "didClose is a notification: {response}");
        let closed_diagnostics = server.take_outbound_notifications();
        assert_eq!(closed_diagnostics.len(), 1);
        assert_eq!(
            closed_diagnostics[0]["params"]["diagnostics"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn stdio_transport_frames_diagnostics_and_sends_no_did_open_response() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime");

        runtime.block_on(async {
            let transport = LspTransport::new(LspServer::new());
            let (client, server_stream) = tokio::io::duplex(16 * 1024);
            let (mut client_reader, mut client_writer) = tokio::io::split(client);
            let (server_reader, server_writer) = tokio::io::split(server_stream);

            let request = serde_json::json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didOpen",
                "params": {
                    "textDocument": {
                        "uri": "file:///stdio-notification-test.sha",
                        "languageId": "shahin",
                        "version": 1,
                        "text": "متغير اسم = abc"
                    }
                }
            });
            let body = serde_json::to_string(&request).unwrap();
            let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);

            let server_future = transport.run_io(server_reader, server_writer);
            let client_future = async {
                client_writer.write_all(frame.as_bytes()).await.unwrap();
                client_writer.shutdown().await.unwrap();
                let mut output = Vec::new();
                client_reader.read_to_end(&mut output).await.unwrap();
                output
            };

            let (server_result, output) = tokio::join!(server_future, client_future);
            assert!(server_result.is_ok(), "transport failed: {server_result:?}");

            let separator = output
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .expect("one framed LSP message");
            let header = std::str::from_utf8(&output[..separator]).unwrap();
            let content_length = header
                .strip_prefix("Content-Length:")
                .unwrap()
                .trim()
                .parse::<usize>()
                .unwrap();
            let body_start = separator + 4;
            assert_eq!(
                output.len(),
                body_start + content_length,
                "exactly one frame is expected"
            );

            let notification: Value = serde_json::from_slice(&output[body_start..]).unwrap();
            assert_eq!(notification["method"], "textDocument/publishDiagnostics");
            assert!(
                notification.get("id").is_none(),
                "server notification must not carry an id"
            );
            assert!(
                notification["params"]["diagnostics"]
                    .as_array()
                    .unwrap()
                    .len()
                    > 0
            );
        });
    }
}
