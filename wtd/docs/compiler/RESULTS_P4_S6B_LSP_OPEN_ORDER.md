# RESULTS — P4/S6B LSP document-open ordering + outline stale-ref (E2E-found)

**Date:** 2026-12-30 · **Slice:** P4/S6B · **Prereg:**
`docs/compiler/AO-P4-S6B-LSP-OPEN-ORDER-PREREG-01.md` (frozen before
production changes; §1b added before commit when the second defect
surfaced during live verification).

## 1. Origin

The M3 manual E2E inside the real Tauri shell (`npm run tauri:dev`,
workspace `D:\wtd\wtd`) exposed two frontend defects that no jsdom
control had caught:

- **D1 — request/doc-op ordering:** `handleFileSelect` fires
  `openDocument` with `void` and `refreshSymbols` immediately; any
  doc-scoped request could reach the in-memory sidecar before
  `didOpen` landed (`documentSymbol` → `result: null` → empty
  outline, no retry).
- **D2 — stale `fileRef` on open:** `refreshSymbols()` read
  `fileRef.current`, which updates only on re-render; called in the
  same tick as `setCurrentFile`, it queried the PREVIOUS document
  (the unlinked demo → `uri === ""` → early return, `rows: []`).
  The outline only appeared after the first edit. This was the
  observed cause of the empty outline; D1 is a real latent race of
  the same class and is fixed defensively.

## 2. Changes

- `shahin_ide/src/lspSession.ts` — per-URI promise chain
  (`docOps`) serializing `didOpen`/`didChange`/`didClose`;
  `request()` awaits the chain for `args.uri` before invoking.
  Failed ops never block the queue.
- `shahin_ide/src/App.tsx` — `refreshSymbols(pathOverride?)`; the
  file-open path passes `fileName` explicitly.
- `shahin_ide/vite.config.ts` — watch ignores `**/.build-temp/**`
  (incidental: `tauri dev` died on `EBUSY` watching transient
  `.build-temp` files; required for the E2E itself).
- `scripts/lsp-session.test.mjs` — new control
  `session_doc_ops_serialize_before_requests` (invoke-order
  assertion + per-URI independence).

## 3. Measurements

| Gate | Result |
|---|---|
| `lsp-session.test.mjs` | **9/9** (was 8; +ordering control) |
| `npm test` | all suites green (13+15+6+16+14 pattern, 0 fail) |
| `npx tsc --noEmit` + `vite build` | green |
| Mutation gate `p4-s6b-lsp-open-order-2026-12-30.json` | **2/2 killed, 2/2 restored byte-identical** (`s6b-request-skips-doc-queue`, `s6b-open-not-enqueued` — both killed by the ordering control) |
| Live E2E (Tauri shell) | see §4 |

No compiler `.rs` touched → no cargo chains required for this slice
(same rule as S4/S5 frontend slices).

## 4. Live E2E evidence (M3 exit criteria)

App: `npm run tauri:dev`, workspace `D:\wtd\wtd`, scratch files
`tmp/e2e_m3_{valid,type,own}.sha` (left untracked).

- **Outline/documentSymbol:** `الرموز (1)` + `main Function` appears
  immediately on file open (was absent before D2 fix); refreshes to
  `main_e2e` live after a rename.
- **Type error:** run → problems pane `المشكلات1` with
  `E20003 تضارب في الأنواع: عدد لا يتطابق مع نص` (run/legacy surface;
  the LSP channel separately publishes `E-TYPE` with a real UTF-16
  range — verified at protocol level; the run-vs-analysis divergence
  is the declared M4 debt DEBT-E2E-05/06).
- **Ownership error:** run → `E30003 خطأ ملكية: استخدام متغير منقول
  (Moved Value) 'س'` with line/column.
- **Valid program:** `اكتمل البرنامج`, `exit 0`, problems badge
  absent (0 problems).
- **Rename (S6):** cursor on `main` → F2 → prepareRename → dialog
  «إعادة تسمية «main»» prefilled → `main_e2e` → WorkspaceEdit applied
  in-editor (`دالة main_e2e()`), outline refreshed. Buffer-only;
  disk file verified unchanged afterwards.
- **No destructive formatting:** formatting is unadvertised
  (`-32601`, S1); nothing offered.
- **LSP status:** `جاهز` + latency throughout all of the above.

## 5. Declared limits

- Ordering is per-URI; a `didChange` still inside its 300 ms debounce
  is not yet enqueued when a request fires — the request sees the
  last sent version (honest LSP semantic; the backend's
  version-tagged stale-response cancellation covers the rest).
- The App.tsx stale-ref fix has no node-level control (App.tsx is not
  unit-tested); it is verified by the live E2E only — recorded
  honestly, mutation gate covers the session-side fix.
- Lint gutter squiggles are not UIA-observable; diagnostics delivery
  is protocol-verified (`publishDiagnostics` carries `E-TYPE` /
  `E30003` with correct ranges) and gutter rendering is jsdom-tested.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains; P4
  still open (M5/M6 + further surface work).
