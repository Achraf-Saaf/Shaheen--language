// P4/S4 controls 7–13 — CodeMirror LSP extension factories under jsdom.
// Prereg: docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md §2.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { JSDOM } from "jsdom";

const dom = new JSDOM("<!doctype html><html><body><div id='host'></div></body></html>", {
  pretendToBeVisual: true,
});
const win = dom.window;
for (const key of [
  "window", "document", "navigator", "Window", "HTMLElement", "Element", "Node",
  "MutationObserver", "DOMParser", "Range", "Selection",
]) {
  if (win[key] !== undefined) {
    Object.defineProperty(globalThis, key, { value: win[key], configurable: true, writable: true });
  }
}
globalThis.getComputedStyle = win.getComputedStyle.bind(win);
globalThis.requestAnimationFrame = win.requestAnimationFrame.bind(win);
globalThis.cancelAnimationFrame = win.cancelAnimationFrame.bind(win);
globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
globalThis.IntersectionObserver = class { observe() {} unobserve() {} disconnect() {} };
if (!win.Range.prototype.getClientRects) win.Range.prototype.getClientRects = () => [];
if (!win.Range.prototype.getBoundingClientRect) {
  win.Range.prototype.getBoundingClientRect = () => new win.DOMRect(0, 0, 0, 0);
}

const { EditorState, EditorSelection } = await import("@codemirror/state");
const { EditorView } = await import("@codemirror/view");
const { startCompletion, currentCompletions } = await import("@codemirror/autocomplete");

const { createShahinExtensions } = await import("../src/shahinCodeMirror.ts");
const {
  lspDocDiagnostics,
  lspHoverDom,
  extractHoverMarkup,
  markdownToSafeHtml,
  resolveLspBinding,
  lspHoverSource,
} = await import("../src/shahinLsp.ts");

const URI = "file:///ws/project/main.sha";

function fakeSession({ status = "ready", diagnostics = [], completion = null, hover = null } = {}) {
  const requests = [];
  return {
    status,
    requests,
    diagnosticsFor: () => diagnostics,
    request: async (command, args) => {
      requests.push({ command, args });
      if (command === "lsp_completion") return completion;
      if (command === "lsp_hover") return hover;
      return null;
    },
  };
}

function bindingFor(session) {
  return { session, getUri: () => URI };
}

function makeView(source, extensions = []) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const view = new EditorView({
    state: EditorState.create({ doc: source, extensions }),
    parent: host,
  });
  return view;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function typeAndComplete(view, text) {
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
  view.dispatch({ selection: EditorSelection.cursor(text.length) });
  assert.equal(startCompletion(view), true);
  await sleep(120);
  return currentCompletions(view.state);
}

const views = [];
function trackedView(source, lsp) {
  const view = makeView(source, createShahinExtensions({ lsp }));
  views.push(view);
  return view;
}

test("lint_utf16_range_on_arabic_emoji_line", () => {
  // Emoji BEFORE the identifier: UTF-16 offset of م is 3 (😀=2 + space=1),
  // code-point offset would be 2 — the mapping must use UTF-16.
  const source = "😀 مرحبا";
  const state = EditorState.create({ doc: source });
  const line = state.doc.line(1);
  const startChar = source.indexOf("مرحبا"); // UTF-16 index within the line
  const endChar = startChar + "مرحبا".length;
  const session = fakeSession({
    diagnostics: [
      {
        range: {
          start: { line: 0, character: startChar },
          end: { line: 0, character: endChar },
        },
        severity: 1,
        message: "unknown name",
      },
    ],
  });
  const result = lspDocDiagnostics(state.doc, bindingFor(session));
  assert.equal(result.length, 1);
  assert.equal(result[0].from, line.from + startChar);
  assert.equal(result[0].to, line.from + endChar);
  assert.equal(result[0].severity, "error");
});

test("lint_severity_mapping_and_empty_clears", () => {
  const state = EditorState.create({ doc: "aaaa bbbb cccc dddd" });
  const mk = (character, severity) => ({
    range: {
      start: { line: 0, character },
      end: { line: 0, character: character + 1 },
    },
    severity,
    message: `s${severity}`,
  });
  const session = fakeSession({
    diagnostics: [mk(0, 1), mk(5, 2), mk(10, 3), mk(15, 4)],
  });
  const result = lspDocDiagnostics(state.doc, bindingFor(session));
  assert.deepEqual(
    result.map((d) => d.severity),
    ["error", "warning", "info", "hint"],
  );
  const empty = fakeSession({ diagnostics: [] });
  assert.deepEqual(lspDocDiagnostics(state.doc, bindingFor(empty)), []);
  assert.deepEqual(lspDocDiagnostics(state.doc, undefined), []);
});

test("completion_lsp_replaces_local_when_ready", async () => {
  const session = fakeSession({
    status: "ready",
    completion: [{ label: "مرحبا_مستخدم", kind: 6, detail: "متغير" }],
  });
  const view = trackedView("", () => bindingFor(session));
  // Type a prefix the LOCAL lexicon answers ("دال" → "دالة") so the
  // suppression gate is actually exercised — a prefix local cannot
  // answer would let the mutation survive vacuously.
  const completions = await typeAndComplete(view, "دال");
  assert.ok(completions, "completion popup should open");
  const labels = completions.map((c) => c.label);
  assert.ok(labels.includes("مرحبا_مستخدم"), "LSP item must appear");
  assert.ok(!labels.includes("دالة"), "local keyword must be suppressed while ready");
  assert.ok(session.requests.some((r) => r.command === "lsp_completion"));
});

test("completion_local_fallback_when_not_ready", async () => {
  const session = fakeSession({ status: "stopped" });
  const view = trackedView("", () => bindingFor(session));
  const completions = await typeAndComplete(view, "دال");
  assert.ok(completions, "local completion should answer");
  assert.ok(
    completions.some((c) => c.label === "دالة"),
    "local lexicon must provide دالة when LSP is not ready",
  );
  assert.ok(
    !session.requests.some((r) => r.command === "lsp_completion"),
    "lsp_completion must not be requested while the session is not ready",
  );
});

test("completion_no_duplicates", async () => {
  const session = fakeSession({
    status: "ready",
    completion: [
      { label: "alp_one", kind: 6 },
      { label: "alp_two", kind: 6 },
    ],
  });
  const view = trackedView("", () => bindingFor(session));
  const completions = await typeAndComplete(view, "alp");
  assert.ok(completions);
  const labels = completions.map((c) => c.label);
  assert.deepEqual(new Set(labels), new Set(["alp_one", "alp_two"]));
});

test("hover_shows_type_and_sanitizes_html", () => {
  const payload = {
    contents: {
      kind: "markdown",
      value: "**متغير** من نوع `عدد` <img src=x onerror=alert(1)> <script>alert(2)</script>",
    },
  };
  const markup = extractHoverMarkup(payload);
  assert.ok(markup.includes("متغير"));
  const el = lspHoverDom(markup);
  assert.ok(el.innerHTML.includes("<strong>متغير</strong>"));
  assert.ok(el.innerHTML.includes("<code>عدد</code>"));
  assert.equal(el.querySelector("script"), null, "script tags must never reach the DOM");
  assert.equal(el.querySelector("img"), null, "img/onerror must never reach the DOM");
  assert.ok(el.textContent.includes("alert(1)"), "payload text stays visible as text");
  // markdownToSafeHtml escapes before applying the tiny subset.
  assert.equal(markdownToSafeHtml("<b>x</b>"), "&lt;b&gt;x&lt;/b&gt;");
});

test("hover_returns_null_without_session", () => {
  const view = makeView("دالة main() {}", [lspHoverSource(() => undefined)]);
  views.push(view);
  assert.equal(resolveLspBinding(view), undefined);
  assert.equal(view.state.doc.toString(), "دالة main() {}");
});

after(() => {
  for (const view of views) view.destroy();
  document.getElementById("host")?.remove();
  dom.window.close();
});
