// P4/S4 controls 1–6 — LspSession against a fake invoke/listen bus.
// Prereg: docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md §2.
import assert from "node:assert/strict";
import { test } from "node:test";

const { createLspSession } = await import("../src/lspSession.ts");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function makeHarness({ startResult = { state: "ready", latency_ms: 3 } } = {}) {
  const calls = [];
  const listeners = new Map();
  const invoke = async (command, args) => {
    calls.push({ command, args });
    if (command === "lsp_start") return startResult;
    if (command === "lsp_status") return { state: "ready", latency_ms: 3 };
    return null;
  };
  const listen = async (event, handler) => {
    if (!listeners.has(event)) listeners.set(event, []);
    listeners.get(event).push(handler);
    return () => {
      const list = listeners.get(event) ?? [];
      const i = list.indexOf(handler);
      if (i >= 0) list.splice(i, 1);
    };
  };
  const emit = (event, payload) => {
    for (const handler of listeners.get(event) ?? []) handler(payload);
  };
  return { calls, emit, invoke, listen };
}

function makeSession(harness, extra = {}) {
  return createLspSession({
    invoke: harness.invoke,
    listen: harness.listen,
    workspaceDir: "/ws/project",
    debounceMs: 25,
    ...extra,
  });
}

test("session_start_ready_and_status_events", async () => {
  const h = makeHarness({ startResult: { state: "starting", latency_ms: 1 } });
  const session = makeSession(h);
  const result = await session.start();
  assert.equal(result.state, "starting");
  assert.equal(session.status, "starting");
  const startCall = h.calls.find((c) => c.command === "lsp_start");
  assert.ok(startCall, "lsp_start must be invoked");
  assert.equal(startCall.args.workspaceDir, "/ws/project");
  h.emit("lsp://status", { state: "ready", latency_ms: 7 });
  assert.equal(session.status, "ready");
  assert.equal(session.lastLatencyMs, 7);
  session.dispose();
});

test("session_degraded_is_never_no_problems", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  await session.start();
  h.emit("lsp://status", { state: "degraded" });
  assert.equal(session.status, "degraded");
  await assert.rejects(() => session.request("lsp_hover", {}), /degraded/);
  session.dispose();
});

test("session_request_rejects_when_not_ready", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  const before = h.calls.length;
  await assert.rejects(() => session.request("lsp_completion", {}), /stopped/);
  assert.equal(h.calls.length, before, "no invoke may be sent while not ready");
  session.dispose();
});

test("session_open_change_close_payloads", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  await session.start();
  await session.openDocument("file:///ws/a.sha", "دالة main() {}");
  session.changeDocument("file:///ws/a.sha", "دالة main() { اطبع(1) }");
  await sleep(60);
  await session.closeDocument("file:///ws/a.sha");

  const open = h.calls.find((c) => c.command === "lsp_did_open");
  const change = h.calls.find((c) => c.command === "lsp_did_change");
  const close = h.calls.find((c) => c.command === "lsp_did_close");
  assert.deepEqual(open.args, { uri: "file:///ws/a.sha", text: "دالة main() {}" });
  assert.deepEqual(change.args, {
    uri: "file:///ws/a.sha",
    text: "دالة main() { اطبع(1) }",
  });
  assert.deepEqual(close.args, { uri: "file:///ws/a.sha" });
  session.dispose();
});

test("session_debounce_coalesces_rapid_edits", async () => {
  const h = makeHarness();
  const session = makeSession(h, { debounceMs: 30 });
  await session.start();
  const uri = "file:///ws/b.sha";
  for (let i = 1; i <= 5; i++) session.changeDocument(uri, `text-${i}`);
  await sleep(90);
  const changes = h.calls.filter((c) => c.command === "lsp_did_change");
  assert.equal(changes.length, 1, "rapid edits must coalesce into one didChange");
  assert.equal(changes[0].args.text, "text-5", "only the latest text is sent");
  session.dispose();
});

test("session_flush_changes_sends_pending_edit", async () => {
  const h = makeHarness();
  const session = makeSession(h, { debounceMs: 5000 });
  await session.start();
  session.changeDocument("file:///ws/c.sha", "pending");
  session.flushChanges();
  await sleep(30);
  const changes = h.calls.filter((c) => c.command === "lsp_did_change");
  assert.equal(changes.length, 1);
  assert.equal(changes[0].args.text, "pending");
  session.dispose();
});

test("session_diagnostics_stored_per_uri", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  await session.start();
  h.emit("lsp://diagnostics", {
    uri: "file:///ws/a.sha",
    diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 3 } }, message: "e-a", severity: 1 }],
  });
  h.emit("lsp://diagnostics", {
    uri: "file:///ws/b.sha",
    diagnostics: [{ range: { start: { line: 1, character: 0 }, end: { line: 1, character: 2 } }, message: "e-b", severity: 2 }],
  });
  assert.equal(session.diagnosticsFor("file:///ws/a.sha").length, 1);
  assert.equal(session.diagnosticsFor("file:///ws/a.sha")[0].message, "e-a");
  assert.equal(session.diagnosticsFor("file:///ws/b.sha")[0].message, "e-b");
  assert.equal(session.diagnosticsFor("file:///ws/none.sha").length, 0);
  // An empty publish clears that uri only.
  h.emit("lsp://diagnostics", { uri: "file:///ws/a.sha", diagnostics: [] });
  assert.equal(session.diagnosticsFor("file:///ws/a.sha").length, 0);
  assert.equal(session.diagnosticsFor("file:///ws/b.sha").length, 1);
  session.dispose();
});

test("session_onDiagnostics_fires_per_publish", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  await session.start();
  const seen = [];
  const off = session.onDiagnostics((uri) => seen.push(uri));
  h.emit("lsp://diagnostics", { uri: "file:///ws/a.sha", diagnostics: [] });
  h.emit("lsp://diagnostics", { uri: "file:///ws/b.sha", diagnostics: [] });
  off();
  h.emit("lsp://diagnostics", { uri: "file:///ws/c.sha", diagnostics: [] });
  assert.deepEqual(seen, ["file:///ws/a.sha", "file:///ws/b.sha"]);
  session.dispose();
});

// P4/S6B control — a doc-scoped request must never reach the sidecar
// ahead of the document ops already enqueued for that URI. Before the
// fix, `void openDocument(...)` + immediate `request(...)` invoked
// `lsp_symbols` while `lsp_did_open` was still in-flight; the
// in-memory server then failed documentSymbol and the outline stayed
// empty (measured live in the Tauri shell).
test("session_doc_ops_serialize_before_requests", async () => {
  const h = makeHarness();
  const session = makeSession(h);
  await session.start();
  const uri = "file:///ws/ord.sha";
  void session.openDocument(uri, "text");
  await session.request("lsp_symbols", { uri });
  const names = h.calls.map((c) => c.command);
  const openIdx = names.indexOf("lsp_did_open");
  const reqIdx = names.indexOf("lsp_symbols");
  assert.ok(openIdx >= 0, "did_open must be sent");
  assert.ok(reqIdx >= 0, "lsp_symbols must be sent");
  assert.ok(
    openIdx < reqIdx,
    `lsp_did_open must precede lsp_symbols, got order: ${names.join(",")}`,
  );
  // A second doc's ops must not be blocked by the first doc's queue.
  const other = "file:///ws/other.sha";
  void session.openDocument(other, "t2");
  await session.request("lsp_hover", { uri: other, position: { line: 0, character: 0 } });
  const otherIdx = h.calls.findIndex((c) => c.command === "lsp_did_open" && c.args.uri === other);
  const hoverIdx = h.calls.findIndex((c) => c.command === "lsp_hover");
  assert.ok(otherIdx >= 0 && otherIdx < hoverIdx, "per-URI ordering holds independently");
  session.dispose();
});
