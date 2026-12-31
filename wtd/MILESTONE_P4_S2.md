# MILESTONE — P4/S2: CLI diagnostics truth (compiler side)

**Date:** 2026-12-27 · **Status:** S2 slice closed by measurement in
debug and release; **P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Arena undefined-name diagnostics carry `[E20001]` | Measured | `error_coded(..., SEM_UNDEFINED_VARIABLE)` at both `semantic_arena.rs` sites; bullets print `- [E20001] متغير غير معرّف: … (السطر L، العمود C)` |
| Legacy `--> file:L:C` positions real | Measured | `--> probe.sha:2:10` / `:3:10`; pinned, no `1:1` fabrication (DEBT-E2E-06 confirmed closed) |
| Arena `(السطر L، العمود C)` positions real | Measured | pinned; honest absence still allowed for node-less diagnostics |
| `src/main.rs` mojibake repaired | Measured | 179 lines restored to UTF-8; byte-scan signature = **0** hits; `src/bin/check_{chars,sha_chars}.rs` 2 hits decoded losslessly; `src/bin/` scan = 0 |
| Arena banner readable | Measured | `❌ أخطاء التحليل الدلالي (Arena):` — no `â`/`Ø`/`Ù`/C1 signature in output |
| `--check --json` codes + UTF-16 ranges | Measured | `E-UNKNOWN-NAME`, 0-based lines, char-exact ranges, `summary`/`version`, exit 0/1 |
| Legacy ↔ `--arena` JSON parity | Measured | diagnostics byte-identical on probe corpus |
| `--force` gating unchanged | Measured | semantic gate hint without it; `[FORCE-DIAGNOSTIC-ONLY]` + exit 1 with it |
| Imported-file attribution | Measured | arena prints `--> \\?\…\helper.sha:2:10`; legacy absence is honest (does not descend into imported bodies — declared boundary) |
| `--check --json` ↔ LSP agreement gate | Measured | `tests/tooling_agreement.rs` — frozen `(code, severity, UTF-16 range)` multiset key over 7-case corpus + expected-code pins + route parity |
| S2 controls, debug | **10/10 + 2/2** | 14.09s / 1.73s |
| S2 controls, release | **10/10 + 2/2** | 8.81s / 0.47s |
| Mutation gate | **5/5 killed, 5/5 restored byte-identical** | `tools/mutations/p4-s2-cli-diag-truth-2026-12-27.json` → `target-s2/mutation_gate/p4s2_report.json` |
| Full debug chain | **5118/0/51 effective** (raw 5107/11/51; 11 = p3_f4 `CARGO_TARGET_DIR` artifact, re-verified 12/12) | `s2_chain_debug.log` |
| Full release chain | **5113/0/51 effective** (raw 4905/208/51; 208 = exe-swap build-window artifact across 29 targets, all re-verified green) | `s2_chain_release.log` + `s2_release_refail.log` |
| Freeze | Done | `live20_20261227` — **594/594** `.rs`, `diff_count=0` |

## Declared limits (per prereg §5, unchanged)

- Only undefined-name diagnostics gained a code; other uncoded arena
  diagnostics remain honestly uncoded.
- `--check --json` remains lint-channel only; the run path remains a
  compile pipeline — channels are not merged.
- Mojibake repair limited to `src/main.rs` + the two `src/bin` hits.
- Legacy `-->` columns are byte columns; `--check --json`/LSP ranges are
  UTF-16 char columns — both real; agreement key covers the lint/LSP
  pair only (recorded observation).
- Legacy route does not analyse imported function bodies (honest
  absence); arena does and attributes correctly.
- No formatter/codeAction/semanticTokens; **P4 and P5 remain open**;
  `CAUTION` remains.

## Evidence

- Preregistration (frozen):
  `docs/compiler/AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01.md`
  (SHA-256 `5B904BED727CAA0CF54F8AB364D7AF0EC9486788DAE095A4B75C8CFAD796EE97`).
- Controls: `tests/p4_s2_cli_diag_truth_controls.rs`
  (SHA-256 `B4F935B4F228A2B9B4638EBCAEF4F0C9DC6F2125FD5D537F27DB7A011332ABD0`),
  `tests/tooling_agreement.rs`
  (SHA-256 `6A2B60F88DA5DC06C5CC5CD0A702C69D755A2264CEA130BA9F14A25D573EE9D5`).
- Mutation manifest (SHA-256
  `434836C65B20646FB4C3F2D2F6257F557E11ABD38C9491DEBF80FAED711C18CA`).
- Results: `docs/compiler/RESULTS_P4_S2_CLI_DIAG_TRUTH.md`.
- Freeze: `%TEMP%\shahin_snap_live20_20261227` +
  `%TEMP%\snap_live20_hashes_20261227.txt` (**594/594** `.rs`,
  `diff_count=0`).
