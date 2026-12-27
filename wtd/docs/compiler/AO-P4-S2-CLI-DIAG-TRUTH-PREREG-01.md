# AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (written after read-only baseline measurement, before any
production-code change for this slice).
**Slice:** P4 / S2 — compiler truth for CLI diagnostics (IDE plan M4):
coded arena semantic diagnostics on the run path, honest positions on both
routes, readable (non-mojibake) user-facing templates, and a differential
gate proving `--check --json` and the LSP agree.
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements against the tree at
HEAD `a2ee2a56` (P4/S1 committed) on 2026-12-27, using
`target/debug/shahin.exe` and the probe program
`دالة الرئيسي() { اطبع(كلب) اطبع(كلب2) أرجع 0 }` in a scratch CWD.

### Baseline findings (pre-change, measured)

- **B1 — DEBT-E2E-06 is already closed on this tree (legacy positions are
  real):** the legacy run path prints `[errorE20001] المتغير 'كلب' غير معرّف`
  with `--> p.sha:2:10` and `--> p.sha:3:10` — true 1-based line/column, not
  the constant `1:1` recorded in `AO-E2E-SWEEP-01.md`. No production change
  needed; pinned by a control so it cannot regress.
- **B1a — arena positions are already real:** the arena run path prints
  `- متغير غير معرّف: كلب (السطر 2، العمود 10)` and `كلب2` at line 3 — real
  positions (the M3/D-3 node-span work). The position half of DEBT-E2E-05
  is done.
- **B2 — DEBT-E2E-05 half-open: arena diagnostics lack stable codes on the
  run path.** `src/semantic_arena.rs::error()` pushes `code: None`; the two
  undefined-name sites (~lines 10768, 10807) use `error()` while
  `error_coded()` exists and is already used for e.g.
  `SEM_UNSUPPORTED_STDLIB`. `src/main.rs` (~line 1976) prints `[code]` only
  when `d.code` is `Some`, so the probe bullets carry no `[E20001]`-class
  identity even though `diagnostic::error_codes::SEM_UNDEFINED_VARIABLE`
  exists and the legacy route emits `errorE20001` for the same fact.
- **B3 — DEBT-E2E-07 still open on the run path:** `src/main.rs` contains
  **115 lines** matching the double-encoding signature (UTF-8 Arabic
  re-encoded as mojibake inside string literals), including the arena
  banners at lines 1956/1958/1996 and progress/stat templates. The arena
  probe output literally prints `âŒ Ø£Ø®Ø·Ø§Ø¡ Ø§Ù„ØªØ­Ù„ÙŠÙ„ Ø§Ù„Ø¯Ù„Ø§Ù„ÙŠ`
  instead of `❌ أخطاء التحليل الدلالي`. Byte-level recovery was verified
  feasible: each mojibake char maps back through cp1252/Latin-1/C1 controls
  to the original UTF-8 bytes (e.g. `â\x9dŒ` → `E2 9D 8C` → `❌`).
- **B4 — the machine-readable channel is already complete:**
  `shahin --check --json p.sha` emits `code: "E-UNKNOWN-NAME"` with UTF-16
  0-based ranges, **byte-identical diagnostics on Legacy and `--arena`**
  (route parity measured on the probe). `src/lsp/lint.rs::arena_code`
  already classifies arena messages into stable codes for that channel.
- **B5 — the M4.4 differential gate does not exist:** `tests/tooling_agreement.rs`
  and `tests/lsp_protocol.rs` are absent; no test compares `--check --json`
  output with LSP `publishDiagnostics`.
- **B6 — scope guard:** this slice touches only the run-path text surface
  (semantic diagnostic codes + `main.rs` templates) and adds test gates. It
  does NOT change the lint/LSP channel (already honest), does not add a
  formatter, and does not claim M5 budgets or P4/P5 closure.

## 1. Contract (frozen)

### 1.1 Coded arena semantic diagnostics (M4.1)

- The two undefined-name sites in `src/semantic_arena.rs` report through
  `error_coded(..., SEM_UNDEFINED_VARIABLE)` so the run path prints a
  stable `[E20001]`-class code alongside the existing real position.
- Diagnostics that already carry codes are unchanged; diagnostics that
  remain uncoded stay honestly uncoded (no fabricated codes). Widening
  the coded set beyond undefined-name is out of scope and recorded as a
  boundary.

### 1.2 Positions (M4.2)

- Legacy `--> file:L:C` positions must remain real (already true; pinned).
- Arena `(السطر L، العمود C)` positions must remain real (already true;
  pinned). Node-less diagnostics may still print no position — honest
  absence is allowed, fabricated positions are not.

### 1.3 Readable templates (M4.3)

- Every double-encoded string literal in `src/main.rs` is restored to its
  original UTF-8 Arabic (mechanical cp1252/C1 round-trip, verified
  per-line; any line that cannot be decoded losslessly is listed in the
  RESULTS document and fixed by hand, not skipped silently).
- Post-fix invariant: a byte scan of `src/main.rs` for the re-encoding
  signature finds **0** hits, pinned by a control.
- The two `src/bin/check_*.rs` single hits are included if they decode
  losslessly; otherwise recorded.

### 1.4 Differential gate (M4.4)

- New `tests/tooling_agreement.rs`: for a frozen corpus of programs
  (valid, undefined-name, type-mismatch, ownership-error, syntax-error,
  multi-error, imported-file), the multiset of `(code, severity,
  range.start.line, range.start.character, range.end.line,
  range.end.character)` produced by `shahin --check --json` equals the
  multiset produced by LSP `textDocument/didOpen` →
  `textDocument/publishDiagnostics`, on the default route. `--arena`
  parity for `--check --json` is asserted on the same corpus.
- Code identity is asserted at the `E-*` level used by both channels;
  message text equality is NOT required (the channels legitimately
  phrase differently) — recorded as the frozen comparison key.

## 2. Planned controls (frozen; ≥10; debug + release)

`tests/p4_s2_cli_diag_truth_controls.rs` spawns the real `shahin`
binary; `tests/tooling_agreement.rs` spawns `shahin-lsp` and `shahin`.

1. `p4_s2_legacy_positions_are_real` — probe → exit 1, two
   `[errorE20001]`-class diagnostics at `--> p.sha:2:10` and `3:10`.
2. `p4_s2_arena_bullets_carry_code_and_position` — `--arena` probe →
   exit 1, bullets contain `[E20001]` and `(السطر 2، العمود 10)` /
   line 3 for the second name.
3. `p4_s2_arena_banner_is_readable_arabic` — arena error output
   contains `أخطاء التحليل الدلالي` and contains no mojibake signature
   bytes (`â`, `Ø`, `Ù` sequences inside the banner line).
4. `p4_s2_main_rs_has_no_double_encoded_literals` — byte scan of
   `src/main.rs` finds 0 re-encoding-signature lines.
5. `p4_s2_check_json_codes_and_utf16_ranges` — `--check --json` probe →
   `E-UNKNOWN-NAME` ×2, 0-based UTF-16 ranges on lines 1–2, exit 1.
6. `p4_s2_check_json_route_parity` — default vs `--arena` JSON
   diagnostics byte-identical on the probe corpus subset.
7. `p4_s2_clean_program_exit0_both_routes` — valid program → exit 0,
   no error block, both routes.
8. `p4_s2_multi_error_positions_distinct` — three undefined names on
   lines 2/4/6 → three distinct real positions, no duplicated `1:1`.
9. `p4_s2_imported_file_position_attribution` — error inside an
   imported file prints `--> other.sha:L:C` (or honest absence), never
   a fabricated main-file position.
10. `p4_s2_force_flag_still_gated` — `--force` on the arena error path
   behaves exactly as before (exit semantics unchanged).
11. `tooling_agreement_corpus` (in `tests/tooling_agreement.rs`) — the
    §1.4 differential gate over the frozen corpus.
12. `tooling_agreement_route_parity` — `--check --json` default vs
    `--arena` diagnostic multisets equal on the corpus.

## 3. Planned mutation gate (frozen; ≥3; killed + byte-identical restore)

Catalog: `tools/mutations/p4-s2-cli-diag-truth-2026-12-27.json`.

1. `p4s2-undefined-name-uncoded` — `src/semantic_arena.rs`: revert the
   undefined-name `error_coded` to `error`; kills control 2.
2. `p4s2-arena-bullet-drops-code` — `src/main.rs`: arena bullet prints
   without the `[code]` arm; kills control 2.
3. `p4s2-mojibake-banner-restored` — `src/main.rs`: restore one
   double-encoded banner literal; kills controls 3/4.
4. `p4s2-lint-code-classifier-broken` — `src/lsp/lint.rs`: `arena_code`
   returns a constant; kills the agreement controls.
5. `p4s2-legacy-position-dropped` — legacy `-->` position print
   suppressed; kills control 1.

## 4. Full-chain and closure rules

- After controls pass in debug and release and the mutation gate is
  killed/restored, run complete debug and release chains with no
  concurrent cargo; record counts exactly. Sensitive targets
  (`dx2`–`dx7`, `lsp_utf16_adversarial`, `p4_s1_lsp_contract_controls`,
  `p2_s1..s4`, `p3_f1..f4`, `m5_diagnostic_surface_baseline`,
  `stdlib_*`, `ownership_*`, `e10_*`) must remain green.
- Closure docs: `docs/compiler/RESULTS_P4_S2_CLI_DIAG_TRUTH.md` +
  `MILESTONE_P4_S2.md`, STATUS/PLAN/TODO updates, snapshot freeze
  (`diff_count=0`), then commit/push under explicit authorization with
  explicit paths only.
- No threshold relaxed; measured gaps are fixed or declared.

## 5. Declared boundaries (frozen, measured; not relaxed)

- Only undefined-name diagnostics gain a code in this slice; other
  uncoded arena diagnostics remain uncoded (honest absence).
- Message text may differ between `--check --json` and LSP; only the
  frozen `(code, severity, range)` key must agree.
- `--check --json` remains lint-channel only; the run path remains a
  compile pipeline — this slice does not merge them.
- Mojibake repair is limited to `src/main.rs` (and the two `src/bin`
  single hits if lossless); other files are out of scope.
- No formatter/codeAction/semanticTokens; P4 and P5 remain open;
  `CAUTION` remains.
