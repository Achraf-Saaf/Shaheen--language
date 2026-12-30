# AO-P4-S6B — LSP document-open ordering (E2E-found defect)

**Status:** frozen 2026-12-30, before production changes.
**Parent:** P4/S6 (`AO-P4-S6-LSP-SURFACE-1-PREREG-01.md`), M3 manual E2E.

## 1. Defect (measured live, not hypothesized)

Manual E2E inside the running Tauri shell (`tauri dev`, workspace
`D:\wtd\wtd`, file `tmp/e2e_m3_type.sha`):

- Sidecar verified independently over stdio: `didOpen` →
  `publishDiagnostics` carries `E-TYPE` with a real UTF-16 range, and
  `documentSymbol` returns `main`.
- In the live IDE the outline panel stays empty (`الرموز` absent from
  the accessibility tree) because `refreshSymbols()` issues
  `lsp_symbols` while the `lsp_did_open` notification is still
  in-flight: `handleFileSelect` fires `openDocument` with `void` and
  calls `refreshSymbols` immediately. The sidecar keeps documents
  in-memory, so `documentSymbol` on a not-yet-opened document fails
  and the catch sets `rows: []` — with no retry.

Any doc-scoped request (`lsp_symbols`, `lsp_hover`, `lsp_definition`,
`lsp_prepare_rename`, …) can overtake a pending `didOpen`/`didChange`
for the same URI for the same reason.

## 1b. Second defect found during live verification (same slice)

After the ordering fix, the outline STILL stayed empty on file open.
Root cause measured in `App.tsx`: `handleFileSelect` calls
`setCurrentFile(fileName)` then `refreshSymbols()` in the same tick;
`refreshSymbols` reads `fileRef.current`, which only updates on
re-render — so it built the URI for the PREVIOUS file (the unlinked
demo, `""`), took the `!uri` early return, and stored `rows: []`.
The outline only populated after the first edit (800 ms debounced
refresh, by which time `fileRef` was current).

**Fix (frozen scope, added before commit):** `refreshSymbols`
accepts an optional path override; `handleFileSelect` passes
`fileName`. `App.tsx` only — no protocol/backend change. Verified
live: outline shows `main Function` immediately on open for both the
valid and the type-error scratch files.

## 2. Fix (frozen scope)

`shahin_ide/src/lspSession.ts` only:

- Per-URI serialization of document notifications: `didOpen`,
  `didChange` (debounced + flush), `didClose` are enqueued on a
  per-URI promise chain.
- `request()` awaits the chain for `args.uri` before invoking, so a
  doc-scoped request can never reach the sidecar ahead of the
  document ops already enqueued for that URI.
- No protocol, backend, or UI changes. Failure of a doc op does not
  block later ops (`catch` before `then`).

## 3. Controls

- `scripts/lsp-session.test.mjs` gains
  `doc_ops_serialize_before_requests`: fake `invoke` records order;
  `void session.openDocument(u, t)` followed immediately by
  `session.request("lsp_symbols", { uri: u })` must invoke
  `lsp_did_open` BEFORE `lsp_symbols`. Fails before the fix.
- Regression: existing 8 session controls + 7 cm + 14 nav controls
  stay green; `npm test` all green; `tsc && vite build` green.

## 4. Mutation gate

`tools/mutations/p4-s6b-lsp-open-order-2026-12-30.json`, `runner:"node"`:

1. `s6b-request-skips-doc-queue` — remove the `await` of the per-URI
   chain in `request` → ordering control must fail.
2. `s6b-open-not-enqueued` — `openDocument` invokes directly instead
   of enqueueing → ordering control must fail.

## 5. Declared limits

- Ordering is per-URI; cross-URI request/doc-op interleaving is
  unchanged (the sidecar handles documents independently).
- A `didChange` debounced 300 ms is not yet enqueued when a request
  fires — the request sees the last *sent* version, which is the
  honest LSP semantic (version-tagged stale-response cancellation in
  the backend covers the rest).
- No new LSP methods; `CAUTION` and P4-open status unchanged.
