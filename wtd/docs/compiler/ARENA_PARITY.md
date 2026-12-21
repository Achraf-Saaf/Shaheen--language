# Arena Semantic Parity — Root Cause Tracking

> **Note (2026-12-13):** The Arena pipeline is the primary path for
> `compiler/combined_self_host.sha`. That file must be compiled with
> `--arena` (e.g. `shahin --arena compiler/combined_self_host.sha`).
> The legacy pipeline does not accept it. Do not invest further in the
> legacy route for this file.


Objective: drive the Arena pipeline's semantic divergence vs Legacy to **zero** on
`compiler/combined_self_host.sha`, so that Legacy can be removed at low risk.

Every arena diagnostic is a **Contract Violation**: the two pipelines must be
semantically equivalent. A divergence is a root cause to classify — never a
random fix.

## Measurement

Tool: `cargo xtask parity-report [FILE]` (writes `certs/parity/latest.json`).

Two baselines (both pipelines run on identical input per baseline):
- `raw` — the source as-is. This is what the real compiler binary does
  (`load_stdlib` does not concatenate the stdlib; legacy knows compiler
  builtins from `src/semantic/builtins.rs`).
- `+stdlib-header` — the stdlib header text prepended (remediation path: it
  shows how much the gap shrinks if Arena is fed the extern declarations).

## Current State (2026-08-07 → after RC2)

```
Baseline                       Legacy  Arena   Gap
raw (production behavior)          0       9      9
+stdlib-header (remediation)       4      11     11
```

## Parity Progress (raw production baseline)

```
Root cause                   Baseline  Current
RC1 builtin registry             276        0
RC2 '+' on Str                   134        0
RC3 forward references            30        0
RC4 type mismatch                  9        9
OVERALL (arena errors)           449        9
```

Progress bar: 449 → 179 (RC1 DONE) → 149 (RC3 DONE) → 9 (RC2 DONE) → 0 (RC4).

## Root Cause Table

Counts are from the `raw` baseline (production behavior) unless noted.
Current counts are the post-RC2 state.

| RC | Category | Root Cause | Errors (baseline) | Errors (current raw) | Errors (current +stdlib) | Evidence |
|----|----------|-----------|-------------------|----------------------|--------------------------|----------|
| RC1 | A-Registration | Arena lacked the compiler-internal builtin registry (mirror of `semantic::builtins`) | 276 | **0** | **0** | FIXED: shared `src/builtin_registry.rs` + `SemanticArena::register_builtins`; also dropped 136 false "wrong argument count" errors (ownership-slot count is not arity; legacy never arity-checks builtins) |
| RC3 | B-NameResolution | Forward references: calls before definition; Arena is single-pass, Legacy pre-registers | 30 | **0** | **0** | FIXED: `SemanticArena::pre_register_functions` (RC3 Pass 1) registers top-level non-generic function signatures before the analysis walk; Pass 2 re-registers with fully-resolved types. Resolved: اضف_تعبير×14, اضف_تشخيص×4, اضف_بيان×2, تحليل_تعبير×8, تحليل_بيان×1, اسم_نوع_رقم×1 |
| RC2 | C-TypeResolution | `'+'` rejected on `Str` operand; Legacy accepts | 134 | **0** | **0** | FIXED (2026-08-07): spec/03_operators.md signed — `Str+Str→Str` concat, numeric+numeric→number, any other operand pair = Compile Error, no implicit conversions. Aligned in both pipelines: `SemanticArena::result_type_for_operator`/`visit_infix_expression` and legacy `is_numeric_for_add` (+ `Str+Str→Str`). Count previously 140; was 134→140 as RC1 concretized builtin return types |
| RC4 | C-TypeResolution | type mismatch (Str vs Number / struct) | 9 | 9 | 11 | "عدم تطابق النوع: توقع Str ولكن وجد Number"; likely cascades from RC1/RC2 |
| — | C-TypeResolution | wrong argument count | 0 | 0 | 0 | — (builtin arity deliberately lenient, matches legacy) |

Total current raw 9 = 0 (RC2) + 9 (RC4).

## Fix Order (drives 449 → 0)

1. **RC1 — DONE (449 → 179)**: extracted the builtin data from
   `src/semantic/builtins.rs` into a shared `src/builtin_registry.rs` SSOT
   (ownership signatures + return-type names + derived `BuiltinDef` API);
   `semantic::builtins` is now a re-export facade. `SemanticArena::analyze`
   calls `register_builtins()`; `visit_identifier` consults the registry before
   emitting "متغير غير معرّف"; builtin arity is not enforced (legacy doesn't).
2. **RC3 — DONE (179 → 149)**: two-pass registration in `SemanticArena`.
   Pass 1 (`pre_register_functions`) registers all top-level non-generic
   function signatures before the walk; Pass 2 (the existing walk) analyzes
   bodies, so forward calls resolve via `function_registry`. This also enables
   recursion / mutual recursion / call-anywhere ordering.
3. **RC2 — DONE (149 → 9)**: spec decision signed as `spec/03_operators.md`
   (`Str+Str→Str`, numeric+numeric→number, else Compile Error, no implicit
   conversions); aligned operator typing in both pipelines. Full lib suite:
   1138 passed, 12 failed (only the pre-existing `ownership_guard` baseline);
   integration `test_arena_e2e` (44) + `self_host_full_check` (1) pass. Also
   rewrote the two invalid golden LLVM programs (`llvm/boolean`,
   `llvm/comparison` used `س + ص` on bools — now spec-illegal) and regenerated
   their `expected.ll`.
4. Re-measure and re-classify the remaining 9 type mismatches.

Progress bar: 449 → 179 (RC1) → 149 (RC3) → 9 (RC2) → 0 (RC4) (actual deltas come from parity-report).

## Regression Protection (after parity reaches 0)

`cargo xtask parity-report` on the self-host program must report
`arena_semantic_errors == 0`; wire it as a CI gate (`semantic-parity`) so no
PR can reopen the Legacy/Arena gap. Until then, snapshot `certs/parity/*.json`
tracks the trend.

## Known Parity Gaps (documented, not ported)

- **Direct struct/array field closure calls** (`ح.ف()` / `م[0]()`): the Arena
  route lowers these as MethodCall with captures prepended and runs them in
  scope without double free (see `AO-ARENA-LOOP-SCOPE-01-PREREG-01.md`). The
  Legacy route does not support them at all: a direct call fails with
  `E20001` (method not found in struct), and the variable-binding form
  (`متغير ف = ح.ف` then `ف()`) fails with `E20004` (cannot prove called value
  has a safe function type). The Legacy route lacks the closure-field binding
  infrastructure (`place_closure_binding` / `local_closure_binding`), so full
  parity would require a large port. No port is planned; the Arena route is the
  authority.

## Related Documents

- `legacy_pipeline_reference.md` — the legacy pipeline archive and the
  phased removal plan (Phase 1 = this parity work).
- `src/builtin_registry.rs` — the shared builtin SSOT (legacy facade:
  `src/semantic/builtins.rs`; arena consumer: `SemanticArena::register_builtins`).
- `compiler/TRANSITIONAL_MIGRATION_PLAN.md` — in-code transitional adapters.
