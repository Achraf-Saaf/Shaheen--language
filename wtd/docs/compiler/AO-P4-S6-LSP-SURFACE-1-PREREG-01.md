# AO-P4-S6 — LSP surface expansion 1: prepareRename end-to-end — PREREGISTRATION

**Date:** 2026-12-29 · **Status:** FROZEN before any production change
**Slice:** P4/S6 — closes the prepareRename gap declared in
`AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md` §4 ("no `lsp_prepare_rename`
command"). The backend (`symbols::prepare_rename`,
`handle_prepare_rename`, dispatcher arm) and its probes
(`tests/dx7_rename_probes.rs`, `p4_s1` contract) already exist; what
is missing is (a) honest capability advertisement, (b) the Tauri
transport command, and (c) the frontend pre-check.

## 0. Baseline (measured before freeze)

- `src/lsp_server.rs:58` advertises `rename_provider:
  OneOf::Left(true)` — a strict client cannot know prepareRename is
  available even though `textDocument/prepareRename` is dispatched
  (`:790`) and implemented (`handle_prepare_rename:228`).
- `lsp_types 0.95.1` `RenameOptions{prepare_provider, …}` serializes
  as `{ "prepareProvider": true }` under `renameProvider`.
- `handle_prepare_rename` returns
  `PrepareRenameResponse::Range(Range)` (UTF-16) or `null`; it never
  returns `RangeWithPlaceholder`.
- `LspManager` (`shahin_ide/src-tauri/src/lsp_client.rs`) exposes
  `completion/hover/definition/references/rename/symbols` via
  `doc_request`; no `prepare_rename`.
- `lib.rs` registers 12 `lsp_*` commands; no `lsp_prepare_rename`.
- `lspRenameSymbol` (S5) reads the word under the cursor and prompts
  immediately — no server-side renameability pre-check.
- Baseline gates green at freeze: `npm test` 71/71, `tsc && vite
  build` green, `npm run test:tauri` 26+14, `p4_s1` contract 19/19,
  `dx7_rename_probes` green.

## 1. Frozen contract

### 1.1 Compiler (`src/lsp_server.rs`)

- `rename_provider` becomes
  `OneOf::Right(RenameOptions { prepare_provider: Some(true),
  work_done_progress_options: Default::default() })`.
  Serialized capability: `"renameProvider": { "prepareProvider":
  true }`. No other capability changes.

### 1.2 Transport (`shahin_ide/src-tauri`)

- `LspManager::prepare_rename(uri_or_path, position)` →
  `doc_request(uri, "textDocument/prepareRename", {"position": …})`.
- `#[tauri::command] lsp_prepare_rename(state, uri, position)` →
  `lsp_blocking(m.prepare_rename(&uri, position))`; registered in
  `generate_handler!`. Same containment/ready rules as every
  `lsp_*` document command (inherited, not re-implemented).

### 1.3 Frontend (`shahin_ide/src`)

- `lspRenameSymbol` calls `session.request("lsp_prepare_rename",
  {uri, position})` BEFORE prompting:
  - result `null`/missing range → `notify("لا يمكن إعادة تسمية هذا
    الرمز.")`, **no prompt, no `lsp_rename` request**.
  - request throws → `notify` with the error, abort (fail-closed).
  - success → select the returned range in the editor (it is the
    authoritative token range, UTF-16 → CM via `lspRangeToCm`) and
    prefill `promptRename` with the selected text (fall back to the
    cursor word when the slice is empty).
- `LspBinding` gains optional `prepareRenameRange?: never` — NOT
  added; the command goes through `session.request` directly so no
  binding surface changes. (Frozen decision: keep the binding
  minimal.)

### 1.4 Controls (frozen)

New `tests/p4_s6_prepare_rename_controls.rs` (real `shahin-lsp`
stdio, same harness style as `p4_s1`):

1. `p4s6_capability_advertises_prepare_provider` — `initialize`
   result `capabilities.renameProvider.prepareProvider === true`.
2. `p4s6_prepare_rename_keyword_returns_null` — cursor on a keyword →
   `result: null`.
3. `p4s6_prepare_rename_valid_returns_utf16_range` — cursor on a
   declared `دالة` name → non-null range whose start/end are UTF-16
   positions inside the identifier; `shutdown`/`exit` clean.
4. `p4s6_unadvertised_methods_still_32601` — `textDocument/formatting`
   still `-32601` (capability honesty regression pin).

`shahin_ide/src-tauri/tests/lsp_transport.rs` additions:

5. `p4s6_prepare_rename_routes_and_returns_payload` — mock/real
   sidecar: `lsp_prepare_rename` returns the server's range payload;
   outside-workspace URI rejected like every doc command.

`shahin_ide/scripts/lsp-nav.test.mjs` additions:

6. `nav_rename_prepare_null_aborts_before_prompt` — prepare → null ⇒
   `promptRename` never called, zero `lsp_rename` requests.
7. `nav_rename_prepare_range_selects_and_prefills` — prepare → range ⇒
   editor selection lands on that range and `promptRename` receives
   the ranged text.
8. `nav_rename_prepare_error_aborts` — request throws ⇒ notify, no
   prompt, no rename request.

## 2. Mutation gate (frozen; ≥3)

Manifest `tools/mutations/p4-s6-lsp-surface-1-2026-12-29.json`:

1. `p4s6-prepare-provider-not-advertised` — `prepare_provider:
   Some(true)` → `Some(false)` ⇒ kills control 1.
2. `p4s6-transport-wrong-method` — client sends
   `textDocument/rename` instead of `prepareRename` ⇒ kills control 5.
3. `p4s6-frontend-skips-prepare` — pre-check removed ⇒ kills control
   6 (prompt fires on unrenameable symbol).

## 3. Full-chain and closure rules

- `cargo test --test p4_s6_prepare_rename_controls` green in **debug
  and release**; neighboring `p4_s1` + `dx7` targets green.
- `npm run test:tauri` green (26 + new transport test).
- `npm test` green (71 + 3 new nav controls = 74) and
  `npm run build` green.
- Full debug and release `cargo test` chains once each (compiler
  `.rs` touched); failures classified raw vs effective exactly as in
  S1–S5, no threshold relaxed.
- Freeze `%TEMP%\shahin_snap_live24_20261229` + hashes file (`.rs`
  corpus, same exclusions; corpus will include the foreign
  uncommitted B30 edits — recorded, not ours).
- Closure docs: `RESULTS_P4_S6_LSP_SURFACE_1.md` +
  `MILESTONE_P4_S6.md` + STATUS update; TODO/PLAN index lines only if
  those files are free of foreign uncommitted edits at commit time —
  otherwise documented deferral (same rule as S5).
- Commit/push explicit paths only.

## 4. Declared boundaries (frozen)

- `PrepareRenameResponse` stays `Range` (no `RangeWithPlaceholder`
  fabrication); the prefill text comes from the selected range.
- prepareRename is advisory: `textDocument/rename` remains the
  authority; a prepare success followed by rename `null` still ends
  in `notify` + nothing applied (existing S5 path).
- No new LSP methods beyond prepareRename in this slice
  (signatureHelp / documentHighlight / workspaceSymbols stay
  unadvertised per ADR rule 2).
- No frontend fallback to prompting when prepare errors — fail-closed.
- **P4 and P5-currency remain open; `CAUTION` remains.** (P5 Level-6
  cert passed on HEAD `5d170754`/`a19db68c` per STATUS; this slice
  adds new unattested commits.)
