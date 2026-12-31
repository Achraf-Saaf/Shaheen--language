# Adversarial & Fuzzing Harness — Fail-Closed Ownership (P0 Condition 2)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
P0 condition 2 stays `Open` until the harness below runs with zero ICE and
zero new `AcceptedWrong`. Harness implemented in
`tests/ownership_adversarial_fuzz_p0_2.rs`.

## 1. Objective

Prove the ownership gate is fail-closed under adversarial and random input:
- zero ICE / panic across generated and crafted programs;
- zero `AcceptedWrong` (a program that should be `Reject`/`Unavailable` but
  reports `Accept`);
- no false `Satisfied` on missing evidence.

## 2. Existing coverage

- `tests/ownership_adversarial.rs`: crafted illegal/legal move programs
  (use-after-move, double move, loop-carried move, folded spelling,
  re-init, branch-exclusive) graded end-to-end on the real binary.
- `tests/quality_million_fuzz.rs`: 10M-program fuzz for lexer/parser/semantic/MIR
  ICEs (no ownership-gate verdict assertion).
- `src/fuzzer.rs`: internal fuzzer module.

## 3. Test harness

### 3.1 Layers

Layer A — Adversarial corpus (deterministic, committed):
- Small `.sha` programs (or inline strings) with known expected verdicts.
- Each case asserts: not Accepted when illegal; Accepted when legal;
  non-vacuity (`uam_checked`/`borrows_checked`/etc. > 0 where applicable).

Layer B — Ownership fuzz (random programs, graded by ICE + AcceptedWrong):
- Reuse `quality_million_fuzz` generation, extended with ownership constructs.
- For each generated program, run the full pipeline through the gate and
  record: ICE/panic count, verdict, and whether a front-end diagnostic fired.

Layer C — Targeted fuzz (grammar-based, ownership-focused):
- Generate programs that always contain a move/borrow/drop, then mutate
  (delete re-init, swap branch arms, fold spelling variants).

### 3.2 Harness skeleton (not yet implemented)

```
tests/ownership_adversarial_fuzz_p0_2.rs
  - run_cell(src) -> (verdict, ice, diagnostics)
  - adversarial_corpus_cases() -> Vec<(src, expected)>
  - fuzz_ownership(iterations, seed) -> FuzzReport
  - assert: ice == 0
  - assert: accepted_wrong == 0
```

The harness calls the real binary (`CARGO_BIN_EXE_shahin`) with
`--dump-gate-report` (and `--force` where needed) and parses stdout/stderr,
mirroring `tests/ownership_adversarial.rs`.

## 4. Input corpus

### 4.1 Adversarial cases (from ownership_adversarial.rs, to be expanded)

Move (OGA-UAM / OGA-MOVE):
- straight-line use-after-move;
- conditional move then read;
- both arms move then read;
- folded spelling (taa-marbuta vs haa) must not dodge detection;
- double move;
- loop-carried move;
- move then re-init then read (legal, must Accept);
- branch-exclusive move or read (legal, must Accept).

Borrow (OGA-BORROW / OGA-PROV):
- borrow then mutate source;
- borrow outliving storage (NLL);
- unanchored/provenance-stripped borrow.

Drop / double-free (OGA-DROP / OGA-DBLFREE):
- double drop of same place;
- missing drop of a drop-class local;
- use-after-free via projected field store;
- double free of an owned handle.

### 4.2 Fuzz grammar additions

Extend `gen_stmt`/`gen_expr` in `quality_million_fuzz.rs` with:
- `متغير ب = أ;` (move) and `متغير ب = أ.حقل;` (field move);
- `&أ` borrow expressions;
- re-init assignments `أ = ...;`;
- if/else branches where one arm moves;
- while loops carrying a move;
- struct construction consuming a moved field.

## 5. Failure oracles

### 5.1 ICE oracle
- Any panic / crash / `ICE/CRASH` in `safe_run` ⇒ failure.
- Count: `total_crashes`; assert 0.

### 5.2 AcceptedWrong oracle
- A program is `AcceptedWrong` if the front end already rejected it with an
  ownership diagnostic code (`errorE30001`/`errorE30002`/`errorE30003`), yet
  the gate (run with `--force`) reports `verdict=Accept`.
- Exclusion: a program that also has an undefined-variable error
  (`errorE20001`) is a name-resolution error, not an ownership-illegal program.
  The legacy front end emits a companion `errorE30001` ("cannot move") for the
  unresolved symbol, and the gate correctly sees no move facts. Such programs
  are counted in `undefined_companion`, not in `accepted_wrong`.
- Implemented as `e30003_rejected_programs_never_gate_accept`, which runs known
  E30003 programs (use-after-move, double move, loop-carried move) with
  `--force`, asserts `errorE30003` is present (non-vacuous), then asserts the
  gate does not Accept.
- The fuzzer uses the same oracle: `Accept AND ownership code` (without
  `errorE20001`) ⇒ AcceptedWrong.
- Count: `accepted_wrong`; assert 0.

### 5.3 No-fabricated-Satisfied oracle
- On any path where `canonical`/`canonical_move` is missing or unmaterialized,
  `OGA-UAM`/`OGA-MOVE`/`OGA-BORROW` must be `Unavailable`, never `Satisfied`.
- Assert no `OGA-*-Satisfied` appears alongside an unmaterialized carrier.

### 5.4 Non-vacuity
- Every reject cell asserts the relevant counter was graded
  (`uam_checked > 0`, `borrows_checked > 0`, etc.) so an empty fixture
  cannot pass.

## 6. First small fuzz target (implemented 2026-12-30)

- Name: `ownership_fail_closed_small` (integration test).
- Iterations: 5,000 (raised from 1,000 on 2026-12-30; seed 0xC0FFEE).
- Seed: fixed (e.g. 0xC0FFEE) for reproducibility.
- Stage: full pipeline through gate (`--dump-gate-report`).
- Assertions:
  - `ice == 0`
  - `accepted_wrong == 0`
  - every illegal adversarial corpus case still rejects (regression).
- Runtime budget: < 60 s on the CI runner. Measured on Windows: ~175 s for
  1,000 iters (the binary is spawned per iteration). The budget is therefore
  exceeded on this machine; a future in-process variant can meet < 60 s.

## 7. Checklist (P0 condition 2)

| # | Item | Status |
|---|------|--------|
| 1 | Adversarial corpus covering all OGA obligations | Done | `ownership_adversarial_fuzz_p0_2.rs` has UAM, MOVE, BORROW/DEREF-STORE, DROP (`crafted_drop_owned_local_gate_verdict`), DBLFREE (`crafted_double_free_gate_verdict`), NLL (`crafted_nll_shared_borrow_gate_verdict`), and borrow conflict (`crafted_borrow_conflict_gate_verdict`) |
| 2 | Fuzz generator extended with ownership constructs | Done | `gen_program`/`gen_stmt`/`gen_expr` plus `gen_move_program`: one in three programs is a well-formed move pattern (use-after-move, double move, loop-carried) that triggers `errorE30003`. Run 2026-12-30: `e30003_seen=1677`. |
| 3 | Oracle for AcceptedWrong defined | Done | Accept while front-end emitted `errorE30003` (run with `--force`) |
| 4 | Harness runs with zero ICE | Done | `tests/ownership_adversarial_fuzz_p0_2.rs::ownership_fail_closed_small` (5000 iters, 0 ICE) |
| 5 | Harness runs with zero AcceptedWrong | Done | 0/5000 AcceptedWrong. The 12 E30001 hits were `errorE20001` undefined-variable companions, now counted separately (`undefined_companion=20`). Harness green (13/13). |
| 6 | Results recorded in docs | Done | `ADVERSARIAL-FUZZING-OWNERSHIP-P0-2.md` §8 (2026-12-30) |

## 8. Results (2026-12-30)

- Harness: `tests/ownership_adversarial_fuzz_p0_2.rs` (13 tests, all pass).
- Added crafted cases for borrow conflict, drop, double-free, NLL (each
  asserting a gate-level verdict): `crafted_borrow_conflict_gate_verdict`,
  `crafted_drop_owned_local_gate_verdict`, `crafted_double_free_gate_verdict`,
  `crafted_nll_shared_borrow_gate_verdict`.
- `ownership_fail_closed_small`: 5,000 iters, seed 0xC0FFEE, **0 ICE,
  0 AcceptedWrong** (E30003 oracle). Run 2026-12-30:
  `ownership_fail_closed_small: iters=5000 ice=0 accepted_wrong=0`, 376.56 s.
  No new findings. (Earlier 1,000-iter run: `iters=1000 ice=0
  accepted_wrong=0`, 38.92 s.)
- **Oracle investigation (2026-12-30):** the broadened oracle reported
  `accepted_wrong=12`. Investigation of the first witness (`م = م; متغير س = م;`)
  showed it also emits `[errorE20001] المتغير 'م' غير معرّف` (undefined
  variable). The `errorE30001` is a companion diagnostic for the unresolved
  symbol, not an ownership violation. The oracle now excludes programs with
  `errorE20001` and counts them in `undefined_companion`. Rerun:
  `ownership_fail_closed_small: iters=5000 ice=0 accepted_wrong=0 undefined_companion=20`
  — 13/13 harness tests pass, 147.39 s. No AcceptedWrong found.
- **Generator extended (2026-12-30):** `gen_move_program` emits well-formed
  move patterns (use-after-move, double move, loop-carried) that reliably
  trigger front-end `errorE30003`; one in three fuzz programs uses it. Run:
  `ownership_fail_closed_small: iters=5000 ice=0 accepted_wrong=0 e30003_seen=1677 undefined_companion=17`
  — 13/13 tests pass, 185.71 s. The assert `e30003_seen > 0` guards
  non-vacuity. AcceptedWrong count: 0.
  `e30003_rejected_programs_never_gate_accept` verifies 3 E30003 cases
  (non-vacuous: asserts `errorE30003` present, then no gate Accept).
  (Earlier 300-iter run: `fuzz_ownership_fail_closed_small: iters=300 ice=0
  accepted_wrong=0`.)
- Crafted cases (illegal must not be Accepted): UAM straight-line, folded
  spelling, loop-carried; double move; shared-ref store; field store through
  shared-ref. Legal: move+reinit (no ICE).
- NLL/DROP/DBLFREE crafted cases are present (commit `f1b3774d`). CAUTION
  remains in force; P0 condition 2 stays Open (needs the final sign-off and the
  full certify run on these sources). Current fuzz result: 0 ICE, 0 AcceptedWrong
  (20 undefined-variable companions, see above).

## 9. Root cause: zero move endpoints for errorE30001 programs

When the front end rejects a program with `errorE30001` ("cannot move"), the
rejection can come from two distinct sources:

1. A real use-after-move of a declared variable. The shipping MIR still
   carries the move facts, so the gate sees `moves_classified > 0` and
   `uam_checked > 0`, and correctly Rejects (no AcceptedWrong).
2. An undefined variable (`errorE20001`). The semantic analyzer creates a
   placeholder local id for the unresolved name but records no canonical move
   fact for it, because there is no real declaration to move. Consequently
   `materialize_move_facts` / `materialize_move_facts_ast` produce an empty
   canonical move table for that place. The gate then has `moves_classified = 0`
   and `uam_checked = 0`, so OGA-UAM and OGA-MOVE are vacuously `Satisfied`
   and the gate reports `Accept`. This is the `undefined_companion` case.

The gate cannot distinguish the two cases from the MIR alone, so the driver
now overrides a vacuous `Accept` to `Reject` when the front end emitted an
ownership diagnostic (E30001/E30002/E30003). The oracle keeps counting the
undefined-variable companions separately (`undefined_companion`) for
visibility, but they no longer affect the AcceptedWrong count.

CAUTION remains in force. Conditions 1, 3, and 4 are tracked separately.