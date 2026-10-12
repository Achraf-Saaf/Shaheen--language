# M1 Dependency Closure R1 — Amendment 01

**Status:** CORRECTION / RECORD-ONLY
**Parent artifact:** `docs/compiler/decisions/M1_DEPENDENCY_CLOSURE_R1.md`
**Parent SHA256:** `8EAF584428DB2475D536F26DCD7C0112A2DCEFCEE336B4D4CED5F953DFB04CF3`

## Correction

The parent R1 report states that the missing baseline artifact must contain "all 25 M1 hunks."

That wording is imprecise.

The classified set is:

* `mir.rs`: 2 hunks
* `ast_to_mir.rs`: 8 hunks
* `arena_to_mir.rs`: 6 hunks
* `mir_to_ir.rs`: 9 hunks

**Total classified = 25 hunks.**

One of those 25 hunks is explicitly owned by I11 and must be excluded from the M1 reconstruction:

* `arena_to_mir.rs @@ -855,0 +1423,5 @@`
* ownership: I11
* excluded content: `current_fn_return_type`

Therefore:

**M1 reconstruction set = 25 − 1 = 24 hunks.**

## Reconstruction shape

Of the 24 M1 reconstruction hunks:

* **22** are usable as-is.
* **2** require line-level separation before reconstruction:

1. `arena_to_mir.rs @@ -853,0 +1399,22 @@`

   * M1 code is interleaved with I11 code.
   * Only the M1 portion may enter the candidate.

2. `arena_to_mir.rs @@ -1937 +3484,8 @@`

   * M1 content is mixed with the non-M1 `is_main` change (`6 → 5`).
   * The `is_main` delta must be excluded.

All I11 Option/Result, arrays, Arabic-wrapper, and B.3.4 deltas remain excluded.

## Artifact requirement

The required immutable artifact is therefore:

**HEAD + 24 M1 reconstruction hunks, with the two mixed hunks already separated at line level, and with all external deltas excluded.**

Acceptance condition:

```text
expected delta = M1 only
unexpected delta = 0
```

This amendment does **not** modify or supersede the byte-pinned R1 artifact. It corrects only the wording of the missing-artifact description.

## Status

* R1 artifact: unchanged / hash-pinned
* M1 classified set: 25
* I11-owned exclusion: 1
* M1 reconstructable set: 24
* B.1: BLOCKED
* I11: LOCKED
* STOP: preserved
