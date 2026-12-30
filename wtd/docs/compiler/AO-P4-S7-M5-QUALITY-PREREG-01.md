# AO-P4-S7-M5-QUALITY — Preregistration (frozen before production changes)

**Status:** FROZEN — 2026-12-30
**Slice:** P4/S7 — M5 quality, performance, and robustness gates (part 1)
**Plan authority:** `docs/compiler/AO-IDE-PROGRAM-01-STATE-AND-PLAN.md` §M5
**Depends on:** P4/S1–S6B (all closed by measurement)

## 0. Scope and non-goals

M5 lists eight gate areas. This slice implements the measurable ones
headlessly plus the recovery path end-to-end:

| # | Gate | Where measured |
|---|------|----------------|
| G1 | Diagnostics determinism: identical input → identical diagnostic order and codes across 100 runs | `tests/p4_s7_m5_quality_gates.rs` via `lint::analyze` |
| G2 | Robustness corpus: mid-typing (unterminated string), unclosed comment, CRLF, BOM, emoji, RTL, 10k lines, empty file → no panic, all ranges in UTF-16 bounds | same |
| G3 | Diagnostics latency p95 ≤ 150 ms on a 500-line file | timed `lint::analyze` (analysis core; the 300 ms debounce is frontend policy, not measured here) |
| G4 | Completion latency p95 ≤ 100 ms | timed `symbols::complete` |
| G5 | Hover latency p95 ≤ 50 ms | timed `symbols::hover` |
| G6 | Sidecar RSS ≤ 200 MB on a 10k-line file | real `shahin-lsp` process, RSS sampled after `publishDiagnostics` |
| G7 | Recovery: kill sidecar mid-session → `degraded` → automatic restart → diagnostics resume | `lsp_transport.rs` (Rust) + `lspSession.ts` auto-recovery (frontend) |
| G8 | No-compiler mode | already gated by `completion_local_fallback_when_not_ready` + status controls; re-verified, no new code |

Non-goals: M6 packaging, manual screenshot checklist beyond the recorded
live kill-sidecar run, Linux certification.

## 1. Production changes allowed (frozen list)

1. `shahin_ide/src-tauri/src/lib.rs` — add `lsp_kill` Tauri command delegating
   to `LspManager::kill_sidecar` (needed to exercise G7 from the frontend/E2E).
2. `shahin_ide/src/lspSession.ts` — track open documents
   (`uri → latest text`); on a `degraded` status event schedule a **bounded**
   automatic `lsp_start` (max 2 attempts, ≥500 ms apart, cancelled by
   `stop()`/`dispose()`); after the session reports `ready` again, replay
   `lsp_did_open` for every tracked document with its **latest** text through
   the existing per-URI `docOps` chain. Duplicate `didOpen` is safe: the
   server's `document_opened` overwrites (`src/lsp/workspace.rs`).
3. Tests only: `tests/p4_s7_m5_quality_gates.rs`,
   `shahin_ide/src-tauri/tests/lsp_transport.rs` (new test),
   `shahin_ide/scripts/lsp-session.test.mjs` (new controls).
4. Docs: RESULTS/MILESTONE/STATUS/PLAN/TODO + mutation manifest.

No changes to `src/` compiler code, no threshold relaxation anywhere.

## 2. Controls (all must pass debug + release where applicable)

### Rust — `tests/p4_s7_m5_quality_gates.rs`

- `m5_determinism_100_runs_identical`: 8-source corpus (valid, type error,
  ownership move, unknown name, syntax error, mixed Arabic/Latin, empty,
  10k-line) → `lint::analyze` ×100 → every run byte-identical on
  `(code, severity, start_line, start_char, end_line, end_char, message)`.
- `m5_robustness_corpus_in_bounds`: the G2 corpus → no panic (test completing
  is the assertion) and every emitted diagnostic has `end ≥ start` and
  character offsets within the line's UTF-16 length.
- `m5_analysis_latency_p95`: 500-line file (generated, seeded diagnostics) →
  ≥30 timed `lint::analyze` runs after 3 warmups → p95 ≤ 150 ms.
- `m5_completion_latency_p95`: ≥30 timed `symbols::complete` → p95 ≤ 100 ms.
- `m5_hover_latency_p95`: ≥30 timed `symbols::hover` → p95 ≤ 50 ms.
- `m5_sidecar_rss_10k_lines_bounded`: spawn `target/debug/shahin-lsp` (or
  release fallback), `initialize` + `didOpen` 10k-line doc, await
  `publishDiagnostics`, sample RSS (`tasklist /FI "PID eq" /FO CSV /NH` on
  Windows, `/proc/<pid>/status` VmRSS elsewhere), assert ≤ 200 MB, then kill
  the tree. Sample failure = test failure, never silently skipped.

### Transport — `shahin_ide/src-tauri/tests/lsp_transport.rs`

- `p4s7_kill_sidecar_degraded_auto_restart_resumes_diagnostics`: spawn real
  `shahin-lsp` via `LspManager`, open a doc with a known diagnostic, observe
  `publishDiagnostics`, `kill_sidecar()`, observe `degraded`, `lsp_start`,
  `ready`, re-`did_open`, observe a **fresh** `publishDiagnostics` for the
  same URI. (Frontend performs the auto-restart; the Rust gate proves the
  server side of the recovery contract.)

### Frontend — `shahin_ide/scripts/lsp-session.test.mjs`

- `session_auto_restarts_once_on_degraded_and_replays_docs`: fake invoke/
  listen; open two docs, emit `degraded`, assert bounded `lsp_start` retries
  (≤2), emit `ready`, assert `lsp_did_open` replayed per doc with latest text.
- `session_recovery_uses_latest_text_and_converges`: change doc during outage,
  flush, recover → replayed didOpen carries the post-change text; pending
  didChange ordering preserved via `docOps`.
- `session_no_auto_restart_when_stopped_cleanly`: `stop()` during degraded
  cancels pending auto-restart (no `lsp_start` after explicit stop).
- `session_recovery_bounded`: start fails repeatedly → at most 2 attempts,
  session stays `degraded`, status honestly reported.

## 3. Mutation manifest

`tools/mutations/p4-s7-m5-quality-2026-12-30.json`, ≥4 mutants, each must be
killed by the slice controls and restored byte-identical:

1. `lspSession.ts`: remove the automatic `lsp_start` on degraded.
2. `lspSession.ts`: replay didOpen with the text captured at open time
   (stale) instead of the tracked latest text.
3. `src/lsp/workspace.rs`: `document_opened` skips `doc.analyze()`.
4. `shahin_ide/src-tauri/src/lsp_client.rs`: `kill_sidecar` becomes a no-op.

## 4. Gates

- New controls green debug + release (Rust) / `npm test` + `tsc && vite build`
  + `npm run test:tauri` (frontend/transport).
- Neighbor suites: `dx2`, `dx3`, `dx4`, `dx7`, `p4_s1`, `p4_s6`,
  `lsp_transport`, `lsp-nav`, `lsp-session`, `lsp-cm`.
- Mutation gate: all killed, all restored byte-identical.
- Full `cargo test` chains debug + release (a `tests/*.rs` file is added).
- Freeze snapshot of `**/*.rs` after chains.
- Live E2E: kill the real `shahin-lsp.exe` under the running Tauri app →
  degraded → auto-restart → diagnostics resume; recorded in RESULTS.

## 5. Honesty clauses

- Latency budgets are measured at the analysis/symbol layer (the measurable
  core). The 300 ms debounce and IPC are frontend policy; RESULTS states this
  explicitly rather than claiming end-to-end UI latency.
- RSS is sampled once after first diagnostics on the 10k-line doc; the number
  recorded is the sample, win or lose — no retries-until-pass.
- If the live E2E cannot run (no display/session), RESULTS records the
  blocker instead of claiming it.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains; P4/M5/M6 do
  not lift it.
