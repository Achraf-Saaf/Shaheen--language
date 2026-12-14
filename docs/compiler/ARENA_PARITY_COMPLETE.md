# Arena / Legacy Semantic Parity — COMPLETE

**Status: DONE (2026-08-07)**

Both semantic pipelines now report **zero** diagnostics on the self-host
program `compiler/combined_self_host.sha`:

```
Baseline                       Legacy   Arena   Gap
raw (production behavior)          0       0      0
```

Verified by `parity::tests::rc4_bisect` over the full source
(`RC4_START=1 RC4_END=2282`):

```
RC4_BISECT range=1..2282 legacy=0 arena=0
```

## Error Count History

| Stage | Arena errors | Legacy errors | Action |
|-------|--------------|---------------|--------|
| baseline | 449 | 0 | — |
| after RC1 (builtin registry) | 179 | 0 | shared `src/builtin_registry.rs` |
| after RC3 (forward declarations) | 149 | 0 | two-pass `pre_register_functions` |
| after RC2 (`'+'` on `Str`) | 9 | 0 | operator spec signed + aligned typing |
| after RC4 (self-host source fixes) | 0 | 1 | 9 type fixes in `combined_self_host.sha` |
| after override-leak fix | 0 | 0 | snapshot `var_type_overrides` |
| after ownership branch fix | 0 | 0 | per-branch ownership snapshots |
| **FINAL** | **0** | **0** | — |

## Root Causes Resolved

| RC | Category | Root Cause | Errors |
|----|----------|-----------|--------|
| RC1 | A-Registration | Arena lacked the compiler-internal builtin registry | 276 |
| RC2 | C-TypeResolution | `'+'` rejected on `Str` operand | 134 |
| RC3 | B-NameResolution | forward references before definition (single-pass Arena) | 30 |
| RC4 | C-TypeResolution | type mismatch (Str vs Number / struct) | 9 |

## The Two Final Fixes (Legacy side)

1. **Variable type override leakage** — `var_type_overrides` (a single global
   map filled by `قيمة = تحليل_تعبير_كامل(م)` in `تحليل_بيان_متغير`) leaked
   across functions, making later `بيان` analyses see `قيمة` as a Number where
   it is a `نص`. Fix: snapshot/restore the map around the function body in
   `analyze_function_statement`.
2. **Ownership leakage across conditional branches** — statement-level
   conditionals did not restore ownership between mutually exclusive branches
   (unlike `analyze_if_expression`), producing 5 false `Moved Value 'س'`
   diagnostics in `المفردة_التالية`. Fix: `take_snapshot` / `restore_snapshot`
   around each branch and the default arm in
   `analyze_conditional_expression`, plus a scope/restore handler for
   `BlockExpression` in `analyze_expression_inner`.

## Lessons Learned

- A "type mismatch" diagnostic can be a cascade of one root cause; classify,
  never patch symptom-by-symptom.
- Pipeline-global mutable maps (like `var_type_overrides`) are a latent
  cross-function leak: scope them per function.
- Ownership tracking must treat statement-level conditional branches as
  mutually exclusive paths and restore state per arm — otherwise the first
  arm's moves poison the second.
- Differential testing (`legacy` vs `arena` on identical input) is the only
  reliable gate for semantic parity.

## Verification

- `cargo test -j 2 --lib parity::` — 3 passed (incl. `rc4_bisect`).
- Full lib suite: **1154 passed, 0 failed, 7 ignored** (later state reports
  grew past this; no failures).
- `cargo xtask parity-report` on the self-host program reports
  `arena_semantic_errors == 0`; wire as a CI gate (`semantic-parity`).

## Related Documents

- `ARENA_PARITY.md` — the root-cause tracking ledger that led to this record.
- `compiler/combined_self_host.sha` — the self-host program now accepted by
  both pipelines.
- `src/semantic/mod.rs` — legacy analyzer (home of the two final fixes).
- `src/semantic_arena.rs` — arena analyzer (RC1–RC3 fixes).
- `src/parity.rs` — differential parity test harness.
