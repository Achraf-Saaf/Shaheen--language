# HFL-01B Execution Report 01

Date: 2026-11-03
Repository: `A:\wtd\wtd`
Branch at inspection: `milestone/i9.3`
Baseline HEAD: `4b24bbea`

This report records implementation evidence after the signed HFL-01B decisions.
It does not modify or replace the signed decision record.

## Decision status

### D0 — Pipeline comparison verdict: CLOSED

* Replaced the old Parser/Declarations/Semantic-only pass rule with AND across
  every displayed comparison section.
* Added a regression test that injects MIR and LLVM IR mismatches while the
  front-end sections remain green; the overall verdict must be false.
* Rebuilt the `shahin` binary and reproduced P-13 through the actual CLI:
  `--compare` returned exit code 1 and displayed MIR and LLVM IR mismatches.

### D1 — Canonical lexicon: OPEN

The 49-to-35 canonical concept mapping and compiler/IDE parity work have not
been implemented in this slice. No reserved-word mapping was guessed.

### D2 — Pipeline default: IMPLEMENTED

* IDE React state now defaults `arena=false`.
* Tauri command fallback now defaults to Legacy.
* Arena remains explicitly selectable; it is not silently treated as production
  equivalent to Legacy.

### D3 — CLI and diagnostics contract: PARTIAL

Implemented:
* `--help` output.
* Unknown options fail closed with exit code 2.
* Missing values and invalid `--verify` / `--stop-after` values fail closed.
* Integer options reject malformed and zero counts.
* `--corpus` and `--crash-dir` require `--fuzz`; `--iterations` requires a
  supported mode.
* `--force` is now diagnostic continuation only: after the ownership gate has
  been evaluated, it exits before backend generation. A live CLI check returned
  exit code 1, printed `[FORCE-DIAGNOSTIC-ONLY]`, and created no `output.exe`.

Still open:
* A unified `--check --json` / `--diagnostics-format json` output contract.
* One canonical diagnostic-code registry shared by compiler, LSP and IDE.
* Quiet-by-default CLI output with explicit verbose detail controls.

### D4 — Standard-library resolution: CLOSED

* Removed source-file-parent and process-CWD-relative fallback paths.
* Resolution order is explicit `SHAHIN_STDLIB_DIR`, packaged executable-relative
  layouts, then Cargo's compile-time manifest root for development builds.
* Missing required standard-library files now stop compilation with exit code 2.
* Added a test proving resolution works when the source file is outside the
  project tree and all required files are present.

### D5 — Snapshot: BASELINE ALREADY COMMITTED

The signed local snapshot is `4b24bbea`. No push, reset, rebase, cleanup or
deletion was performed in this execution slice.

## Additional IDE/LSP work

* JSON-RPC notifications no longer receive response frames.
* `didOpen` and `didChange` publish `textDocument/publishDiagnostics`.
* Empty diagnostics clear stale editor markers; `didClose` also clears them.
* Rename URI parsing fails closed instead of redirecting invalid URIs to a
  fabricated `file:///input.sha`.
* Added a generic async transport loop and an in-memory Content-Length framing
  test proving a real `didOpen` stream emits exactly one diagnostics
  notification and no notification response.
* Formatting remains unadvertised/inert until a safe implementation exists.
* Tauri run scratch directories no longer receive redundant stdlib copies; the
  compiler's stable resolver owns stdlib selection.

## Verification evidence

| Check | Result |
|---|---:|
| Full library tests | 1981 passed, 0 failed, 7 ignored |
| Full `shahin` binary tests | 27 passed, 0 failed |
| LSP server unit/transport tests | 4/4 passed |
| DX-2 diagnostics gates | 12/12 passed |
| DX-3 completion gates | 13/13 passed |
| DX-4 hover probes | 12/12 passed |
| Regression harness tests | 18/18 passed |
| CLI argument tests | 5/5 passed |
| Standard-library loader tests | 1/1 passed |
| Tauri Rust `cargo check` (Windows GNU target) | passed |
| IDE `npm test` | 45/45 passed |
| IDE `npm run build` | passed; 593 KB main JS chunk warning |
| P-13 actual CLI comparison | exit code 1 on MIR/LLVM IR mismatch |
| `--force` actual CLI safety probe | exit code 1; no executable emitted |

The compiler still reports a substantial pre-existing warning set (115 library
warnings in the measured build). This slice did not attempt broad warning
cleanup because that would create unrelated churn.

## Remaining work / no false closure

1. Complete D1 canonical lexicon mapping and cross-surface parity tests.
2. Complete D3 JSON diagnostics schema, canonical error-code registry and
   quiet-by-default output contract.
3. Build and integrate a standalone `shahin-lsp` sidecar with Tauri, then run a
   complete initialize/open/change/shutdown handshake from the actual IDE.
4. Add a direct negative test for invalid rename URIs.
5. Run all integration and ownership-specific suites as a single release gate;
   this report's full library test pass does not certify runtime memory safety.

Safety status remains CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.
