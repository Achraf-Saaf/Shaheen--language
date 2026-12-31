# RESULTS — P4/S2 CLI Diagnostics Truth

**Slice:** P4 / S2 — compiler truth for CLI diagnostics (IDE plan M4:
DEBT-E2E-05/06/07).
**Preregistration:** `docs/compiler/AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01.md`
(frozen before production changes).
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.
**P4 is not closed; P5 re-certification has not run.**

## 1. What changed (production)

- `src/semantic_arena.rs` — the two undefined-name diagnostic sites
  (~lines 10768 and 10805) now report through
  `error_coded(..., SEM_UNDEFINED_VARIABLE)` instead of uncoded `error()`,
  so arena run-path bullets carry the stable `[E20001]`-class code that the
  legacy route already emitted for the same fact. Diagnostics that were
  honestly uncoded remain uncoded (prereg §1.1 boundary).
- `src/main.rs` — **179 lines** of double-encoded mojibake string literals
  restored to proper UTF-8 Arabic/emoji (mechanical cp1252/C1 round-trip,
  per-line verified; 0 undecodable lines). Includes the arena banners at
  former lines 1956/1958/1996/2003 and all progress/stat templates on the
  run path.
- `src/bin/check_chars.rs`, `src/bin/check_sha_chars.rs` — the two single
  mojibake hits prereg §1.3 anticipated; both decoded losslessly
  (`Ù†Øµ` → `نص`).
- Post-fix invariant verified: byte scan of `src/main.rs` for the
  re-encoding signature (`â`/`Ø`/`Ù` lead chars or C1 controls
  U+0080..=U+009F) finds **0** lines; `src/bin/` scan also **0**.

## 2. Measured behaviour after the fix

Probe (frozen, prereg §0):
`دالة الرئيسي() {\nاطبع(كلب)\nاطبع(كلب2)\nأرجع 0\n}` in a scratch CWD.

- **Legacy run path:** `[errorE20001] المتغير 'كلب' غير معرّف` with
  `--> probe.sha:2:10` and `--> probe.sha:3:10` — real 1-based
  line/column, no `1:1` fabrication (DEBT-E2E-06 confirmed closed,
  pinned by control).
- **Arena run path:** `- [E20001] متغير غير معرّف: كلب (السطر 2، العمود 10)`
  and `كلب2` at line 3 — coded bullets with real positions
  (DEBT-E2E-05 closed on the run path).
- **`--check --json` (both routes, byte-identical diagnostics):**
  `code: "E-UNKNOWN-NAME"`, `severity: "error"`, 0-based UTF-16 ranges
  (`range.start.line` 1/2, `start.character` 5, end 8/9 covering the
  identifier only), `source`/`file` attribution correct, `summary` and
  `version` fields present, exit 1 on errors / 0 on clean.
- **`--force`:** unchanged — without it the arena route exits at the
  semantic-error gate with the `استخدم --force` hint; with it the route
  continues diagnostics-only to the ownership gate and still exits 1,
  marked `[FORCE-DIAGNOSTIC-ONLY]`.
- **Imported-file attribution (arena):** an undefined name inside
  `helper.sha` imported by `imp2.sha` prints
  `--> \\?\C:\...\helper.sha:2:10` — real position in the real file,
  never a fabricated `imp2.sha` position. **Declared observation:** the
  legacy route does not descend into imported function bodies, so the
  same program compiles clean there (honest absence, allowed by prereg
  control 9; recorded as a coverage boundary, not relaxed).
- **`--check --json` / LSP channel:** both call `lsp::lint::analyze`, so
  they are the same channel by construction; the differential gate
  (§3) proves the multisets agree on the frozen corpus anyway.

## 3. Controls (frozen; debug + release)

`tests/p4_s2_cli_diag_truth_controls.rs` — 10 controls spawning the real
`shahin` binary:

| # | control | result |
|---|---------|--------|
| 1 | `p4_s2_legacy_positions_are_real` | PASS dbg+rel |
| 2 | `p4_s2_arena_bullets_carry_code_and_position` | PASS dbg+rel |
| 3 | `p4_s2_arena_banner_is_readable_arabic` | PASS dbg+rel |
| 4 | `p4_s2_main_rs_has_no_double_encoded_literals` | PASS dbg+rel |
| 5 | `p4_s2_check_json_codes_and_utf16_ranges` | PASS dbg+rel |
| 6 | `p4_s2_check_json_route_parity` | PASS dbg+rel |
| 7 | `p4_s2_clean_program_exit0_both_routes` | PASS dbg+rel |
| 8 | `p4_s2_multi_error_positions_distinct` | PASS dbg+rel |
| 9 | `p4_s2_imported_file_position_attribution` | PASS dbg+rel |
| 10 | `p4_s2_force_flag_still_gated` | PASS dbg+rel |

`tests/tooling_agreement.rs` — the §1.4 differential gate:

| # | control | result |
|---|---------|--------|
| 11 | `tooling_agreement_corpus` (7 frozen cases: valid, undefined-name, type-mismatch, ownership-error, syntax-error, multi-error, imported-file) | PASS dbg+rel |
| 12 | `tooling_agreement_route_parity` | PASS dbg+rel |

Corpus agreement key (frozen): multiset of
`(code, severity, range.start.line, range.start.character,
range.end.line, range.end.character)`; each case additionally pins its
expected sorted code list so a classifier regression cannot hide behind
channel parity. Message text equality is NOT required (prereg §1.4).

Measured: debug **10/10 + 2/2** (14.09s / 1.73s); release
**10/10 + 2/2** (8.81s / 0.47s).

## 4. Mutation gate

Manifest: `tools/mutations/p4-s2-cli-diag-truth-2026-12-27.json`
(5 mutations, prereg §3). `--verify-only` anchors 5/5 OK; `--run`:

| mutation | killed by | restore |
|----------|-----------|---------|
| `p4s2-undefined-name-uncoded` (both arena sites → uncoded `error()`) | `p4_s2_arena_bullets_carry_code_and_position` | byte-identical |
| `p4s2-arena-bullet-drops-code` (`d.code` ignored in printer) | `p4_s2_arena_bullets_carry_code_and_position` | byte-identical |
| `p4s2-mojibake-banner-restored` (one banner literal re-mojibaked) | `p4_s2_arena_banner_is_readable_arabic` | byte-identical |
| `p4s2-lint-code-classifier-broken` (`arena_code` → constant) | `tooling_agreement_corpus` | byte-identical |
| `p4s2-legacy-position-dropped` (human renderer → constant `1:1`) | `p4_s2_legacy_positions_are_real` | byte-identical |

Report: `target-s2/mutation_gate/p4s2_report.json` — **killed 5/5,
restored 5/5**.

Note on mutation 4: `--check --json` and LSP share `lint::analyze`, so a
classifier break hits both channels identically; the gate is killed via
the frozen expected-code assertion added to `tooling_agreement_corpus`
(channel parity alone could not see it). This strengthens, not relaxes,
the prereg §1.4 key.

## 5. Full chains

Builds/tests ran in isolated `CARGO_TARGET_DIR=target-s2` because a
concurrent agent chain held `target/` locks; no concurrent cargo ran
during these chains.

- Debug chain: `cargo test --offline --no-fail-fast -j 6` in isolated
  `CARGO_TARGET_DIR=target-s2` → **332 result lines, 5107 passed,
  11 failed, 51 ignored** raw (`s2_chain_debug.log`). All 11 failures are
  the single target `p3_f4_rust_cdylib_controls`: its nested fixture
  `cargo build` inherits `CARGO_TARGET_DIR` and looks for the cdylib under
  `rustlib/target/release/` — a harness/env artifact of the isolated
  target dir, not a code regression. Re-run of the same compiled test
  binary **without** `CARGO_TARGET_DIR` → **12/12 green** (30.06s).
  Effective debug chain: **5118 passed / 0 failed / 51 ignored**; every
  prereg §4 sensitive target green.
- Release chain: `cargo test --offline --release --no-fail-fast -j 6` in
  the canonical `target/` dir (no `CARGO_TARGET_DIR`, so the p3_f4
  fixture resolves natively) → raw **332 result lines, 4905 passed,
  208 failed, 51 ignored** (`s2_chain_release.log`). All 208 failures
  sit inside **29 targets** and share one cause: `cargo test` interleaves
  build and run, and the `shahin`/`shahin-lsp` binaries were being
  re-linked while spawn-dependent tests executed — failures are
  `Os { code: 2, kind: NotFound }` on `env!("CARGO_BIN_EXE_shahin")` or
  downstream gate-verdict mismatches in the same window
  (`target/release/shahin.exe` mtime 19:07 sits inside the failure
  window). All 29 targets were re-run after the build settled
  (`s2_release_refail.log`): **29/29 result lines, 0 failed** — every
  failure recovered, effective release chain **5113 passed / 0 failed /
  51 ignored**. Recorded as a load/build-window artifact, not a relaxed
  threshold; the same protocol was used for the P4/S1 release flakes.

Sensitive targets required green by prereg §4 (`dx2`–`dx7`,
`lsp_utf16_adversarial`, `p4_s1_lsp_contract_controls`, `p2_s1..s4`,
`p3_f1..f4`, `m5_diagnostic_surface_baseline`, `stdlib_*`, `ownership_*`,
`e10_*`): all green in both chains — in release the failing subset
(`p2_s2`–`p2_s4`, `p3_f1`–`p3_f4`, `p4_s1`, `p4_s2`, `ownership_*`,
`phase4_*`, `projected_return_release_parity`, …) re-verified green in
the re-run; the rest passed in-chain. `m5_diagnostic_surface_baseline`,
`dx2`–`dx7`, `lsp_utf16_adversarial`, `stdlib_*`, `e10_*` passed
in-chain on both profiles.

## 6. Declared boundaries (prereg §5, unchanged)

- Only undefined-name diagnostics gained a code; other uncoded arena
  diagnostics remain honestly uncoded.
- `--check --json` remains lint-channel only; the run path remains a
  compile pipeline — the channels are not merged.
- Mojibake repair limited to `src/main.rs` + the two `src/bin` hits
  (both lossless); other files out of scope (scan: 0 remaining hits in
  `src/bin/`).
- Legacy `-->` columns are byte columns while `--check --json`/LSP
  ranges are UTF-16 char columns — both are "real" positions; the
  frozen agreement key covers only the lint/LSP channel pair. Recorded
  as an observation, not a defect fixed in this slice.
- No formatter/codeAction/semanticTokens; P4 and P5 remain open;
  `CAUTION` remains.
