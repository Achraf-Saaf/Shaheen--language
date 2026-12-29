// P4/S4 — M3 part 1: CodeMirror-facing LSP extension factories.
//
// Frozen contract: docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md §1.2.
// Everything here is a pure factory over an injected LspSession + getUri()
// so it is jsdom-testable without Tauri.

import { linter, lintGutter, forceLinting } from "@codemirror/lint";
import type { Diagnostic } from "@codemirror/lint";
import { hoverTooltip } from "@codemirror/view";
import type { Command, EditorView } from "@codemirror/view";
import { Facet } from "@codemirror/state";
import { snippetCompletion } from "@codemirror/autocomplete";
import type {
  Completion,
  CompletionContext,
  CompletionResult,
} from "@codemirror/autocomplete";
import type { LspSession, LspDiagnostic } from "./lspSession";

export type LspPosition = { line: number; character: number };
export type LspRange = { start: LspPosition; end: LspPosition };
export type LspLocation = { uri: string; range: LspRange };
export type LspTextEdit = { range: LspRange; newText: string };
export type WorkspaceEditChanges = Record<string, LspTextEdit[]>;

export type LspBinding = {
  session: LspSession;
  /** Workspace-relative path or file:/// URI — must match what the
   *  backend echoes in publishDiagnostics params.uri. */
  getUri: () => string;
  /** Cross-file go-to-definition hand-off (same-file stays in-editor). */
  navigate?: (uri: string, range: LspRange) => void;
  /** Resolves the new identifier for rename; null = cancel. */
  promptRename?: (current: string) => Promise<string | null>;
  /** User-facing status text (output panel). */
  notify?: (message: string) => void;
  /** WorkspaceEdit chunks for documents other than the open one. */
  applyFileEdits?: (uri: string, edits: LspTextEdit[]) => Promise<void>;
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

// ── M3.4 navigation: definition / references / rename ─────────────────────

/** Shared UTF-16 {line,character} → doc-offset mapper (same rule as
 *  diagnostics: doc.line(line+1).from + character, clamped). */
export function lspRangeToCm(
  doc: EditorView["state"]["doc"],
  range: LspRange,
): { from: number; to: number } {
  const startLine = doc.line(Math.min(range.start.line + 1, doc.lines));
  const endLine = doc.line(Math.min(range.end.line + 1, doc.lines));
  const from = Math.min(startLine.from + range.start.character, startLine.to);
  const rawTo = endLine.from + range.end.character;
  const to = Math.min(Math.max(rawTo, from), Math.max(endLine.to, from));
  return { from, to };
}

export function lspPositionAt(
  view: EditorView,
  pos: number,
): { line: number; character: number } {
  const line = view.state.doc.lineAt(pos);
  return { line: line.number - 1, character: pos - line.from };
}

function readyBinding(view: EditorView): LspBinding | undefined {
  const binding = resolveLspBinding(view);
  return binding && binding.session.status === "ready" ? binding : undefined;
}

/** Location | Location[] | LocationLink | null → normalized Location. */
export function parseLocation(result: unknown): LspLocation | null {
  if (result == null) return null;
  const first = Array.isArray(result) ? result[0] : result;
  if (first == null || typeof first !== "object") return null;
  const r = first as Record<string, unknown>;
  if (typeof r.uri === "string" && r.range != null) {
    return r as unknown as LspLocation;
  }
  // LocationLink shape: targetUri/targetRange (+ targetSelectionRange).
  if (typeof r.targetUri === "string" && r.targetRange != null) {
    const sel = (r.targetSelectionRange ?? r.targetRange) as LspRange;
    return { uri: r.targetUri, range: sel };
  }
  return null;
}

function selectLocation(view: EditorView, loc: LspLocation): boolean {
  const span = lspRangeToCm(view.state.doc, loc.range);
  view.dispatch({
    selection: { anchor: span.from, head: span.to },
    scrollIntoView: true,
  });
  return true;
}

/** F12 — go to definition. Same-file moves the cursor; cross-file is
 *  handed to binding.navigate (or reported via notify). */
export const lspGotoDefinition: Command = (view) => {
  const binding = readyBinding(view);
  if (!binding) return false;
  const uri = binding.getUri();
  const position = lspPositionAt(view, view.state.selection.main.head);
  void binding.session
    .request("lsp_definition", { uri, position })
    .then((result) => {
      const loc = parseLocation(result);
      if (!loc) {
        binding.notify?.("لا يوجد تعريف للرمز تحت المؤشر.");
        return;
      }
      if (loc.uri === uri) {
        selectLocation(view, loc);
      } else if (binding.navigate) {
        binding.navigate(loc.uri, loc.range);
      } else {
        binding.notify?.(`التعريف في ملف آخر: ${loc.uri}`);
      }
    })
    .catch((e) => binding.notify?.(`فشل الانتقال للتعريف: ${String(e)}`));
  return true;
};

/** Shift+F12 — find references. Reports the count and jumps to the
 *  first same-file location (peek-panel UI is a declared simplification). */
export const lspFindReferences: Command = (view) => {
  const binding = readyBinding(view);
  if (!binding) return false;
  const uri = binding.getUri();
  const position = lspPositionAt(view, view.state.selection.main.head);
  void binding.session
    .request("lsp_references", { uri, position })
    .then((result) => {
      const list = Array.isArray(result) ? (result as unknown[]) : [];
      const locations = list
        .map(parseLocation)
        .filter((l): l is LspLocation => l != null);
      if (locations.length === 0) {
        binding.notify?.("لا توجد مراجع للرمز تحت المؤشر.");
        return;
      }
      const sameFile = locations.find((l) => l.uri === uri);
      if (sameFile) selectLocation(view, sameFile);
      binding.notify?.(`عدد المراجع: ${locations.length}`);
    })
    .catch((e) => binding.notify?.(`فشل البحث عن المراجع: ${String(e)}`));
  return true;
};

function wordRangeAt(view: EditorView, pos: number): { from: number; to: number; text: string } | null {
  const line = view.state.doc.lineAt(pos);
  const text = line.text;
  const offset = pos - line.from;
  const isWord = (ch: string) => /[\p{L}\p{M}\p{N}_]/u.test(ch);
  let start = offset;
  let end = offset;
  while (start > 0 && isWord(text[start - 1])) start--;
  while (end < text.length && isWord(text[end])) end++;
  if (start === end) return null;
  const from = line.from + start;
  const to = line.from + end;
  return { from, to, text: view.state.doc.sliceString(from, to) };
}

/** F2 — rename. promptRename(null) cancels with zero requests; the
 *  WorkspaceEdit for the open document is applied as ONE transaction
 *  (single undo); other URIs go to binding.applyFileEdits. */
export const lspRenameSymbol: Command = (view) => {
  const binding = readyBinding(view);
  if (!binding) return false;
  const word = wordRangeAt(view, view.state.selection.main.head);
  if (!word || !binding.promptRename) {
    binding?.notify?.("ضع المؤشر على اسم قابل لإعادة التسمية.");
    return true;
  }
  const uri = binding.getUri();
  const position = lspPositionAt(view, view.state.selection.main.head);
  void (async () => {
    // P4/S6: server-side prepareRename is the authority on whether this
    // position is renameable — checked BEFORE prompting (fail-closed:
    // null result or request error both abort with zero prompts/requests).
    let prefill = word.text;
    try {
      const prep = await binding.session.request<
        { range?: LspRange } | LspRange | null
      >("lsp_prepare_rename", { uri, position });
      const prepRange =
        prep != null && typeof prep === "object" && "range" in prep
          ? (prep as { range?: LspRange }).range
          : (prep as LspRange | null);
      if (prep == null || prepRange == null || prepRange.start == null) {
        binding.notify?.("لا يمكن إعادة تسمية هذا الرمز.");
        return;
      }
      const span = lspRangeToCm(view.state.doc, prepRange);
      view.dispatch({
        selection: { anchor: span.from, head: span.to },
        scrollIntoView: true,
      });
      const sliced = view.state.doc.sliceString(span.from, span.to);
      if (sliced) prefill = sliced;
    } catch (e) {
      binding.notify?.(`فشل فحص إعادة التسمية: ${String(e)}`);
      return;
    }
    const newName = await binding.promptRename!(prefill);
    if (newName == null || newName === "") return; // cancel: nothing sent
    const result = await binding.session.request<{
      changes?: WorkspaceEditChanges;
    } | null>("lsp_rename", { uri, position, newName });
    const changes = result?.changes;
    if (!changes) {
      binding.notify?.("لا يمكن إعادة تسمية هذا الرمز.");
      return;
    }
    const doc = view.state.doc;
    const own = changes[uri] ?? [];
    const others = Object.entries(changes).filter(([u]) => u !== uri);
    if (own.length > 0) {
      // One transaction: all edits at once → single undo restores all.
      const specs = own
        .map((edit) => {
          const span = lspRangeToCm(doc, edit.range);
          return { from: span.from, to: span.to, insert: edit.newText };
        })
        .sort((a, b) => a.from - b.from || a.to - b.to);
      view.dispatch({
        changes: specs,
        selection: { anchor: specs[0].from + specs[0].insert.length },
        scrollIntoView: true,
      });
    }
    for (const [otherUri, edits] of others) {
      if (binding.applyFileEdits) {
        void binding.applyFileEdits(otherUri, edits).catch((e) =>
          binding.notify?.(`فشل تطبيق إعادة التسمية في ${otherUri}: ${String(e)}`),
        );
      } else {
        binding.notify?.(`إعادة التسمية تشمل ملفات أخرى: ${otherUri}`);
      }
    }
    if (own.length === 0 && others.length === 0) {
      binding.notify?.("لم يُرجع الخادم أي تعديلات.");
    }
  })().catch((e) => binding.notify?.(`فشلت إعادة التسمية: ${String(e)}`));
  return true;
};

// ── M3.5 outline: document symbols ────────────────────────────────────────

export type SymbolKindName =
  | "File" | "Module" | "Namespace" | "Package" | "Class" | "Method"
  | "Property" | "Field" | "Constructor" | "Enum" | "Interface"
  | "Function" | "Variable" | "Constant" | "String" | "Number"
  | "Boolean" | "Array" | "Object" | "Key" | "Null" | "EnumMember"
  | "Struct" | "Event" | "Operator" | "TypeParameter";

const LSP_SYMBOL_KIND: Record<number, SymbolKindName> = {
  1: "File", 2: "Module", 3: "Namespace", 4: "Package", 5: "Class",
  6: "Method", 7: "Property", 8: "Field", 9: "Constructor", 10: "Enum",
  11: "Interface", 12: "Function", 13: "Variable", 14: "Constant",
  15: "String", 16: "Number", 17: "Boolean", 18: "Array", 19: "Object",
  20: "Key", 21: "Null", 22: "EnumMember", 23: "Struct", 24: "Event",
  25: "Operator", 26: "TypeParameter",
};

type RawDocumentSymbol = {
  name?: string;
  kind?: number;
  detail?: string;
  range?: LspRange;
  selectionRange?: LspRange;
  /** SymbolInformation shape: flat list, position in location.range. */
  location?: { uri?: string; range?: LspRange };
  children?: RawDocumentSymbol[];
};

export type OutlineRow = {
  name: string;
  kind: SymbolKindName;
  /** 1-based line of selectionRange (what a click jumps to). */
  line: number;
  /** UTF-16 character offset within that line. */
  character: number;
  depth: number;
};

/** Nested DocumentSymbol[] → flat outline rows (pre-order, depth-first). */
export function flattenSymbols(symbols: unknown): OutlineRow[] {
  const rows: OutlineRow[] = [];
  const walk = (list: unknown, depth: number) => {
    if (!Array.isArray(list)) return;
    for (const s of list as RawDocumentSymbol[]) {
      if (!s || typeof s.name !== "string" || !s.name) continue;
      const sel = s.selectionRange ?? s.range ?? s.location?.range;
      const line = sel?.start.line ?? 0;
      rows.push({
        name: s.name,
        kind: LSP_SYMBOL_KIND[s.kind ?? 0] ?? "Variable",
        line: line + 1,
        character: sel?.start.character ?? 0,
        depth,
      });
      walk(s.children, depth + 1);
    }
  };
  walk(symbols, 0);
  return rows;
}

/** Apply LSP TextEdits to a whole file's text (UTF-16 offsets, same
 *  line/character rule as the editor). Pure — used for cross-file
 *  WorkspaceEdit chunks via read→apply→save. */
export function applyTextEditsToString(content: string, edits: LspTextEdit[]): string {
  const lineStarts: number[] = [0];
  for (let i = 0; i < content.length; i++) {
    if (content.charCodeAt(i) === 10) lineStarts.push(i + 1);
  }
  const offset = (p: LspPosition): number => {
    const start = lineStarts[Math.min(p.line, lineStarts.length - 1)] ?? 0;
    return Math.min(start + p.character, content.length);
  };
  const specs = edits
    .map((e) => ({ from: offset(e.range.start), to: offset(e.range.end), insert: e.newText }))
    .sort((a, b) => b.from - a.from || b.to - a.to);
  let out = content;
  for (const e of specs) {
    out = out.slice(0, e.from) + e.insert + out.slice(e.to);
  }
  return out;
}

// ── M3.6 status text ──────────────────────────────────────────────────────

export type LspUiStatus = "stopped" | "starting" | "ready" | "degraded" | "browser";

/** Status-bar wording. Anything ≠ ready says analysis is unavailable —
 *  never a clean bill (prereg control 10). */
export function lspStatusText(status: LspUiStatus): {
  label: string;
  unavailable: boolean;
} {
  switch (status) {
    case "ready":
      return { label: "LSP: جاهز", unavailable: false };
    case "starting":
      return { label: "LSP: قيد البدء — التحليل غير متاح", unavailable: true };
    case "degraded":
      return { label: "LSP: متدهور — التحليل غير متاح", unavailable: true };
    case "browser":
      return { label: "LSP: وضع المعاينة — التحليل غير متاح", unavailable: true };
    default:
      return { label: "LSP: متوقف — التحليل غير متاح", unavailable: true };
  }
}
