# MILESTONE — P4/S1: LSP/tooling contract closure (compiler side)

**Date:** 2026-12-27 · **Status:** S1 contract slice closed by measurement
in debug and release; **P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## What was measured

| Item | Status | Evidence |
|---|---|---|
| `shahin-lsp` stdio sidecar binary | Measured | new `[[bin]]` + `src/bin/shahin_lsp.rs`; protocol controls spawn `env!("CARGO_BIN_EXE_shahin-lsp")` |
| Clean EOF / `shutdown`+`exit` lifecycle | Measured | `p4_s1_exit_on_clean_eof`, `p4_s1_shutdown_exit_terminates_cleanly` |
| Malformed JSON → `-32700`, server survives | Measured | `p4_s1_malformed_json_gets_32700_and_server_survives` |
| Notifications get no response | Measured | `p4_s1_notifications_get_no_response` (+ drain assertion) |
| Unadvertised methods → `-32601` | Measured | `p4_s1_unadvertised_methods_fail_closed`; formatting/codeAction arms removed |
| Capabilities = implemented set only | Measured | `p4_s1_initialize_capabilities_only_implemented` |
| didOpen/didChange/didClose diagnostics | Measured | incl. D1 single-`E-TYPE` pin, stale-diagnostic clearing, close→`[]` |
| completion / hover / definition / references / rename | Measured | `p4_s1_completion_returns_items`, `_hover_returns_content`, `_definition_references_rename_roundtrip` |
| `documentSymbol` real + UTF-16 | Measured | `p4_s1_document_symbol_utf16_and_normalized`; parser-backed, replaces fabricated line scan |
(\|) `--check --json` CLI | Measured | schema/exit 0/1/2, Legacy↔`--arena` parity controls |
| Analysis panic containment | Measured | `p4_s1_analysis_panic_does_not_kill_server` |
| S1 controls, debug | **19/19** | 0.66s |
| S1 controls, release | **19/19** | 0.90s |
| Mutation gate | **6/6 killed, 6/6 restored byte-identical** | `tools/mutations/p4-s1-lsp-contract-2026-12-27.json` |
| Full debug chain | **5106 passed / 0 failed / 51 ignored** (330 binaries) | `target/p4_s1_debug_chain.log` |
| Full release chain | **5092/7/51 raw; all 7 flakes re-verified green → effective 5099/0/51** | `target/p4_s1_release_chain.log` + isolated re-runs |
| Freeze | Done | `live19_20261227` — 592/592 `.rs`, `diff_count=0` |

## Declared limits (per prereg §5, unchanged)

- No formatter, code actions, semantic tokens, range formatting,
  workspace symbols, or execute commands — unadvertised, `-32601`.
- documentSymbol covers top-level `دالة`/`داله`/`متغير` only.
- LSP workspace: in-memory open documents only; no project index.
- `--check --json`: lint-channel diagnostics only; never compiles.
- Single-client stdio `Content-Length` transport; Windows measured;
  POSIX unmeasured.
- The 7 release-chain flakes are recorded as load-induced (a concurrent
  agent chain ran on the same machine); a clean-room release re-run is
  desirable but not claimed here.

## Evidence

- Preregistration (frozen):
  `docs/compiler/AO-P4-S1-LSP-CONTRACT-PREREG-01.md`
  (SHA-256 `6068F35CF7FE6192467D7DD9B6F03235185CD40C32283B1924D966DB81D750AD`).
- Controls: `tests/p4_s1_lsp_contract_controls.rs` (SHA-256
  `EF1CB2264FDE05C7BF5C8507E5390AEE60DF3DF1CFEC28254703F1A555CEDD65`).
- Mutation manifest (SHA-256
  `CABD825081D2643BB74882A5960740888DE1455945E7EA0CDA2F08EE84B7C04A`,
  6 entries); report `target/mutation_gate/p4_s1_lsp_contract_report.json`
  (SHA-256 `26D98994DA2B5E6C3F5DA87EA0FE88C3D00CA178AE5B34960BB85422C5BC0814`).
- Snapshot: `%TEMP%\shahin_snap_live19_20261227` · hashes
  `%TEMP%\snap_live19_hashes_20261227.txt` (592/592 `.rs`, `diff_count=0`).
- Results: `docs/compiler/RESULTS_P4_S1_LSP_CONTRACT.md`.
