# AO-P4-S1-LSP-CONTRACT-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before any production code change for this slice, before
adding the P4/S1 controls and mutation manifest).
**Slice:** P4 / S1 — LSP/tooling contract closure on the compiler side:
a reachable `shahin-lsp` stdio sidecar, a machine-readable
`shahin --check --json` diagnostics surface, a real `documentSymbol`
implementation, fail-closed unadvertised methods, and protocol robustness
(malformed JSON, shutdown/exit).
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements against the current
tree at HEAD `9174eac1` before any production-code change for this slice.

### Baseline findings (pre-change, measured)

- **B1 — the analysis exists and is honest:** `src/lsp/lint.rs::analyze`
  runs the real parser, the legacy `SemanticAnalyzer`, the arena
  `SemanticArena`, and the certified `OwnershipPass`, converts every
  diagnostic to a UTF-16/0-based `ToolingDiagnostic` with a stable code,
  dedupes the arena/legacy channels per `(code, line)` + normalized message,
  sorts by source position, and wraps everything in `catch_unwind`
  (returns empty on panic). `src/lsp/symbols.rs` already implements
  `complete`/`hover`/`definition`/`references`/`prepare_rename`/`rename`
  over the real pipeline.
- **B2 — D1 duplicate diagnostic is already fixed:** commit `a1cdf909`
  classified the arena operator-type error as `E-TYPE`, and
  `src/lsp/lint.rs` carries the unit test
  `one_type_mismatch_yields_one_diagnostic_at_the_expression` pinning
  exactly one `E-TYPE` diagnostic for `متغير س = 5 + "مرحبا"`. The DX-2
  gate `tests/dx2_lsp_gates.rs::type_mismatch_code` asserts the same
  contract; its full-target run is recorded in §4 of the RESULTS document.
- **B3 — no `shahin-lsp` binary (D9 open):** `LspTransport::run_stdio`
  exists (`src/lsp_server.rs:508`) and `lsp_server` is a `pub mod` of the
  library, but `Cargo.toml` declares only `shahin` and `check_chars` bins
  and no `src/bin/*lsp*` exists. The server is unreachable as a product.
- **B4 — no machine-readable check (D10 open):** `src/main.rs` has
  `--fmt <FILE> [--check]` (formatter check only) and `--metrics-json`,
  but no `--check --json` diagnostics mode; `grep` for a diagnostics JSON
  mode is empty. The IDE plan's option C does not exist.
- **B5 — `documentSymbol` is fabricated (D6 open):**
  `LspServer::extract_symbols` (`src/lsp_server.rs:430`) matches
  `line.contains("داله")`/`line.contains("متغير")` on raw text and builds
  ranges with `line.len()` — **byte** lengths, not UTF-16 code units —
  while `document_symbol_provider` IS advertised in `initialize`
  (`src/lsp_server.rs:67`). A source spelling `دالة` does not match
  `داله`, and every Arabic identifier produces a wrong range.
- **B6 — unadvertised methods are still dispatched:** `initialize`
  correctly advertises only implemented capabilities (no formatting, code
  actions, semantic tokens, range formatting, workspace symbols,
  executeCommand — ADR-IDE-ARCH-01 rule 2 holds at the capability level),
  but the dispatcher still has arms for `textDocument/formatting`
  (`:813`) and `textDocument/codeAction` (`:842`) that return `result:
  null` instead of `-32601`. A non-conforming client that calls them
  anyway gets a silent null, not a protocol error.
- **B7 — malformed JSON kills the server:** `run_io`
  (`src/lsp_server.rs:~545`) does `serde_json::from_str(&json)?`; a
  parse error propagates out of `run_stdio` and terminates the process
  instead of answering `-32700 Parse error` and continuing.
- **B8 — no `shutdown`/`exit` lifecycle:** the dispatcher has no
  `shutdown` or `exit` arms; `grep` finds none. A conforming client
  cannot terminate the server cleanly.
- **B9 — already fixed (verified by reading):** notifications
  (`didOpen`/`didChange`/`didClose`) get no JSON-RPC response and queue
  `publishDiagnostics` via `outbound_notifications`; `didClose` pushes an
  empty diagnostic list; rename fails closed (`-32603`) on an unparseable
  edit URI instead of writing to `file:///input.sha`; `handle_formatting`
  and `handle_code_action` already return `Ok(None)` as fail-closed
  guards; analysis panics are caught inside `lint::analyze`.
- **B10 — IDE plan baseline:** `docs/compiler/AO-IDE-PROGRAM-01-STATE-AND-PLAN.md`
  (2026-11-03, branch `milestone/i9.3`) listed defects D1–D11. Of those,
  D1/D3/D4/D5/D7/D8 are fixed in the current tree (B2/B9), D2 is neutralized
  (unadvertised + `Ok(None)` guard), and D6/D9/D10 plus the new B6/B7/B8
  findings remain — they are this slice's scope. D11 (CLI diagnostic
  codes/positions, DEBT-E2E-05/06) is explicitly M4 scope, not S1.

## 1. Contract (frozen)

### 1.1 `shahin-lsp` sidecar binary

- New binary target `shahin-lsp` (`src/bin/shahin_lsp.rs` +
  `[[bin]] name = "shahin-lsp"` in `Cargo.toml`) that builds an
  `LspServer`/`LspTransport` and runs `run_stdio` on stdin/stdout.
- Clean EOF on stdin or a completed `shutdown`+`exit` exchange terminates
  the process with exit code `0`. A transport-level I/O failure may exit
  non-zero; it must never panic.

### 1.2 `shahin --check --json <file>`

- New CLI mode: `shahin --check --json <FILE>` prints exactly one JSON
  document to stdout and nothing else on stdout:
  `{ "version": 1, "file": "<path>", "diagnostics": [ { "code", "severity",
  "message", "range": { "start": {"line","character"}, "end": {...} },
  "source" } ], "summary": { "errors": n, "warnings": n } }`.
- Diagnostics come from `shahin::check_for_lsp`/`lsp::lint::analyze` — the
  same channel the LSP server publishes. Positions are UTF-16 code units,
  0-based lines and characters.
- Exit codes: `0` = no error diagnostics; `1` = at least one error
  diagnostic; `2` = usage error (missing file, unreadable file, bad flag
  combination). Diagnostics JSON is never mixed with log text on stdout;
  human-readable log may go to stderr only if needed and is not part of
  the contract.
- The mode is route-agnostic by design: `lint::analyze` already runs the
  parser + legacy semantic + arena semantic + ownership channels on every
  call. `--arena` is accepted for CLI parity and does not change the
  diagnostic set (declared, measured by a parity control).

### 1.3 `textDocument/documentSymbol` — real implementation

- `extract_symbols` is replaced by a parser-backed implementation (reuse
  the existing `lsp::symbols` machinery or the real `Parser` — the
  implementer picks the smaller honest path; the contract is behavioral).
- Recognized declarations (frozen minimum): top-level `دالة name(` →
  `FUNCTION`, `متغير name` → `VARIABLE`. Both `دالة` and `داله` spellings
  normalize identically (the lexer already folds `ة→ه`; matching must use
  the folded form or the parser, never a raw `contains("داله")`).
- Ranges are UTF-16 code units, 0-based, and cover the declared name
  token precisely (selection range = name; full range may cover the whole
  declaration line — frozen choice: name token for `selection_range`,
  whole logical line for `range`).
- Symbols are returned in source order; a document with no declarations
  returns an empty array, not null.

### 1.4 Fail-closed unadvertised methods

- Any `textDocument/*` method not advertised in `initialize` returns
  `-32601 Method not found`. Concretely the dispatcher arms for
  `textDocument/formatting` and `textDocument/codeAction` are removed
  (the fail-closed `handle_*` guard methods may remain but must be
  unreachable through the dispatcher).
- Advertised set is frozen to exactly: `completion`, `hover`,
  `definition`, `references`, `prepareRename`, `rename`,
  `documentSymbol`, plus the lifecycle/notification methods
  (`initialize`, `initialized`, `shutdown`, `exit`, `didOpen`,
  `didChange`, `didClose`, `$/cancelRequest` not required).

### 1.5 Protocol robustness

- Malformed JSON-RPC body → response `{"jsonrpc":"2.0","id":null,
  "error":{"code":-32700,"message":"Parse error"}}` and the server keeps
  serving subsequent messages.
- Unknown method → `-32601` (already true; pinned by control).
- `shutdown` request → `{"result":null}` response, then the `exit`
  notification terminates the process with code `0`.
- Notifications never receive responses (already true; pinned).
- A panic inside analysis must not kill the server (already true via
  `catch_unwind` in `lint::analyze`; pinned by a control that analyzes a
  pathological input and still answers a follow-up request).

## 2. Planned controls (frozen; ≥10; debug + release)

The dedicated control file will be
`tests/p4_s1_lsp_contract_controls.rs`. Protocol controls spawn the real
`shahin-lsp` binary via `env!("CARGO_BIN_EXE_shahin-lsp")` and drive it
over stdio with `Content-Length` framing; CLI controls spawn
`env!("CARGO_BIN_EXE_shahin")`. Route coverage: `lint::analyze` is
route-agnostic; the two `--check --json` parity controls run Legacy and
`--arena` and assert identical diagnostic JSON, which is the honest
both-routes statement for this slice.

1. `p4_s1_initialize_capabilities_only_implemented` — `initialize`
   returns exactly the §1.4 advertised set; no formatting/codeAction/
   semanticTokens/rangeFormatting/workspaceSymbol/executeCommand keys.
2. `p4_s1_didopen_publishes_one_diagnostic` — `didOpen` of
   `متغير س = 5 + "مرحبا"` produces exactly one `publishDiagnostics`
   notification with code `E-TYPE` and the UTF-16 range of the expression
   (D1 pinned at protocol level).
3. `p4_s1_didopen_valid_publishes_empty` — clean source publishes `[]`.
4. `p4_s1_didchange_clears_stale_diagnostics` — open with an error, then
   `didChange` to valid source → second `publishDiagnostics` is `[]`.
5. `p4_s1_didclose_publishes_empty` — `didClose` → `publishDiagnostics`
   with `diagnostics: []`.
6. `p4_s1_completion_returns_items` — `completion` at a prefix returns a
   non-empty item list.
7. `p4_s1_hover_returns_content` — `hover` on a declared identifier
   returns non-empty `contents`.
8. `p4_s1_definition_references_rename_roundtrip` — small program:
   `definition` on a use returns the declaration location;
   `references` lists use sites; `prepareRename`+`rename` produce a
   `WorkspaceEdit` whose changes cover declaration and uses.
9. `p4_s1_document_symbol_utf16_and_normalized` — source containing
   `دالة`, `داله`, `متغير`, an emoji line, and mixed Arabic/Latin:
   symbols appear once each in source order; every range/selection_range
   is in UTF-16 units and the selection range covers exactly the name
   token (asserted against an independent UTF-16 computation).
10. `p4_s1_unadvertised_methods_fail_closed` — `textDocument/formatting`,
    `textDocument/codeAction`, `textDocument/semanticTokens/full`,
    `workspace/symbol`, `workspace/executeCommand` each return `-32601`.
11. `p4_s1_malformed_json_gets_32700_and_server_survives` — send an
    invalid JSON body → `-32700`; then a valid `hover` request still
    answers correctly.
12. `p4_s1_shutdown_exit_terminates_cleanly` — `shutdown` → `result:
    null`; `exit` notification → process exits with code `0` within a
    bounded timeout.
13. `p4_s1_check_json_clean_exit0_schema` — `--check --json` on a valid
    file → exit `0`, stdout parses as the §1.2 schema, `diagnostics: []`,
    `summary.errors == 0`.
14. `p4_s1_check_json_error_exit1_diagnostics` — on
    `متغير س = 5 + "مرحبا"` → exit `1`, exactly one diagnostic, code
    `E-TYPE`, UTF-16 range, `summary.errors == 1`.
15. `p4_s1_check_json_usage_exit2` — missing file / bad flag → exit `2`,
    no JSON document on stdout.
16. `p4_s1_check_json_route_parity` — same error file under default and
    `--arena` produces byte-identical `diagnostics` arrays (route
    parity).
17. `p4_s1_analysis_panic_does_not_kill_server` — `didOpen` of a
    pathological input, then a valid `hover` request → server still
    responds (analysis panic contained).

## 3. Planned mutation gate (frozen; ≥3; all killed + byte-identical restore)

Catalog will be added under
`tools/mutations/p4-s1-lsp-contract-2026-12-27.json`; each mutation is one
exact `find`→`replace` pair in one production file, killed by named S1
controls, and restored byte-identically (SHA-256 before == after).
Planned mutations:

1. `p4s1-lsp-bin-never-runs` — `src/bin/shahin_lsp.rs`: `main` returns
   without calling `run_stdio`; kills every protocol control.
2. `p4s1-notification-gets-response` — `src/lsp_server.rs`: notifications
   are answered like requests; kills control 5/notification assertions.
3. `p4s1-malformed-json-kills-server` — `src/lsp_server.rs`: restore `?`
   propagation on `serde_json::from_str`; kills control 11.
4. `p4s1-docsymbols-byte-length-ranges` — documentSymbol ranges use byte
   lengths; kills control 9.
5. `p4s1-unadvertised-method-handled` — restore a dispatcher arm for
   `textDocument/formatting`; kills control 10.
6. `p4s1-check-json-wrong-exit-code` — `src/main.rs`: `--check --json`
   exits `0` even with error diagnostics; kills control 14.

## 4. Full-chain and closure rules

- After the S1 controls pass in debug and release and the mutation gate is
  killed/restored, run the complete debug and release test chains with no
  concurrent cargo; judge from `test result:` lines and record counts,
  failures, and ignored tests exactly. Sensitive tests (`dx2_lsp_gates`,
  `dx3_completion_gates`, `dx4_hover_probes`, `dx5_definition_probes`,
  `dx6_reference_probes`, `dx7_rename_probes`, `lsp_utf16_adversarial`,
  `ao_g2_diag_diff_10_rows`, `m5_diagnostic_surface_baseline`,
  `stdlib_unsupported_boundary`, `stdlib_authority_axis`,
  `ownership_signature_axis`, `e10_collection_contracts`,
  `p2_s1..s4` controls, `p3_f1..f4` controls) must remain green (the
  pre-existing `m5` gap remains declared, not relaxed).
- Closure documents: `docs/compiler/RESULTS_P4_S1_LSP_CONTRACT.md` and
  `MILESTONE_P4_S1.md`, status/plan/TODO updates, then snapshot the tree
  with `diff_count=0`, then commit/push under explicit authorization with
  explicit paths only.
- No threshold is relaxed for any failure; a measured gap is either fixed
  or recorded as a declared boundary with its measurement.

## 5. Declared boundaries (frozen, measured; not relaxed)

- **No formatter, code actions, semantic tokens, range formatting,
  workspace symbols, or execute commands** — they stay unadvertised and
  fail closed; implementing any of them is a later slice with its own
  preregistration.
- **documentSymbol scope:** top-level `دالة`/`داله` and `متغير` declarations
  only; nested/other declaration forms are out of scope and simply absent
  from the result (not an error).
- **LSP workspace scope:** in-memory open documents only; no project-wide
  index, no cross-file analysis beyond the documents the client opened,
  no `workspace/didChangeConfiguration` handling.
- **`--check --json` scope:** lint-channel diagnostics only (parser +
  semantic + ownership), not a full compile/link; it never produces an
  executable and never claims codegen success.
- **Transport:** single-client stdio JSON-RPC with `Content-Length`
  framing; no TCP/LSP-over-socket, no batching, no
  `$/cancelRequest` semantics beyond ignoring unknown notifications.
- **Platform:** measured on Windows; the POSIX branch of any touched code
  is not measured in this slice.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains**; this
  slice does not claim P4/P5 closure.
