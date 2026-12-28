// P4/S4 — M3 part 1: CodeMirror-facing LSP extension factories.
//
// Frozen contract: docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md §1.2.
// Everything here is a pure factory over an injected LspSession + getUri()
// so it is jsdom-testable without Tauri.

import { linter, lintGutter, forceLinting } from "@codemirror/lint";
import type { Diagnostic } from "@codemirror/lint";
import { hoverTooltip } from "@codemirror/view";
import type { EditorView } from "@codemirror/view";
import { Facet } from "@codemirror/state";
import { snippetCompletion } from "@codemirror/autocomplete";
import type {
  Completion,
  CompletionContext,
  CompletionResult,
} from "@codemirror/autocomplete";
import type { LspSession, LspDiagnostic } from "./lspSession";

export type LspBinding = {
  session: LspSession;
  /** Workspace-relative path or file:/// URI — must match what the
   *  backend echoes in publishDiagnostics params.uri. */
  getUri: () => string;
};

/** The session is created asynchronously (after `lsp_start` resolves),
 *  so every factory resolves the binding lazily per call instead of
 *  capturing it once at extension-build time. */
export type LspBindingSource = () => LspBinding | undefined;

/** Facet carrying the resolver so commands/lint/hover see the live
 *  binding even though extensions were built before the session existed. */
export const lspBindingFacet = Facet.define<
  LspBindingSource | undefined,
  LspBindingSource | undefined
>({
  combine: (values) => values[0],
});

export function resolveLspBinding(view: EditorView): LspBinding | undefined {
  return view.state.facet(lspBindingFacet)?.();
}

// ── markdown → sanitized HTML ─────────────────────────────────────────────
// Escape FIRST, then apply a tiny markdown subset. Raw HTML can never
// reach the DOM (prereg §1.2 M3.3).

export function markdownToSafeHtml(markdown: string): string {
  const escaped = markdown
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
  return escaped
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\r?\n/g, "<br>");
}

/** Strip markup to plain text for completion `info`/tooltips. */
export function markupToPlain(markup: unknown): string | null {
  if (markup == null) return null;
  if (typeof markup === "string") return markup;
  if (Array.isArray(markup)) {
    const parts = markup.map(markupToPlain).filter((p): p is string => p != null);
    return parts.length ? parts.join("\n") : null;
  }
  const m = markup as { kind?: string; value?: unknown; language?: string };
  if (typeof m.value === "string") {
    // fenced code block marker in MarkedString objects
    return m.language ? `${m.language}\n${m.value}` : m.value;
  }
  return null;
}

// ── M3.1 diagnostics → lint gutter ────────────────────────────────────────

const SEVERITY: Record<number, Diagnostic["severity"]> = {
  1: "error",
  2: "warning",
  3: "info",
  4: "hint",
};

function diagToCm(doc: EditorView["state"]["doc"], d: LspDiagnostic): Diagnostic | null {
  const startLine = Math.min(d.range.start.line + 1, doc.lines);
  const endLine = Math.min(d.range.end.line + 1, doc.lines);
  const lineFrom = doc.line(startLine);
  const lineTo = doc.line(endLine);
  const from = Math.min(lineFrom.from + d.range.start.character, lineFrom.to);
  const rawTo = lineTo.from + d.range.end.character;
  const to = Math.min(Math.max(rawTo, from), lineTo.to);
  if (from === to && d.range.start.line === d.range.end.line) {
    // Zero-width ranges underline nothing; widen to the line end so the
    // marker is still visible (LSP allows empty ranges for file-level notes).
    return {
      from,
      to: Math.min(lineFrom.to + 1, doc.length),
      severity: SEVERITY[d.severity ?? 1] ?? "warning",
      message: d.message,
    };
  }
  return {
    from,
    to,
    severity: SEVERITY[d.severity ?? 1] ?? "warning",
    message: d.message + (d.code != null ? ` [${d.code}]` : ""),
  };
}

/**
 * Lint gutter + underline source fed by the session's publishDiagnostics
 * store. Re-lints whenever CM asks; `refreshLspLint` forces a pass when
 * new diagnostics arrive without a doc change.
 */
/** Pure mapping: session diagnostics → CM diagnostics for a doc.
 *  Exported so tests can assert UTF-16 offsets without a live view. */
export function lspDocDiagnostics(
  doc: EditorView["state"]["doc"],
  binding: LspBinding | undefined,
): Diagnostic[] {
  if (!binding) return [];
  return sessionDiagnostics(binding)
    .map((d) => diagToCm(doc, d))
    .filter((d): d is Diagnostic => d != null);
}

export function lspLintExtensions(getBinding: LspBindingSource) {
  const source = (view: EditorView): Diagnostic[] =>
    lspDocDiagnostics(view.state.doc, getBinding());
  return [lintGutter(), linter(source, { delay: 0 })];
}

function sessionDiagnostics(binding: LspBinding): readonly LspDiagnostic[] {
  return binding.session.diagnosticsFor(binding.getUri());
}

/** Call when publishDiagnostics arrives so the gutter repaints without
 *  waiting for the next edit. */
export function refreshLspLint(view: EditorView | null) {
  if (view) forceLinting(view);
}

// ── M3.2 completion ───────────────────────────────────────────────────────

const LSP_KIND: Record<number, string> = {
  1: "keyword", 2: "function", 3: "method", 4: "constructor", 5: "type",
  6: "variable", 7: "class", 8: "interface", 9: "module", 10: "property",
  11: "unit", 12: "value", 13: "enum", 14: "keyword", 15: "snippet",
  16: "color", 17: "file", 18: "reference", 19: "folder", 20: "enumMember",
  21: "constant", 22: "struct", 23: "event", 24: "operator",
  25: "typeParameter",
};

type LspCompletionItem = {
  label: string | { label: string; description?: string; detail?: string };
  kind?: number;
  detail?: string;
  documentation?: unknown;
  insertText?: string;
  insertTextFormat?: number;
  textEdit?: {
    range: {
      start: { line: number; character: number };
      end: { line: number; character: number };
    };
    newText: string;
  };
  filterText?: string;
  sortText?: string;
};

function toCmCompletion(
  item: LspCompletionItem,
  doc: EditorView["state"]["doc"],
): Completion | null {
  const label = typeof item.label === "string" ? item.label : item.label?.label;
  if (!label) return null;
  const info = item.documentation != null ? markupToPlain(item.documentation) : item.detail;

  // textEdit wins over insertText/label for the applied text.
  let applyText = item.insertText ?? label;
  let editRange: { from: number; to: number } | undefined;
  if (item.textEdit) {
    const { start, end } = item.textEdit.range;
    const fromLine = doc.line(Math.min(start.line + 1, doc.lines));
    const toLine = doc.line(Math.min(end.line + 1, doc.lines));
    editRange = {
      from: Math.min(fromLine.from + start.character, fromLine.to),
      to: Math.min(toLine.from + end.character, toLine.to),
    };
    applyText = item.textEdit.newText;
  }

  const base: Completion = {
    label,
    type: LSP_KIND[item.kind ?? 0] ?? "variable",
    detail: item.detail,
    info: info ?? undefined,
  };
  if (editRange) {
    const { from, to } = editRange;
    base.apply = (view) => {
      view.dispatch(
        view.state.update({
          changes: { from, to, insert: applyText },
          selection: { anchor: from + applyText.length },
          scrollIntoView: true,
        }),
      );
    };
  } else {
    base.apply = applyText;
  }
  // Snippets only when the server says so (insertTextFormat 2 = Snippet),
  // and only for plain word-range inserts (a textEdit range is applied
  // verbatim — snippet syntax inside it is not interpreted).
  if (!editRange && item.insertTextFormat === 2) {
    return snippetCompletion(applyText, base);
  }
  return base;
}

/**
 * LSP completion source. Returns null unless the session is ready — the
 * caller's local lexicon source is the fallback (prereg §1.2 M3.2).
 */
export function lspCompletionSource(getBinding: LspBindingSource) {
  return async (context: CompletionContext): Promise<CompletionResult | null> => {
    const binding = getBinding();
    if (!binding || binding.session.status !== "ready") return null;
    const word = context.matchBefore(/[\p{L}\p{M}\p{N}_]*/u);
    if (!word || (word.from === word.to && !context.explicit)) return null;
    const line = context.state.doc.lineAt(word.from);
    try {
      const result = await binding.session.request<
        LspCompletionItem[] | { items?: LspCompletionItem[] } | null
      >("lsp_completion", {
        uri: binding.getUri(),
        position: {
          line: line.number - 1,
          character: word.from - line.from,
        },
      });
      if (result == null) return null;
      const items = Array.isArray(result) ? result : result.items ?? [];
      const options = items
        .map((item) => toCmCompletion(item, context.state.doc))
        .filter((c): c is Completion => c != null);
      return { from: word.from, options, filter: false };
    } catch {
      return null;
    }
  };
}

// ── M3.3 hover ────────────────────────────────────────────────────────────

/** Extract displayable markup from an LSP hover result. */
export function extractHoverMarkup(result: unknown): string | null {
  if (result == null) return null;
  const r = result as {
    contents?: unknown;
    value?: unknown;
    kind?: string;
  };
  const contents = r.contents ?? result;
  return markupToPlain(contents);
}

/** Build the sanitized hover DOM for a markup payload — the single
 *  place raw server text can reach the page, always escaped first. */
export function lspHoverDom(markup: string): HTMLElement {
  const dom = document.createElement("div");
  dom.className = "cm-shahin-hover";
  dom.innerHTML = markdownToSafeHtml(markup);
  return dom;
}

export function lspHoverSource(getBinding: LspBindingSource) {
  return hoverTooltip(async (view, pos) => {
    const binding = getBinding();
    if (!binding || binding.session.status !== "ready") return null;
    const line = view.state.doc.lineAt(pos);
    let result: unknown;
    try {
      result = await binding.session.request("lsp_hover", {
        uri: binding.getUri(),
        position: { line: line.number - 1, character: pos - line.from },
      });
    } catch {
      return null;
    }
    const markup = extractHoverMarkup(result);
    if (!markup) return null;
    return {
      pos,
      end: pos,
      create() {
        return { dom: lspHoverDom(markup) };
      },
    };
  });
}
