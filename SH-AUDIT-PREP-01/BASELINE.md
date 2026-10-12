# BASELINE.md — reproducible baseline before the audit

Purpose: give the auditor a known starting state so that any failure they see
during the audit can be separated from a **pre-existing** failure. Every command
below was run read-only on the working tree; no tracked file was modified.

The raw captured outputs are bundled under `bundle/evidence/` (same filenames as
listed here). The originals also live at
`C:\Users\user\AppData\Local\Temp\opencode\sh_audit_probe\`.

---

## 1. Toolchain

| Item | Value |
|---|---|
| Date captured | 2026-10-09 |
| HEAD | `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` (2026-09-07) |
| Branch | `milestone/i9.3` |
| `cargo --version` | `cargo 1.97.1 (c980f4866 2026-06-30)` |
| `rustc --version` | `rustc 1.97.1 (8bab26f4f 2026-07-14)` |
| host | `x86_64-pc-windows-gnu` |
| working dir for tests | `A:\wtd\wtd` |

## 2. Required environment

`wtd/.cargo/config.toml` selects `gcc.exe` (GNU target) and `lld-link.exe` (MSVC
target). `build.rs` reads `SHAHIN_LLVM_PREFIX`. Without it the crate does not
build. The LLVM archive in this repo is nested one level deeper than its name:

```powershell
$env:SHAHIN_LLVM_PREFIX = "A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc"
$env:PATH               = "A:\wtd\wtd\w64devkit\bin;$env:SHAHIN_LLVM_PREFIX\bin;$env:PATH"
$env:LIB                = "A:\wtd\wtd\dummy_libs;$env:SHAHIN_LLVM_PREFIX\lib"
cd A:\wtd\wtd
```

Notes:
- `-j1` is used throughout to avoid a paging failure (`os error 1455`) on this
  host.
- The LLVM prefix must contain `bin/lld-link.exe`, `bin/llc.exe`, `bin/clang.exe`,
  `bin/llvm-lib.exe`, `bin/llvm-mc.exe`, and `lib/`.
- `wtd/src/qamar/runtime.c` and the external LLVM/gcc toolchain are only needed
  for programs that reach full codegen. Unit tests and most integration tests do
  not need them; the gate E2E test does reach the backend marker.

Any command below is prefixed with the env block and `cargo test -j1`.

## 3. Baseline results

### 3.1 Whole library (`src/` unit + inline tests)

Command: `cargo test -j1 --lib`
Log: `base_lib_all.txt`

```
test result: FAILED. 1626 passed; 61 failed; 7 ignored; 0 measured; 1606 filtered out
```

61 failures = 58 in the ownership-gate module + 3 unrelated. The 3 unrelated
pre-existing failures are:

| Test | Module |
|---|---|
| `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl` | `arena_to_mir.rs` |
| `lexer_audit::arabic_character_tests::test_arabic_in_context` | `lexer_audit` |
| `lexer_audit::mixed_identifier_tests::test_arabic_english_mixed` | `lexer_audit` |

### 3.2 Ownership gate unit battery (isolated)

Command: `cargo test -j1 --lib -- ownership_gate`
Log: `base_lib_ownership_gate.txt`

```
test result: FAILED. 30 passed; 58 failed; 0 ignored; 0 measured; 1606 filtered out
```

The gate module contains 88 `#[test]` functions (`ownership_gate.rs`). This
contradicts decision-doc claims that the gate suite is green.

### 3.3 Ownership gate subprocess E2E

Command: `cargo test -j1 --test ownership_gate_e2e_halt`
Log: `base_ownership_gate_e2e_halt.txt`

```
test result: FAILED. 1 passed; 3 failed; 0 ignored; 0 measured
```

| Test | Result | Why |
|---|---|---|
| `unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures` | **pass** | only asserts no `NO VERDICT` string and exit 1 for the field-borrow fixture |
| `accept_borrow_continues_into_backend` | **fail** (`:70`) | binary prints no `ACCEPT`; `b23_probe_borrow.sha` is rejected by legacy `borrow_check` with `[errorE40001] مرجع معلق` (dangling reference) |
| `reject_field_borrow_halts_1_before_backend` | **fail** (`:55`) | binary prints no `HARD REJECT`; `b23_probe_field_borrow.sha` instead reaches the backend marker `4c️⃣` (legacy path accepts it) |
| `accept_simple_program_continues_into_backend` | **fail** (`:70`/analogous) | binary prints no `ACCEPT` |

Root cause, verified: the gate pass is never registered in the pipeline (§2.2 of
`ARCHITECTURE.md`), so the strings `ACCEPT` / `HARD REJECT` / `NO VERDICT` are
never emitted by the shipping binary. The E2E suite tests a gate that is not
reachable from the CLI.

**Environment note.** An earlier capture in a shell without LLVM reported 0 passed
/ 4 failed. With LLVM present (this capture) the fourth test passes, because the
field-borrow fixture exits 1 on the legacy MIR error rather than on the gate.
The auditor should reproduce in one environment and record it; the count is
environment-sensitive only for the test that checks exit codes.

### 3.4 Ownership / security integration suites

All commands are `cargo test -j1 --test <name>`.

| Suite | Result | Log |
|---|---|---|
| `sh_soundness_audit` | 3 passed / 0 failed | `base_sh_soundness_audit.txt` |
| `foundation_audit` | 41 passed / 0 failed | `base_foundation_audit.txt` |
| `sh_audit_e4_control_flow` | 1 passed / **1 failed** | `base_sh_audit_e4_control_flow.txt` |
| `ownership_tests` | 8 passed / 0 failed | `base_ownership_tests.txt` |
| `ownership_move` | 3 passed / 0 failed | `base_ownership_move.txt` |
| `ownership_borrow` | 5 passed / 0 failed | `base_ownership_borrow.txt` |
| `ownership_edge_cases` | 32 passed / 0 failed | `base_ownership_edge_cases.txt` |
| `ownership_memory_safety` | 28 passed / 0 failed | `base_ownership_memory_safety.txt` |
| `ownership_type_safety` | 32 passed / 0 failed | `base_ownership_type_safety.txt` |
| `ownership_concurrency` | 28 passed / 0 failed | `base_ownership_concurrency.txt` |
| `ownership_stress_tests` | 18 passed / 0 failed | `base_ownership_stress_tests.txt` |
| `partial_move` | 15 passed / 0 failed | `base_partial_move.txt` |
| `ownership_r3b` | 17 passed / **1 failed** | `base_ownership_r3b.txt` |
| `ownership_r3b6` | 21 passed / 0 failed | `base_ownership_r3b6.txt` |
| `ownership_r4_gates` | 15 passed / 0 failed | `base_ownership_r4_gates.txt` |
| `ownership_r8_gates` | 4 passed / 0 failed | `base_ownership_r8_gates.txt` |
| `test_ownership_regression` | 6 passed / 0 failed / 7 ignored | `base_test_ownership_regression.txt` |
| `e033_mir_validator_pipeline` | 9 passed / 0 failed | `base_e033_mir.txt` |

## 4. Pre-existing failures (do not attribute to the audit)

These existed at baseline. Reproduce them before writing new tests.

1. **58 gate unit failures** — names begin `ownership_gate::tests::` (e.g.
   `ac_borrow_canonical_borrow_is_bound_and_satisfied`,
   `ac_move_clean_string_transfer_is_classified_true_move_satisfied`,
   `dblfree_second_move_of_consumed_is_r2`,
   `pristine_fixture_accept_is_fully_detector_verified`,
   `run_pass_accept_maps_to_success_after_dblfree_closure`,
   `e8_oga_07_diagnostic_carries_hierarchy_and_location`).
   Representative panic: `assertion failed: report.provenance_verified`,
   `assertion \`left == right\` failed: provenance cross-check holds on the
   pristine fixture`.
2. **3 unrelated lib failures** — listed in §3.1.
3. **`ownership_r3b`** — `r3b_b41_real_locations_flow_into_pass_engine`, panics at
   `tests/ownership_r3b.rs:488` with `assertion \`left == right\` failed`.
4. **`sh_audit_e4_control_flow`** — `sh_audit_cfor_continue_semantics`, panics at
   `tests/sh_audit_e4_control_flow.rs:704`.
5. **3 gate E2E failures** — listed in §3.3.

Notably **green** at baseline (so a failure there during the audit is a new
finding, not a pre-existing one): all `ownership_*` suites except `ownership_r3b`,
`foundation_audit`, `sh_soundness_audit`, `e033_mir_validator_pipeline`.

## 5. Weak / non-asserting checks to be aware of

- `sh_soundness_audit::sh_audit_1_triage` ends with
  `assert!(finding_count == 0 || true, ...)` (`tests/sh_soundness_audit.rs:243`).
  The assertion can never fail, so "3 passed" does **not** mean the triage probes
  found nothing. The other two tests in that file do assert
  (`assert!(fails.is_empty(), ...)`).
- `ownership_gate_e2e_halt` asserts on printed verdict strings that the shipping
  binary never prints, so its green path is unreachable by construction.

## 6. Reproduction command (copy/paste)

```powershell
$env:SHAHIN_LLVM_PREFIX = "A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc"
$env:PATH               = "A:\wtd\wtd\w64devkit\bin;$env:SHAHIN_LLVM_PREFIX\bin;$env:PATH"
$env:LIB                = "A:\wtd\wtd\dummy_libs;$env:SHAHIN_LLVM_PREFIX\lib"
Set-Location A:\wtd\wtd

cargo test -j1 --lib
cargo test -j1 --lib -- ownership_gate
cargo test -j1 --test ownership_gate_e2e_halt
cargo test -j1 --test ownership_r3b
cargo test -j1 --test sh_audit_e4_control_flow
cargo test -j1 --test sh_soundness_audit
```
