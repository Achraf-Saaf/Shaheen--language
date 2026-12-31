// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Renderer
// Renders diagnostics in various formats (text, JSON, HTML)
// ═══════════════════════════════════════════════════════════════════════

use crate::ast::Span;
use crate::diagnostic::{Diagnostic, Label, LabelStyle, Severity, Suggestion};
use crate::diagnostic_collector::DiagnosticCollector;
use std::io;

// ═══════════════════════════════════════════════════════════════════════
// Render Format
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderFormat {
    HumanReadable,
    Json,
    JsonPretty,
    Html,
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Renderer
// ═══════════════════════════════════════════════════════════════════════

pub struct DiagnosticRenderer {
    format: RenderFormat,
    collector: DiagnosticCollector,
}

impl DiagnosticRenderer {
    pub fn new(collector: DiagnosticCollector) -> Self {
        Self {
            format: RenderFormat::HumanReadable,
            collector,
        }
    }

    pub fn with_format(mut self, format: RenderFormat) -> Self {
        self.format = format;
        self
    }

    pub fn render(&self) -> io::Result<()> {
        match self.format {
            RenderFormat::HumanReadable => self.render_human_readable(),
            RenderFormat::Json => self.render_json(false),
            RenderFormat::JsonPretty => self.render_json(true),
            RenderFormat::Html => self.render_html(),
        }
    }

    pub fn render_to_string(&self) -> String {
        match self.format {
            RenderFormat::HumanReadable => self.render_human_readable_to_string(),
            RenderFormat::Json => self.render_json_to_string(false),
            RenderFormat::JsonPretty => self.render_json_to_string(true),
            RenderFormat::Html => self.render_html_to_string(),
        }
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Human-Readable Rendering
    // ═══════════════════════════════════════════════════════════════════════

    fn render_human_readable(&self) -> io::Result<()> {
        let output = self.render_human_readable_to_string();
        print!("{}", output);
        Ok(())
    }

    fn render_human_readable_to_string(&self) -> String {
        let mut output = String::new();

        let diagnostics = self.collector.diagnostics();
        if diagnostics.is_empty() {
            return output;
        }

        // Print summary header
        let error_count = self.collector.error_count();
        let warning_count = self.collector.warning_count();

        if error_count > 0 || warning_count > 0 {
            output.push_str(
                "═══════════════════════════════════════════════════════════════════════\n",
            );
            output.push_str("                        تقرير الأخطاء - مترجم شاهين\n");
            output.push_str(
                "═══════════════════════════════════════════════════════════════════════\n",
            );
            output.push_str("\n");
        }

        for diagnostic in diagnostics {
            output.push_str(&self.render_diagnostic_human(diagnostic));
            output.push_str("\n");
        }

        // Print summary
        if error_count > 0 || warning_count > 0 {
            output.push_str(
                "═══════════════════════════════════════════════════════════════════════\n",
            );
            if error_count > 0 {
                output.push_str(&format!("  الأخطاء: {}\n", error_count));
            }
            if warning_count > 0 {
                output.push_str(&format!("  التحذيرات: {}\n", warning_count));
            }
            output.push_str(
                "═══════════════════════════════════════════════════════════════════════\n",
            );
        }

        output
    }

    fn render_diagnostic_human(&self, diagnostic: &Diagnostic) -> String {
        let mut output = String::new();

        // Header with error code and severity
        let severity_str = match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Help => "help",
        };

        output.push_str(&format!(
            "[{}{}] {}\n",
            severity_str, diagnostic.code, diagnostic.message
        ));

        // Location
        if let Some(span) = &diagnostic.primary_span {
            if let Some(file_id) = diagnostic.file_id {
                if let Some(filename) = self.collector.get_file_name(file_id) {
                    output.push_str(&format!(
                        "   --> {}:{}:{}\n",
                        filename, span.start.line, span.start.column
                    ));
                }
            }

            // Source snippet
            if let Some(file_id) = diagnostic.file_id {
                if let Some(source) = self.collector.get_file_source(file_id) {
                    output.push_str(&self.render_source_snippet(&source, span, &diagnostic.labels));
                }
            }
        }

        // Labels
        for label in &diagnostic.labels {
            let style_prefix = match label.style {
                LabelStyle::Primary => "   │ ",
                LabelStyle::Secondary => "   │ ",
                LabelStyle::Suggestion => "   │ ",
            };
            output.push_str(&format!("{}{}\n", style_prefix, label.message));
        }

        // Notes
        for note in &diagnostic.notes {
            output.push_str(&format!("   note: {}\n", note));
        }

        // Suggestions
        for suggestion in &diagnostic.suggestions {
            output.push_str(&format!("   help: {}\n", suggestion.message));
            if !suggestion.suggestion_code.is_empty() {
                output.push_str(&format!("        {}\n", suggestion.suggestion_code));
            }
        }

        output
    }

    fn render_source_snippet(&self, source: &str, primary_span: &Span, labels: &[Label]) -> String {
        let mut output = String::new();
        let lines: Vec<&str> = source.lines().collect();

        let start_line = primary_span.start.line.saturating_sub(1);
        let end_line = primary_span.end.line.saturating_sub(1);

        // Show context lines
        let context_start = start_line.saturating_sub(1);
        let context_end = (end_line + 1).min(lines.len());

        for line_num in context_start..=context_end {
            if line_num < lines.len() {
                let line = lines[line_num];
                output.push_str(&format!("{:>4} | {}\n", line_num + 1, line));

                // Underline for primary span
                if line_num >= start_line && line_num <= end_line {
                    let start_col = if line_num == start_line {
                        primary_span.start.column.saturating_sub(1)
                    } else {
                        0
                    };
                    let end_col = if line_num == end_line {
                        primary_span.end.column.saturating_sub(1)
                    } else {
                        line.len()
                    };

                    let spaces = " ".repeat(start_col);
                    let carets = "^".repeat(end_col.saturating_sub(start_col).max(1));
                    output.push_str(&format!("   | {}{}\n", spaces, carets));
                }
            }
        }

        output.push_str("   |\n");

        // Render labels with their spans
        for _label in labels {
            if let Some(_file_id) = labels.first().and_then(|_l| {
                // This is a simplification - in real implementation we'd track file_id per label
                None::<usize>
            }) {
                // Would render label spans here
            }
        }

        output
    }

    // ═══════════════════════════════════════════════════════════════════════
    // JSON Rendering
    // ═══════════════════════════════════════════════════════════════════════

    fn render_json(&self, pretty: bool) -> io::Result<()> {
        let output = self.render_json_to_string(pretty);
        print!("{}", output);
        Ok(())
    }

    fn render_json_to_string(&self, pretty: bool) -> String {
        let diagnostics = self.collector.diagnostics();
        let json_diagnostics: Vec<serde_json::Value> = diagnostics
            .iter()
            .map(|d| self.diagnostic_to_json(d))
            .collect();

        let json = serde_json::json!({
            "version": "1.0",
            "errors": self.collector.error_count(),
            "warnings": self.collector.warning_count(),
            "diagnostics": json_diagnostics,
        });

        if pretty {
            serde_json::to_string_pretty(&json).unwrap_or_default()
        } else {
            serde_json::to_string(&json).unwrap_or_default()
        }
    }

    fn diagnostic_to_json(&self, diagnostic: &Diagnostic) -> serde_json::Value {
        serde_json::json!({
            "code": diagnostic.code.to_string(),
            "severity": format!("{:?}", diagnostic.severity).to_lowercase(),
            "category": diagnostic.category.as_str(),
            "message": diagnostic.message,
            "primary_span": diagnostic.primary_span.as_ref().map(|s| self.span_to_json(s)),
            "labels": diagnostic.labels.iter().map(|l| self.label_to_json(l)).collect::<Vec<_>>(),
            "notes": diagnostic.notes,
            "suggestions": diagnostic.suggestions.iter().map(|s| self.suggestion_to_json(s)).collect::<Vec<_>>(),
            "file_id": diagnostic.file_id,
        })
    }

    fn span_to_json(&self, span: &Span) -> serde_json::Value {
        serde_json::json!({
            "start": {
                "line": span.start.line,
                "column": span.start.column,
            },
            "end": {
                "line": span.end.line,
                "column": span.end.column,
            },
        })
    }

    fn label_to_json(&self, label: &Label) -> serde_json::Value {
        serde_json::json!({
            "span": self.span_to_json(&label.span),
            "message": label.message,
            "style": format!("{:?}", label.style).to_lowercase(),
        })
    }

    fn suggestion_to_json(&self, suggestion: &Suggestion) -> serde_json::Value {
        serde_json::json!({
            "span": suggestion.span.as_ref().map(|s| self.span_to_json(s)),
            "message": suggestion.message,
            "suggestion_code": suggestion.suggestion_code,
            "applicability": format!("{:?}", suggestion.applicability).to_lowercase(),
        })
    }

    // ═══════════════════════════════════════════════════════════════════════
    // HTML Rendering
    // ═══════════════════════════════════════════════════════════════════════

    fn render_html(&self) -> io::Result<()> {
        let output = self.render_html_to_string();
        print!("{}", output);
        Ok(())
    }

    fn render_html_to_string(&self) -> String {
        let diagnostics = self.collector.diagnostics();
        let error_count = self.collector.error_count();
        let warning_count = self.collector.warning_count();

        let mut html = String::new();

        html.push_str("<!DOCTYPE html>\n");
        html.push_str("<html lang=\"ar\" dir=\"rtl\">\n");
        html.push_str("<head>\n");
        html.push_str("    <meta charset=\"UTF-8\">\n");
        html.push_str("    <title>Shahin Compiler Report</title>\n");
        html.push_str("    <style>\n");
        html.push_str("        body { font-family: 'Segoe UI', Tahoma, Geneva, Verdana, sans-serif; margin: 20px; background: #f5f5f5; }\n");
        html.push_str("        .container { max-width: 1200px; margin: 0 auto; background: white; padding: 20px; border-radius: 8px; box-shadow: 0 2px 4px rgba(0,0,0,0.1); }\n");
        html.push_str("        .header { border-bottom: 2px solid #333; padding-bottom: 10px; margin-bottom: 20px; }\n");
        html.push_str("        .summary { display: flex; gap: 20px; margin-bottom: 20px; }\n");
        html.push_str("        .summary-item { padding: 10px 20px; border-radius: 4px; }\n");
        html.push_str("        .error { background: #fee; color: #c33; }\n");
        html.push_str("        .warning { background: #ffc; color: #960; }\n");
        html.push_str("        .diagnostic { margin-bottom: 20px; padding: 15px; border-radius: 4px; border-left: 4px solid #ccc; }\n");
        html.push_str(
            "        .diagnostic.error { border-left-color: #c33; background: #fff5f5; }\n",
        );
        html.push_str(
            "        .diagnostic.warning { border-left-color: #c90; background: #fffff0; }\n",
        );
        html.push_str(
            "        .diagnostic.note { border-left-color: #39c; background: #f0f8ff; }\n",
        );
        html.push_str("        .code { background: #f5f5f5; padding: 10px; border-radius: 4px; font-family: 'Consolas', 'Monaco', monospace; direction: ltr; text-align: left; }\n");
        html.push_str("        .label { margin: 5px 0; padding: 5px; background: rgba(0,0,0,0.05); border-radius: 3px; }\n");
        html.push_str("        .suggestion { margin: 10px 0; padding: 10px; background: #e8f5e9; border-radius: 4px; }\n");
        html.push_str("        .note { color: #666; font-style: italic; }\n");
        html.push_str("    </style>\n");
        html.push_str("</head>\n");
        html.push_str("<body>\n");
        html.push_str("    <div class=\"container\">\n");
        html.push_str("        <div class=\"header\">\n");
        html.push_str("            <h1>تقرير مترجم شاهين</h1>\n");
        html.push_str("            <p>Shahin Compiler Report</p>\n");
        html.push_str("        </div>\n");

        // Summary
        html.push_str("        <div class=\"summary\">\n");
        if error_count > 0 {
            html.push_str(&format!(
                "            <div class=\"summary-item error\">الأخطاء: {}</div>\n",
                error_count
            ));
        }
        if warning_count > 0 {
            html.push_str(&format!(
                "            <div class=\"summary-item warning\">التحذيرات: {}</div>\n",
                warning_count
            ));
        }
        html.push_str("        </div>\n");

        // Diagnostics
        for diagnostic in diagnostics {
            html.push_str(&self.render_diagnostic_html(diagnostic));
        }

        html.push_str("    </div>\n");
        html.push_str("</body>\n");
        html.push_str("</html>\n");

        html
    }

    fn render_diagnostic_html(&self, diagnostic: &Diagnostic) -> String {
        let mut html = String::new();

        let severity_class = match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Help => "note",
        };

        html.push_str(&format!(
            "        <div class=\"diagnostic {}\">\n",
            severity_class
        ));
        html.push_str(&format!(
            "            <h3>[{}{}] {}</h3>\n",
            format!("{:?}", diagnostic.severity).to_lowercase(),
            diagnostic.code,
            diagnostic.message
        ));

        // Location
        if let Some(span) = &diagnostic.primary_span {
            if let Some(file_id) = diagnostic.file_id {
                if let Some(filename) = self.collector.get_file_name(file_id) {
                    html.push_str(&format!(
                        "            <p><strong>الموقع:</strong> {}:{}:{}</p>\n",
                        filename, span.start.line, span.start.column
                    ));
                }
            }
        }

        // Source snippet
        if let Some(span) = &diagnostic.primary_span {
            if let Some(file_id) = diagnostic.file_id {
                if let Some(source) = self.collector.get_file_source(file_id) {
                    html.push_str("            <div class=\"code\">\n");
                    html.push_str(&self.render_source_snippet_html(&source, span));
                    html.push_str("            </div>\n");
                }
            }
        }

        // Labels
        if !diagnostic.labels.is_empty() {
            html.push_str("            <div class=\"labels\">\n");
            for label in &diagnostic.labels {
                html.push_str(&format!(
                    "                <div class=\"label\">{}</div>\n",
                    label.message
                ));
            }
            html.push_str("            </div>\n");
        }

        // Notes
        if !diagnostic.notes.is_empty() {
            html.push_str("            <div class=\"notes\">\n");
            for note in &diagnostic.notes {
                html.push_str(&format!(
                    "                <p class=\"note\">ملاحظة: {}</p>\n",
                    note
                ));
            }
            html.push_str("            </div>\n");
        }

        // Suggestions
        if !diagnostic.suggestions.is_empty() {
            html.push_str("            <div class=\"suggestions\">\n");
            for suggestion in &diagnostic.suggestions {
                html.push_str(&format!("                <div class=\"suggestion\">\n"));
                html.push_str(&format!(
                    "                    <strong>اقتراح:</strong> {}<br>\n",
                    suggestion.message
                ));
                if !suggestion.suggestion_code.is_empty() {
                    html.push_str(&format!(
                        "                    <div class=\"code\">{}</div>\n",
                        suggestion.suggestion_code
                    ));
                }
                html.push_str("                </div>\n");
            }
            html.push_str("            </div>\n");
        }

        html.push_str("        </div>\n");

        html
    }

    fn render_source_snippet_html(&self, source: &str, span: &Span) -> String {
        let mut html = String::new();
        let lines: Vec<&str> = source.lines().collect();

        let start_line = span.start.line.saturating_sub(1);
        let end_line = span.end.line.saturating_sub(1);

        let context_start = start_line.saturating_sub(1);
        let context_end = (end_line + 1).min(lines.len());

        for line_num in context_start..=context_end {
            if line_num < lines.len() {
                let line = lines[line_num];
                html.push_str(&format!("{} | {}\n", line_num + 1, line));

                if line_num >= start_line && line_num <= end_line {
                    let start_col = if line_num == start_line {
                        span.start.column.saturating_sub(1)
                    } else {
                        0
                    };
                    let end_col = if line_num == end_line {
                        span.end.column.saturating_sub(1)
                    } else {
                        line.len()
                    };

                    let spaces = "&nbsp;".repeat(start_col);
                    let carets = "^".repeat(end_col.saturating_sub(start_col).max(1));
                    html.push_str(&format!("   | {}{}\n", spaces, carets));
                }
            }
        }

        html
    }
}

impl Default for DiagnosticRenderer {
    fn default() -> Self {
        Self::new(DiagnosticCollector::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Position;
    use crate::diagnostic::{error_codes, DiagnosticBuilder};

    #[test]
    fn test_renderer_human_readable() {
        let mut collector = DiagnosticCollector::new();
        let file_id = collector.register_file("let x = 10;".to_string(), "test.sha".to_string());

        let span = Span {
            start: Position { line: 1, column: 5 },
            end: Position { line: 1, column: 6 },
        };

        let diagnostic =
            DiagnosticBuilder::new(error_codes::SEM_UNDEFINED_VARIABLE, "variable not found")
                .primary_span(span)
                .file_id(file_id)
                .build();

        collector.emit(diagnostic);

        let renderer = DiagnosticRenderer::new(collector);
        let output = renderer.render_human_readable_to_string();
        assert!(output.contains("E20001"));
        assert!(output.contains("variable not found"));
    }

    #[test]
    fn test_renderer_json() {
        let mut collector = DiagnosticCollector::new();
        let diagnostic = Diagnostic::new(error_codes::SEM_UNDEFINED_VARIABLE, "test");
        collector.emit(diagnostic);

        let renderer = DiagnosticRenderer::new(collector).with_format(RenderFormat::Json);
        let output = renderer.render_json_to_string(false);
        assert!(output.contains("\"code\":\"E20001\""));
    }

    #[test]
    fn test_renderer_html() {
        let mut collector = DiagnosticCollector::new();
        let diagnostic = Diagnostic::new(error_codes::SEM_UNDEFINED_VARIABLE, "test");
        collector.emit(diagnostic);

        let renderer = DiagnosticRenderer::new(collector).with_format(RenderFormat::Html);
        let output = renderer.render_html_to_string();
        assert!(output.contains("<!DOCTYPE html>"));
        assert!(output.contains("E20001"));
    }

    /// C2 (D6): a const-evaluation diagnostic (E20013..E20017) must render
    /// its `[E200xx]` code in every CLI output format — never as a bare string.
    #[test]
    fn test_renderer_const_eval_codes_render_in_cli() {
        use crate::diagnostic::Diagnostic;
        for code in [13u16, 14, 15, 16, 17] {
            let expected = format!("E20{:03}", code);
            let mut human_collector = DiagnosticCollector::new();
            human_collector.emit(Diagnostic::new(
                crate::diagnostic::ErrorCode::type_error(code),
                "اختبار رسالة ثابتة",
            ));
            let human = DiagnosticRenderer::new(human_collector).render_human_readable_to_string();
            assert!(
                human.contains(&expected),
                "human render must show [{expected}]"
            );

            let mut json_collector = DiagnosticCollector::new();
            json_collector.emit(Diagnostic::new(
                crate::diagnostic::ErrorCode::type_error(code),
                "x",
            ));
            let json = DiagnosticRenderer::new(json_collector)
                .with_format(RenderFormat::Json)
                .render_json_to_string(false);
            assert!(json.contains(&expected), "JSON render must carry the code");
        }
    }
}
