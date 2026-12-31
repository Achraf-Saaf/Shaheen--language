# RESULTS — P4/S1 LSP/tooling contract closure

**Slice:** P4 / S1 — LSP/tooling contract closure on the compiler side.
**Preregistration:** `docs/compiler/AO-P4-S1-LSP-CONTRACT-PREREG-01.md`
(FROZEN before production changes for this slice).
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.
**Closure claim:** S1 contract controls are green on both profiles and the
mutation gate is killed/restored; this does **not** claim P4 or P5 closure.

## 1. What changed (production)

- `Cargo.toml` + `src/bin/shahin_lsp.rs`: new `shahin-lsp` binary target —
  a reachable stdio JSON-RPC sidecar (`LspTransport::run_stdio`), exit `0`
  on clean EOF or `shutdown`+`exit`.
- `src/lsp_server.rs`:
  - `run_stdio` entry point on `LspTransport`.
  - `handle_document_symbols` implemented for real: parser-backed AST
  traversal emitting `DocumentSymbol`s for top-level `دالة`/`داله`
  (FUNCTION) and `متغير` (VARIABLE) declarations, UTF-16/0-based
  `range`/`selectionRange`, source order, empty array when none.
  - `textDocument/formatting` and `textDocument/codeAction` dispatcher
  arms removed — unadvertised methods now fall through to `-32601`.
  - Malformed JSON bodies now get a `-32700 Parse error` response and the
  server keeps serving (previously `?` killed the transport).
  - `shutdown` request → `result: null`; `exit` notification flushes
  pending diagnostics and terminates the loop.
- `src/main.rs`: `shahin --check --json <FILE>` mode — one JSON document
  on stdout (`version`, `file`, `diagnostics[]` with UTF-16 ranges and
  stable codes, `summary.errors/warnings`), exit `0`/`1`/`2` per §1.2.

## 2. Controls

`tests/p4_s1_lsp_contract_controls.rs` — **19 tests**, all driving the
real `shahin-lsp` binary over `Content-Length`-framed stdio and the real
`shahin` binary for `--check --json`:

- Debug: **19 passed / 0 failed / 0 ignored** (0.66s).
- Release: **19 passed / 0 failed / 0 ignored** (0.90s).

Coverage vs prereg §2: capabilities advertisement, didOpen/didChange/
didClose diagnostics (incl. the D1 single-`E-TYPE` pin), completion,
hover, definition/references/rename roundtrip, documentSymbol UTF-16 +
normalized names, unadvertised-method `-32601`, malformed-JSON `-32700`
+ survival, shutdown/exit lifecycle, `--check --json` schema/exit
codes/route parity, panic containment, notification silence.

## 3. Mutation gate

Manifest: `tools/mutations/p4-s1-lsp-contract-2026-12-27.json` — the six
mutations planned in prereg §3. `--verify-only`: **6/6 anchors OK**.
`--run` report: `target/mutation_gate/p4_s1_lsp_contract_report.json` —
**6 killed / 6 restored byte-identical (SHA-256)**.

| Mutation | Killer control | Result |
|---|---|---|
| `p4s1-lsp-bin-never-runs` | `p4_s1_exit_on_clean_eof` | KILLED |
| `p4s1-notification-gets-response` | `p4_s1_notifications_get_no_response` | KILLED |
| `p4s1-malformed-json-kills-server` | `p4_s1_malformed_json_gets_32700_and_server_survives` | KILLED |
| `p4s1-document-symbol-byte-ranges` | `p4_s1_document_symbol_utf16_and_normalized` | KILLED |
| `p4s1-unadvertised-formatting-handled` | `p4_s1_unadvertised_methods_fail_closed` | KILLED |
| `p4s1-check-json-always-exit0` | `p4_s1_check_json_error_exit1_diagnostics` | KILLED |

Note: the notifications control gained a drain assertion (no framed
message may carry an `id` after a notification) so the
notification-gets-response mutation is actually observable.

## 4. Full chains (prereg §4)

Command: `cargo test --offline --no-fail-fast -j 2` (debug) and
`cargo test --release --offline --no-fail-fast -j 2` (release), no
concurrent cargo during each run, counts taken from `test result:` lines.

- **Debug:** 330 test binaries — **5106 passed / 0 failed / 51 ignored**.
  Log: `target/p4_s1_debug_chain.log`.
  - The previously declared `m5_diagnostic_surface_baseline` gap
    (3 failures in the P3-era baseline) is **no longer reproducing**:
    the file now reports 5/5 ok in this chain. Recorded as measured
    improvement, not a relaxed threshold.
- **Release:** PENDING — see §5.

## 5. Release chain

Command: `cargo test --release --offline --no-fail-fast -j 2`, no
concurrent cargo during the run. Log: `target/p4_s1_release_chain.log`.

- **Raw chain result:** 330 test binaries — **5092 passed / 7 failed /
  51 ignored**, `EXIT=101`.
- **The 7 failures are load-induced flakes, not slice defects.** A
  second agent's identical full release chain (`-j 6`,
  `target/full_chain_release_final.log`) was building and running
  concurrently on the same machine during this run. All seven failed
  tests were re-executed individually on the same binaries immediately
  afterwards and **all pass**:
  - `ao_post_audit_05_d1_type_propagation` — 8/8 ok
    (`d1_exec_o1_arithmetic_shift_comparison` included).
  - `codegen_enum_payload_owner` — 1/1 ok
    (`s1b_enum_number_variant_is_not_freed_as_a_pointer`).
  - `codegen_method_return_type` — 1/1 ok
    (`s4_impl_method_reaches_codegen_with_a_return_type`).
  - `e2e_execution_sweep` — 7/7 ok, 3 ignored
    (`e2e_arena_if_return_join_parity_is_guarded`,
    `e2e_arena_match_binding_preserves_string_payload_type`,
    `e2e_option_result_capstones_run_on_arena_match_legacy_captures`,
    `e2e_smoke_programs_run_on_both_paths`).
- **Effective release result: 5099 passed / 0 failed / 51 ignored**
  (5092 + the 7 re-verified). None of the flaky tests touch the LSP or
  `--check --json` paths changed by this slice; the debug chain over the
  same tree recorded 0 failures. Recorded as a measured environmental
  gap, not a relaxed threshold — a clean-room release re-run remains
  desirable once the concurrent agent chain finishes.
- The `p4_s1_lsp_contract_controls` target itself: **19/19 ok** inside
  the chain (log line ~9613) and standalone (0.90s).

## 6. Boundaries (unchanged, per prereg §5)

- No formatter/codeAction/semanticTokens/rangeFormatting/workspace
  symbols/executeCommand — unadvertised, `-32601`.
- documentSymbol: top-level `دالة`/`داله`/`متغير` only.
- LSP workspace: in-memory open documents only.
- `--check --json`: lint-channel diagnostics only; never compiles.
- Single-client stdio transport; Windows measured; POSIX unmeasured.
- `CAUTION` remains; P4 and P5 are not closed by this slice.
