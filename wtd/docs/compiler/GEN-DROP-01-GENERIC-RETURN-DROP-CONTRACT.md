# GEN-DROP-01 — Generic Return Contract and Specialized Ownership

**Status:** Focused generic-return and optional-payload ownership cases verified; broader generic ownership certification remains open  
**Date:** 2026-11-04  
**Branch / baseline:** `milestone/i9.3` / `03d7ce2a053fefbecb5124bf9f6678a98ab4d98b` at start of this slice  
**Program:** `AO-OWNERSHIP-PROGRAM-01`

## 1. Authority and scope

The user authorized the assistant to lead engineering decisions and continue the ownership/security program without requesting approval for each bounded implementation step.

This slice covers:
- the Arena semantic contract for an explicitly declared generic call whose function omits a return annotation;
- specialized Move/Drop evidence for a generic function that consumes an owned parameter or returns it;
- positive and negative ownership controls for built-in Optional payloads.

It does not claim general generic Drop completeness.

## 2. Defect and evidence before correction

Reproducer:

```shahin
دالة استهلاك<ت>(قيمة: ت) {
    متغير محلي = قيمة
}
دالة main() {
    استهلاك::<نص>("generic-owned-value")
}
```

Before the correction, Arena assigned an owning `Str` result local to `shahin_main` even though the generic callee had no value-returning body. The MIR call had no result destination, while the caller retained an unused `Str` local:

- `shahin_main`: one `Str` local, no Drop and no Move.
- Specialized `استهلاك__ns`: parameter Move into a concrete local followed by one Drop.
- Ownership gate: `Reject`, `OGA-DROP-MISSING-DROP` for the orphaned caller local.

An otherwise identical `-> فارغ` control passed, showing that the defect was in the omitted-return contract rather than the specialized callee's concrete Move/Drop sequence.

## 3. Invariants

1. A generic call result is determined by the function's declared return annotation or by a return type derived from its already-visited body. A parameter's generic type is not, by itself, a return contract.
2. For an unannotated generic function with no value result, the call expression is `Void`; it must not create a phantom owning result local.
3. If the body returns a TypeVar, that TypeVar must be resolved through the call's explicit substitution before publishing the call result type.
4. If the generic body has not been visited, or its result TypeVar cannot be concretized, the call fails closed with a generic soundness diagnostic. It must not guess a concrete result type.
5. A specialized callee that moves an owned parameter into a local must drop that local exactly once unless ownership is returned or otherwise transferred.
6. A returned owned value must be moved out of the specialized callee and dropped by the caller exactly once.
7. A built-in Optional drops only when its payload owns a value: `Optional<Number>` has no Drop site; `Optional<Str>` has one destruction of the caller-owned result.

## 4. Implementation

In `src/semantic_arena.rs`, the explicit generic-call path now resolves return type information for both annotated and unannotated declarations:

- Annotated return TypeVars are substituted through the explicit type-argument map.
- For an unannotated declaration whose body has already been visited, `infer_body_value_type` supplies the body result; a body with no value result is `Void`.
- A body TypeVar is resolved through the same explicit substitution map.
- An unvisited body or unresolved TypeVar sets the generic soundness failure flag and emits a diagnostic instead of silently guessing.

The existing inferred-generic single-parameter compatibility fallback was retained after the full library suite exposed regressions when it was removed. It is unchanged in the final patch; this slice does not redesign inferred-generic return inference.

No changes were made to `src/nll.rs` or `src/drop_elaboration.rs` in this slice.

## 5. Regression coverage

Integration suite: `tests/gen_drop_01.rs`.

- `generic_void_call_does_not_create_phantom_owned_return_and_specialization_drops_value`
  - Requires the Arena ownership gate to Accept.
  - Requires one checked Drop record in the concrete `Str` specialization.
  - Requires no `OGA-DROP-MISSING-DROP` diagnostic.
- `unannotated_generic_identity_preserves_the_concrete_return_and_drops_at_caller`
  - Requires the TypeVar return to resolve to concrete `Str`.
  - Requires a Move out of the specialized identity callee.
  - Requires one caller-side Drop record and an Accept verdict.
- `optional_copy_payload_does_not_receive_a_spurious_drop`
  - Uses the recognized Optional type alias `خيار<عدد>`.
  - Requires an Accept verdict and zero Drop sites.
- `optional_owned_payload_is_dropped_by_the_caller`
  - Uses `خيار<نص>`.
  - Requires an Accept verdict and exactly one caller-side Drop record.

## 6. Verification evidence

Windows GNU target, isolated temporary directory outside the repository:

- Full library test executable: **1996 passed / 0 failed / 7 ignored**. The test executable was run directly with `TEMP/TMP=A:\\wtd\\GENSOUND01-TEMP\\GEN-DROP-01` and without inherited Shahin toolchain-discovery variables. This avoids Qamar's temporary-directory ancestor scan finding the compiler's own toolchain under the checkout.
- `cargo test --target x86_64-pc-windows-gnu --test gen_drop_01 -- --nocapture`: **4 passed / 0 failed**.
- `cargo test --target x86_64-pc-windows-gnu --test e15_generic_function_semantics -- --nocapture`: **17 passed / 0 failed**.
- `cargo test --target x86_64-pc-windows-gnu --test gen_sound_legacy -- --nocapture`: **5 passed / 0 failed**.
- `rustfmt --check tests/gen_drop_01.rs`: PASS.
- `git diff --check`: PASS.

The two Qamar toolchain-discovery unit tests initially failed when the test harness's TEMP directory was placed under the repository checkout; the ancestor scan correctly found the checkout's LLVM/w64devkit. Moving TEMP outside the checkout restored the expected **1996/0/7** result. This was test-environment contamination, not a compiler regression.

## 7. Optional-type spelling audit and exclusions

A read-only audit of the old optional corpus exposed a stale/invalid fixture:

- `tests/features/test_optional_angular_v2.wtd` declares `اختر<عدد>`. The current Arena optional-base resolver recognizes `خيار`, `اختياري`, `option`, and `Optional`; `اختر` falls through as an unknown generic base.
- The same fixture's function body returns a bare `عدد` where the declared result is `اختر<عدد>`. The legacy path reports E20003 type mismatches. The Arena path conservatively rejects the unresolved generic local as missing Drop.
- This is not evidence that a valid Optional<Number> needs destruction. Do not add a blanket Drop for unknown generic values or weaken the gate to make this fixture pass.
- The legacy analyzer separately reports E20003 for the recognized Arena spelling خيار<T> versus its canonical اختياري[T] form. That is an Optional alias/parity defect, not evidence for a missing Drop; it remains a separate semantic follow-up.
- Valid Arena controls using `خيار<عدد>` and `خيار<نص>` pass with zero and one Drop sites respectively. The exact tests are pinned in §5.

This means the October RC-1 optional rows in `AO-CORPUS-REJECT-25-REMEDIATION-CONTRACT-01.md` need a fresh corpus re-sweep against current valid type spellings before Candidate B1c is considered. No blanket scope-exit insertion was applied.

Remaining proof obligations not covered here:

- generic aggregate/struct/enum/collection destruction across every specialization;
- nested control-flow return inference for every unannotated generic body;
- generic Drop behavior through unwind/panic paths;
- all legacy/Arena ownership parity (including Optional alias parity);
- all-target or release certification;
- general borrow, aliasing, FFI, or runtime memory safety.

The ownership/security program remains:

**CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY.**

## 8. Repository boundary

No commit, push, staging, branch switch, reset, clean, or stash was performed. The worktree contains substantial concurrent changes from other tracks. Only the focused semantic return-resolution block, the new GEN-DROP-01 integration tests, and the two program/evidence documents were edited for this slice; unrelated files and generated outputs were left untouched.
