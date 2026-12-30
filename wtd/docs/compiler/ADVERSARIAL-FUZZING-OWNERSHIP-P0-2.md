# Adversarial & Fuzzing Harness — Fail-Closed Ownership (P0 Condition 2)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
P0 condition 2 stays `Open` until the harness below runs with zero ICE and
zero new `AcceptedWrong`.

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

## 3. Harness design (to be implemented)

1. Adversarial corpus: crafted programs targeting each OGA obligation:
   - OGA-UAM: use-after-move variants (straight-line, conditional, loop,
     folded spelling, re-init, branch-exclusive).
   - OGA-MOVE: false move / false copy / unresolved.
   - OGA-BORROW: false record / false promise / identity break.
   - OGA-NLL: storage-dead crossing.
   - OGA-DROP / OGA-DBLFREE: double drop, missing drop, double free,
     use-after-free, re-destroy.
2. Fuzz generator: extend `quality_million_fuzz` generation with ownership
   constructs (moves, borrows, drops, re-inits, branches, loops) and run the
   gate on each generated program.
3. Oracle: a program is `AcceptedWrong` if the gate reports `Accept` while
   the program contains a known-defect pattern (use-after-move, double-free,
   etc.). The adversarial corpus provides labeled expectations; the fuzzer
   reports any `Accept` on programs that also trigger a front-end/move-checker
   diagnostic.
4. Reporting: count ICEs, AcceptedWrong, and Rejected/Unavailable outcomes;
   fail the test on any ICE or AcceptedWrong.

## 4. Checklist (P0 condition 2)

| # | Item | Status |
|---|------|--------|
| 1 | Adversarial corpus covering all OGA obligations | Open |
| 2 | Fuzz generator extended with ownership constructs | Open |
| 3 | Oracle for AcceptedWrong defined | Open |
| 4 | Harness runs with zero ICE | Open |
| 5 | Harness runs with zero AcceptedWrong | Open |
| 6 | Results recorded in docs | Open |

## 5. Note

CAUTION remains in force. This document begins the work; the harness is not
yet implemented. Conditions 1, 3, and 4 are tracked separately.