// P4/S5 controls — navigation (M3.4), outline (M3.5), status (M3.6).
// Prereg: docs/compiler/AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md §1.4.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { JSDOM } from "jsdom";

const dom = new JSDOM("<!doctype html><html><body></body></html>", {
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
const { undo } = await import("@codemirror/commands");
const { createShahinExtensions } = await import("../src/shahinCodeMirror.ts");
const {
  lspGotoDefinition,
  lspFindReferences,
  lspRenameSymbol,
  flattenSymbols,
  lspStatusText,
  applyTextEditsToString,
  lspRangeToCm,
} = await import("../src/shahinLsp.ts");

const URI = "file:///ws/project/main.sha";
const OTHER_URI = "file:///ws/project/other.sha";

function fakeSession({ status = "ready", responses = {} } = {}) {
  const requests = [];
  return {
    status,
    requests,
    diagnosticsFor: () => [],
    request: async (command, args) => {
      requests.push({ command, args });
      const key = `${command}`;
      if (key in responses) {
        const v = responses[key];
        return typeof v === "function" ? v(args) : v;
      }
      return null;
    },
  };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function makeView(source, binding) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  return new EditorView({
    state: EditorState.create({
      doc: source,
      extensions: createShahinExtensions({ lsp: binding ? () => binding : undefined }),
    }),
    parent: host,
  });
}

const views = [];
function tracked(source, binding) {
  const v = makeView(source, binding);
  views.push(v);
  return v;
}

function loc(uri, startLine, startChar, endLine, endChar) {
  return { uri, range: { start: { line: startLine, character: startChar }, end: { line: endLine, character: endChar } } };
}

test("nav_goto_definition_same_file_moves_cursor", async () => {
  const session = fakeSession({
    responses: { lsp_definition: loc(URI, 2, 4, 2, 10) },
  });
  const binding = { session, getUri: () => URI };
  const view = tracked("دالة alfa() {}\nدالة beta() {}\nمتغير gamma = alfa()\n", binding);
  // cursor inside alfa usage on line 3 (metavar gamma = alfa)
  const pos = view.state.doc.line(3).from + 14;
  view.dispatch({ selection: EditorSelection.cursor(pos) });
  assert.equal(lspGotoDefinition(view), true);
  await sleep(30);
  assert.deepEqual(session.requests[0].args.position, { line: 2, character: 14 });
  const sel = view.state.selection.main;
  assert.equal(sel.head, view.state.doc.line(3).from + 10, "head at range end");
  assert.equal(sel.anchor, view.state.doc.line(3).from + 4, "anchor at range start");
});

test("nav_goto_definition_cross_file_calls_binding", async () => {
  const navigated = [];
  const session = fakeSession({
    responses: { lsp_definition: loc(OTHER_URI, 0, 0, 0, 5) },
  });
  const binding = {
    session,
    getUri: () => URI,
    navigate: (uri, range) => navigated.push({ uri, range }),
  };
  const view = tracked("دالة alfa() {}\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(5) });
  assert.equal(lspGotoDefinition(view), true);
  await sleep(30);
  assert.equal(navigated.length, 1);
  assert.equal(navigated[0].uri, OTHER_URI);
});

test("nav_references_reports_and_selects", async () => {
  const notices = [];
  const session = fakeSession({
    responses: {
      lsp_references: [
        loc(URI, 0, 0, 0, 4),
        loc(URI, 2, 8, 2, 12),
        loc(OTHER_URI, 1, 0, 1, 4),
      ],
    },
  });
  const binding = { session, getUri: () => URI, notify: (m) => notices.push(m) };
  const view = tracked("alfa one\nbeta alfa two\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(1) });
  assert.equal(lspFindReferences(view), true);
  await sleep(30);
  assert.ok(notices.some((m) => m.includes("3")), "count reported");
  // first same-file location selected (line 1 chars 0-4, head at end)
  assert.equal(view.state.selection.main.head, view.state.doc.line(1).from + 4);
});

const PREP_RANGE = { start: { line: 0, character: 0 }, end: { line: 0, character: 4 } };

test("nav_rename_applies_workspace_edit_atomically", async () => {
  const session = fakeSession({
    responses: {
      lsp_prepare_rename: PREP_RANGE,
      lsp_rename: {
        changes: {
          [URI]: [
            { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 4 } }, newText: "جديد" },
            { range: { start: { line: 1, character: 5 }, end: { line: 1, character: 9 } }, newText: "جديد" },
          ],
        },
      },
    },
  });
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async () => "جديد",
  };
  const source = "alfa one\nbeta alfa two\n";
  const view = tracked(source, binding);
  view.dispatch({ selection: EditorSelection.cursor(1) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(40);
  assert.equal(session.requests[0].command, "lsp_prepare_rename");
  assert.equal(session.requests[1].command, "lsp_rename");
  assert.equal(session.requests[1].args.newName, "جديد");
  const after = view.state.doc.toString();
  assert.ok(after.includes("جديد"), "rename applied");
  assert.ok(!after.includes("alfa"), "old name gone");
  // Single undo restores EVERYTHING (one transaction).
  assert.equal(undo(view), true);
  assert.equal(view.state.doc.toString(), source, "one undo restores the whole rename");
});

test("nav_rename_cancel_sends_nothing", async () => {
  const session = fakeSession({ responses: { lsp_prepare_rename: PREP_RANGE } });
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async () => null,
  };
  const view = tracked("دالة alfa() {}\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(8) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(30);
  assert.equal(
    session.requests.filter((r) => r.command === "lsp_rename").length,
    0,
    "no rename request on cancel",
  );
  assert.equal(view.state.doc.toString(), "دالة alfa() {}\n");
});

test("nav_rename_cross_file_uses_apply_file_edits", async () => {
  const applied = [];
  const session = fakeSession({
    responses: {
      lsp_prepare_rename: PREP_RANGE,
      lsp_rename: {
        changes: {
          [URI]: [
            { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 4 } }, newText: "جديد" },
          ],
          [OTHER_URI]: [
            { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 4 } }, newText: "جديد" },
          ],
        },
      },
    },
  });
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async () => "جديد",
    applyFileEdits: async (uri, edits) => applied.push({ uri, edits }),
  };
  const view = tracked("alfa one\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(1) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(40);
  assert.equal(applied.length, 1);
  assert.equal(applied[0].uri, OTHER_URI);
  assert.equal(applied[0].edits.length, 1);
  assert.ok(view.state.doc.toString().includes("جديد"));
});

test("nav_commands_noop_when_not_ready", async () => {
  for (const status of ["stopped", "degraded", "starting"]) {
    const session = fakeSession({ status });
    const binding = { session, getUri: () => URI, promptRename: async () => "x" };
    const view = tracked("دالة alfa() {}\n", binding);
    assert.equal(lspGotoDefinition(view), false, `gotoDefinition ${status}`);
    assert.equal(lspFindReferences(view), false, `references ${status}`);
    assert.equal(lspRenameSymbol(view), false, `rename ${status}`);
    await sleep(10);
    assert.equal(session.requests.length, 0);
    view.destroy();
    views.pop();
  }
});

test("outline_flattens_nested_symbols", () => {
  const nested = [
    {
      name: "main",
      kind: 12,
      selectionRange: { start: { line: 0, character: 6 }, end: { line: 0, character: 10 } },
      range: { start: { line: 0, character: 0 }, end: { line: 5, character: 0 } },
      children: [
        {
          name: "helper",
          kind: 12,
          selectionRange: { start: { line: 2, character: 6 }, end: { line: 2, character: 12 } },
        },
      ],
    },
    { name: "الدالة", kind: 12, selectionRange: { start: { line: 7, character: 0 }, end: { line: 7, character: 3 } } },
    { name: "دالة", kind: 12, selectionRange: { start: { line: 8, character: 0 }, end: { line: 8, character: 3 } } },
    { name: "داله", kind: 12, selectionRange: { start: { line: 9, character: 0 }, end: { line: 9, character: 3 } } },
  ];
  const rows = flattenSymbols(nested);
  assert.equal(rows.length, 5);
  assert.deepEqual(rows.map((r) => r.name), ["main", "helper", "الدالة", "دالة", "داله"]);
  assert.deepEqual(rows.map((r) => r.depth), [0, 1, 0, 0, 0]);
  assert.equal(rows[1].line, 3);
  assert.equal(rows[1].character, 6);
  assert.equal(rows[0].kind, "Function");
  // SymbolInformation[] shape (flat, no children) also works.
  const flat = flattenSymbols([{ name: "x", kind: 13, location: { uri: URI, range: { start: { line: 4, character: 1 }, end: { line: 4, character: 2 } } } }]);
  assert.equal(flat.length, 1);
  assert.equal(flat[0].line, 5);
});

test("status_onStatus_fires_on_transitions", async () => {
  const { createLspSession } = await import("../src/lspSession.ts");
  const listeners = new Map();
  const session = createLspSession({
    invoke: async (cmd) => (cmd === "lsp_start" ? { state: "starting" } : null),
    listen: async (event, handler) => {
      listeners.set(event, handler);
      return () => {};
    },
    workspaceDir: "/ws",
    debounceMs: 5,
  });
  const seen = [];
  const off = session.onStatus((ev) => seen.push(ev.state));
  await session.start();
  listeners.get("lsp://status")({ state: "ready", latency_ms: 4 });
  listeners.get("lsp://status")({ state: "degraded" });
  off();
  listeners.get("lsp://status")({ state: "ready" });
  assert.deepEqual(seen, ["starting", "ready", "degraded"]);
  session.dispose();
});

test("status_bar_never_says_no_problems", () => {
  assert.equal(lspStatusText("ready").unavailable, false);
  for (const s of ["stopped", "starting", "degraded", "browser"]) {
    const t = lspStatusText(s);
    assert.equal(t.unavailable, true, `${s} must be unavailable`);
    assert.ok(t.label.includes("غير متاح"), `${s} must say analysis unavailable`);
  }
});

test("applyTextEditsToString_offsets", () => {
  const content = "aaa\nbbb\nccc";
  const edits = [
    { range: { start: { line: 1, character: 1 }, end: { line: 1, character: 2 } }, newText: "X" },
    { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, newText: "Y" },
  ];
  assert.equal(applyTextEditsToString(content, edits), "Yaa\nbXb\nccc");
  // lspRangeToCm sanity on a real doc
  const state = EditorState.create({ doc: "0123456789" });
  assert.deepEqual(lspRangeToCm(state.doc, { start: { line: 0, character: 2 }, end: { line: 0, character: 5 } }), { from: 2, to: 5 });
});

// ── P4/S6: prepareRename pre-check ──────────────────────────────────────

test("nav_rename_prepare_null_aborts_before_prompt", async () => {
  let prompted = 0;
  const session = fakeSession({ responses: { lsp_prepare_rename: null } });
  const notices = [];
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async () => {
      prompted++;
      return "x";
    },
    notify: (m) => notices.push(m),
  };
  const view = tracked("دالة alfa() {}\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(8) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(30);
  assert.equal(prompted, 0, "prompt must not fire when prepare says null");
  assert.equal(
    session.requests.filter((r) => r.command === "lsp_rename").length,
    0,
  );
  assert.ok(notices.some((m) => m.includes("لا يمكن إعادة تسمية")));
});

test("nav_rename_prepare_range_selects_and_prefills", async () => {
  const seen = [];
  const session = fakeSession({
    responses: {
      // authoritative token range differs from the cursor word
      lsp_prepare_rename: {
        start: { line: 0, character: 3 },
        end: { line: 0, character: 7 },
      },
      lsp_rename: { changes: {} },
    },
  });
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async (current) => {
      seen.push(current);
      return null; // cancel after prefill observed
    },
  };
  const view = tracked("xx alfa yy\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(7) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(30);
  assert.deepEqual(seen, ["alfa"], "prefill is the prepare range text");
  const sel = view.state.selection.main;
  assert.equal(sel.head, 7);
  assert.equal(sel.anchor, 3);
});

test("nav_rename_prepare_error_aborts", async () => {
  let prompted = 0;
  const session = fakeSession({});
  session.request = async (command) => {
    session.requests.push({ command });
    if (command === "lsp_prepare_rename") throw new Error("sidecar gone");
    return null;
  };
  const notices = [];
  const binding = {
    session,
    getUri: () => URI,
    promptRename: async () => {
      prompted++;
      return "x";
    },
    notify: (m) => notices.push(m),
  };
  const view = tracked("دالة alfa() {}\n", binding);
  view.dispatch({ selection: EditorSelection.cursor(8) });
  assert.equal(lspRenameSymbol(view), true);
  await sleep(30);
  assert.equal(prompted, 0);
  assert.equal(
    session.requests.filter((r) => r.command === "lsp_rename").length,
    0,
  );
  assert.ok(notices.some((m) => m.includes("فشل فحص إعادة التسمية")));
});

after(() => {
  for (const view of views) view.destroy();
  dom.window.close();
});
