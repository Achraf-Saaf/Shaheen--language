# M1-SG — Self-Grounded Contract: Implementation Report

| | |
|---|---|
| **Baseline HEAD** | `7d0ac19f06b64c7a2d0da6d438fcfb022169f189` |
| **Baseline tree** | `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Contract** | `A:\wtd\closure\evidence\M1-SG-CONTRACT-DRAFT.md` (AC-1…AC-13) |
| **Implementation** | 2 files, both under `wtd/tests/` |
| **Semantic changes** | none — `mir_to_ir.rs` diff is 0 lines |
| **Commits** | none — HEAD and tree unchanged |
| **Status** | **PAUSED — AMENDMENT REQUIRED.** Implementation is not accepted and the contract is not closed. **Historical snapshot — see banner below.** |

> **HISTORICAL / PRE-AMENDMENT SNAPSHOT (reconciled at final closure).** This report
> predates the P1–P3/B5 implementation and the closure review. Its AC-11 row ("not re-run"),
> its AC-13 row ("pending"), and Known Limitation 5 ("detect-only, unfixed") describe the
> state **at the time of writing** and are **superseded** by `M1-SG-REVIEW-GATE-REPORT.md`,
> `M1-SG-FINDING-TRACEABILITY-REV2.md`, and the final `M1-SG-CLOSURE-RECORD.md`. Read this
> document as a dated snapshot, **not** as current status.
>
> **SUPERSEDED IN PART — four claims withdrawn.** See
> `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md`.
>
> * **The central claim of this report is FALSIFIED.** §2 asserted that cross-layer
>   hash agreement is "the load-bearing claim of the whole exercise" and holds for
>   every anchor of every fixture. It **fails on 60 of 60 LLVM-IR anchors**. The two
>   layers emit LLVM IR under different module names (`p1_witness_module` vs
>   `determinism_test`), and the module name is inside the hashed body. MIR and
>   MIR-opt agreed on all 60. The mechanism I designed does not work as designed.
> * **Finding 3 partly withdrawn** — 11 of the 13 `[]` fixtures are legitimate, not
>   vacuous.
> * **AC-6's mutual-distinctness criterion withdrawn** — my error, not a contract
>   requirement.
> * **"AC-2: 118/118 succeeded" reclassified** — evidence-layer throughput, not
>   compilation.
>
> The decisive standing finding is unchanged:
> **`--build-fingerprint` publishes a successful 4-anchor manifest for all 118
> sources, including the 88 that never compiled.**

---

## 1. What was implemented

Two files. Nothing else was authored.

### `wtd/tests/m1_sg_evidence.rs` — the control suite (new)

Five `#[ignore]`d tests. Ignored because this is an *evidence run*, not a per-commit
gate: the full sweep is 118 fixtures × two pipeline builds. Being ignored is what
keeps the 121-suite regression baseline exactly where it was (AC-11).

| Test | Covers |
|---|---|
| `m1_sg_ac1_fixture_authority_is_stated_not_assumed` | AC-1 |
| `m1_sg_corpus_reachability_is_fully_classified` | the anti-vacuity control for this suite |
| `m1_sg_evidence_contract` | AC-2, AC-3, AC-4, AC-5, AC-6, AC-7, AC-10, AC-12 over all 118 |
| `m1_sg_ac8_authority_forgery_is_rejected` | AC-8 |
| `m1_sg_ac9_repeat_runs_are_byte_identical` | AC-9 |
| `m1_sg_ac12_llvm_stage_is_compared_by_content` | AC-12, standalone |

### `wtd/tests/golden_test.rs` — the AC-12 vacuity repair

`run_llvm_golden` returned `Result<(), String>` and ended with:

```rust
} else {
    // LLVM expected file missing — skip LLVM comparison, OK for non-LLVM builds
}
Ok(())
```

All 15 LLVM golden directories have a `source.sha` and **no** `expected.ll`, so
every case took that branch and the driver counted `Ok(())` as a pass. The suite
was green having verified nothing.

The repair makes the function return `Result<bool, String>`: `Ok(true)` when a
reference existed and the comparison ran, `Ok(false)` when it did not. The driver
counts `Ok(false)` as **skipped** and prints the case names under
`RAN BUT COMPARED NOTHING — NOT verification`. `golden_regression_llvm_tests`
still passes — it asserts `failures.is_empty()`, and a skip is not a failure — but
its LLVM pass count drops from a false 15 to an honest 0.

**Not done, deliberately:** no `expected.ll` was created and
`wtd/tests/golden/llvm/**` was not touched (contract §13). Manufacturing a
reference from today's output would create an oracle out of the thing being
measured.

---

## 2. The two-layer design, and why it was forced

This was not a preference. It follows from what the code does.

`verify()` checks `arena.diverged()` **before** `validate()`, so a manifest whose
anchors record a lowering/codegen arena divergence can never return
`Verdict::Pass` — it short-circuits to `RejectArenaDivergence`. Both
manifest-emitting commands reach `run_determinism_pipeline`, which lowers with one
arena and generates IR with another (`HeadFaithful`). **Therefore AC-7's
`Verdict::Pass` is unreachable through the shipping command's own manifest**, and
must be exercised against `build_manifest(..., ArenaPolicy::Canonical)` — which is
the relationship production `real_main` uses, and the one contract §11 makes
authoritative.

So both layers are needed:

* **Layer 1 — the shipping command.** `--build-fingerprint` persists a manifest.
  Arena policy `HeadFaithful`, OBS-1 divergence present. This is what a user gets.
* **Layer 2 — the library.** `build_manifest(..., Canonical)`. One arena. This is
  what can be *verified* to `Pass`.

The bridge between them is the **cross-layer hash agreement**: the
`artifact_hash` Layer 1 recorded must equal the `body_hash` Layer 2 independently
re-derives. If arena policy leaked into the artifact body, that agreement would
break. It is asserted for every anchor of every fixture. This is the load-bearing
claim of the whole exercise.

> **FALSIFIED — see Finding 5.** This agreement fails on **60 of 60 LLVM-IR
> anchors**. The two layers call codegen with different module names
> (`p1_witness_module` vs `determinism_test`), and the module name is inside the
> hashed body, so the bodies differ by a constant salt. MIR and MIR-opt agreed on
> all 60 of their anchors. The failure is structural, not nondeterminism. **The
> reasoning here was correct; the unstated assumption that both layers produce the
> same artifact body was wrong.** This claim is withdrawn pending Rule X1.

Authority is **discovered, not trusted**. The tests never read the manifest's
authority label and believe it; they re-derive and compare, so AC-5 is observed.
That part survived: NC-7 correctly rejected the forged authority, and 8 fixtures
were correctly refused as `Unattributable` (Finding 6).

---

## 3. Findings

These are the substantive results. Two of them are vacuity holes that the previous
green suite could not see.

### Finding 1 — the regression suite was green while comparing nothing (AC-12)

Established above and in `M1-SG-LLVM-VACUITY-AUDIT.txt`: 15 LLVM golden cases, 15
with a source, **0** with an `expected.ll`, all silently skipped and all counted as
passes. Eliminated by the repair.

### Finding 2 — the shipping command publishes evidence for programs that never compiled

`determinism.rs::run_determinism_pipeline` discards **every** error it produces:

```rust
let program = parser.parse_program();          // parser.errors() never checked
analyzer.analyze(&normalized_program);         // analyzer.errors() never checked
let (mut mir_functions, _) = generate_mir_from_program(...);   // errors discarded
```

The result: `--build-fingerprint` emits a **schema-valid, 4-anchor manifest for all
118 sources, including the 88 that do not compile**. The manifest is not vacuous —
the identity is a real MD5 of real bytes, the hashes are SHA-256 over real bodies,
and `validate()` passes. But it is **not evidence that anything compiled**. For a
source with parse errors the MIR behind those hashes is the product of a failed
compile.

The strict library path (`evidence_witness::lower`) *does* check those errors and
refuses to derive a witness. M1-SG measures the gap and names both sides. **Left
detect-only**: making the shipping command reject uncompilable input would change
shipping behaviour, which is outside an evidence contract.

### Finding 3 — the corpus is an error-path corpus, not an executable one

The contract assumed an executable corpus. It is not.

| Reachability under the strict path | Distinct programs |
|---|---|
| Unparseable (parser errors) | **50** |
| Unanalyzable (semantic errors) | **38** |
| Derivable | **30** |
| — of which MIR body is `[]` (2 bytes) | **13** |
| — non-empty MIR, 2 distinct bodies (optimizer no-op) | **7** |
| — 4 mutually distinct bodies | **10** |

**CORRECTION.** This finding originally implied the 13 `[]` bodies were vacuous
derivations. On inspection they are not:

* **11 are legitimate** — G-024/025/090 (enums), G-058/059/137/139/140 (constants),
  G-028/029/066 (`trait` declarations). These programs declare **no functions**, and
  an empty MIR is the correct artifact for them.
* **2 are silent drops** — **G-031** (`دالة هوية<T>`) and **G-035** (`دالة أكبر<T>`)
  each declare a function and produce `[]`. That is a real gap, adjacent to the
  historical DoD-1 family, and it stays OPEN.

The `10/118` four-distinct figure is **withdrawn as a criterion**. Mutual
distinctness is not an invariant — for a function-less program MIR and MIR-opt are
*both correctly* `[]`. Asserting it would have forced the evidence layer to
manufacture difference. It survives only as a recorded observation. The replacement
criterion is declaration-to-artifact correspondence (amendment §5).

The substantive part of the finding is unchanged: **88 of 118 sources never reached
the lowering stage**, and they are the front end's unimplemented feature surface —
imports, impl blocks, binary trait methods, tuple patterns, top-level statements —
not regressions.

### Finding 4 — OBS-1 confirmed live, detect-only

All 118 shipping-command manifests carry a lowering/codegen arena divergence
(`obs1` column = 4 findings each). Reported, never repaired, exactly as the
contract requires.

### Finding 5 — the cross-layer mechanism does not work for LLVM-IR (FALSIFIES §2)

The full-corpus run produced **92 contract failures**, all of which are these two
findings and nothing else.

**60 failures: cross-layer LLVM-IR mismatch.** All 30 derivable fixtures, both
optimizer states:

```
G-001.sha: AC-7 cross-layer mismatch for LlvmIr/Some(PrePassManager):
  cli=017d55e743c0dc7f4cec71728e50461a5a17304ffe2a737f7529e5bc5824cf24
  rederived=1c6b4a4f49ed2517f43b5889b30bda875f6f71540e70e09b120d2ba362bba633
```

Cause: `lower()` emits LLVM IR under `P1_WITNESS_MODULE` (`"p1_witness_module"`),
`run_determinism_pipeline` under `"determinism_test"`. The module name is embedded
in the IR text, so the bodies differ by a constant. MIR and MIR-opt carry no module
name and **agreed on all 60 of their anchors**.

This is not a compiler defect. It is a defect in how M1-SG chose to compare two
layers — I assumed the layers produce the same body and never checked.

### Finding 6 — 8 fixtures produce artifacts attributable to no single authority

`verify` returned `RejectAmbiguousWitness { authorities: [AstToMir, ArenaToMir] }`
on **32 anchors = 8 fixtures × 4 stages**:

```
G-024  G-025  G-028  G-029  G-031  G-035  G-066  G-090
```

All 8 are in the empty-MIR group. A MIR body of `[]` is reproduced identically by
**both** lowering authorities, so it carries no information discriminating between
them, and `classify` correctly refuses to certify it.

This is the verifier working as designed, and it is the same class of vacuity as
Finding 1 in a different place: an empty artifact is not a failed verification, it
is an artifact **unusable as authority evidence**. My suite folded these into
"derivable" and buried the rejection in a failure list — a reporting error, now
corrected in the amendment as the second evidence-disposition axis (§3.3).

Note the interaction with Finding 3: the 11 legitimately-empty fixtures are not a
compiler defect, but 8 of them still cannot serve as authority evidence.
"Correct artifact" and "discriminating artifact" are different properties, and the
amendment requires both to be stated.

### The net result

| Stage of qualification | Fixtures |
|---|---|
| Distinct programs | **118** |
| Pipeline reached the lowering stage | **30** |
| …fully attributable across all four anchors | **22** |
| …cross-layer reproducible (LLVM-IR) | **0** |
| …four-way distinct | **10** |
| **Maximum honestly claimable today** | **0 of 118** |

**Zero**, because cross-layer agreement is unmet for LLVM-IR on every derivable
fixture. The bottleneck is **the evidence design, not the compiler.**

---

## 4. Acceptance criteria

**NOT ADOPTED — PENDING CONTRACT AMENDMENT REVIEW.**

The AC-2 sweep verified as data:

```
118/118 fixtures → exit 0, manifest persisted, 4 anchors,
                   118 distinct identities, 0 EMPTY_MD5
```

That is evidence-layer throughput. It is **not** evidence that any fixture
compiled, and it must not be reported as such. The sweep is retained as data and
superseded by the amendment's three-state disposition model, not invalidated and not
re-run.

| AC | Status |
|---|---|
| AC-1 | **holds** — 150 tracked, 118 distinct, 0 dirty |
| AC-2 | **reclassified** — 118/118 manifest throughput; not compilation |
| AC-3 | **holds** — 118 distinct identities, 0 `EMPTY_MD5`, parsed and raw-scan agree |
| AC-4 | **holds** — 4 anchors, every hash a real SHA-256 |
| AC-5 | **holds on the mechanism** — authority re-derived, never read; NC-7 rejected the forgery |
| AC-6 | **withdrawn as a criterion** — replaced by declaration-to-artifact correspondence |
| AC-7 | **fails** — 60 cross-layer LLVM-IR mismatches, 32 `Unattributable` |
| AC-8 | **holds** — `RejectAuthorityForgery` with both claim and observation named |
| AC-9 | **corrected — across-process holds, within-process does NOT.** Repeated CLI spawns are byte-identical (the recorded `M1-SG-DETERMINISM-REPEAT.txt` result stands). But repeated in-process derivations are **not** stable: identical consecutive derivations differ in arena ids (e.g. `lowering=1700` vs `1703`, `1721` vs `1724`), so an artifact body is not a pure function of its inputs within a process. The original "both layers byte-identical across repeats" claim is withdrawn; the within-process non-determinism is recorded as an open determinism defect (see X2-c, `Invalid Experiment`). |
| AC-10 | **holds** — real binary identity, no sentinel |
| AC-11 | **not affected, not re-run** — paused; to run after remediation |
| AC-12 | **holds** — LLVM-IR compared by content hash on both optimizer states; legacy vacuity repaired |
| AC-13 | **pending** — depends on the amendment |

---

## 5. Known limitations — stated, not buried

1. **88 of 118 sources never compiled**, and the shipping command gave every one of
   them a successful-looking manifest (Finding 2). **Unfixed — this is what the
   amendment addresses.**
2. **Only 10 of 118 fixtures yield four distinct artifacts.** Withdrawn as a
   criterion; recorded as an observation only.
3. **11 of the 13 `[]` fixtures are legitimate** (no function declared); **2 are
   silent drops** (G-031, G-035 — a declared function produced no MIR).
4. **AC-7 covers 30 of 118.** For the other 88 there is no artifact to verify,
   because nothing compiled. The refusal is counted and named, not dropped.
5. **`--build-fingerprint` publishes for uncompilable sources** (Finding 2).
   Detect-only, unfixed.
6. **118, not 150.** 32 of the 150 tracked files are duplicate content. Claiming
   150 would inflate coverage.
7. **MIR errors are discarded on the `AstToMir` branch** of the strict path
   (`evidence_witness.rs:194`) — the same defect shape one layer below the shipping
   command. Unfixed; the amendment's Stage Prerequisites table records it.
8. **No historical M1 evidence exists or was reconstructed.** See §6.

---

## 6. Non-continuity statement

M1-SG establishes a **new baseline** at `7d0ac19`. It does not continue, recover,
or validate against the historical M1 candidate, which is permanently unavailable.
`M1-R2.patch` and `llvm_evidence.rs` are not referenced, recreated, or required
anywhere. Fixture authority derives from the corpus being HEAD-tracked,
byte-clean, and regression-governed — **not** from historical M1 usage.

Historical M1 obligations deliberately remain OPEN and untouched:
**DoD-1** (`Rvalue::Cast` never produced), **DoD-2** (void user function forged as
`i64`), **DoD-4** (production driver has no executable-emission flag — the actual
canyon), **DoD-5** (env sourcing).

Nothing here closes any of them, and nothing here should be read as evidence about
them.

---

## 7. Evidence

`A:\wtd\closure\evidence\M1-SG-EVIDENCE\`

| Artifact | Content |
|---|---|
| `M1-SG-FIXTURE-AUTHORITY.txt` | AC-1: 150 tracked, 118 distinct, 0 dirty |
| `M1-SG-FULL-CORPUS-MANIFEST.txt` | reachability table + per-fixture sweep table |
| `M1-SG-WITNESS-AGREEMENT.txt` | AC-7 end-to-end and cross-layer |
| `M1-SG-NC7-POST.txt` | AC-8 forgery rejection |
| `M1-SG-DETERMINISM-REPEAT.txt` | AC-9 |
| `M1-SG-LLVM-VACUITY-AUDIT.txt` | Finding 1, verbatim before/after |
| `M1-SG-FULL-REGRESSION.txt` | AC-11 non-regression |
| `M1-SG-SCOPE-AUDIT.txt` | every diff, classified and reproduced |
| `M1-SG-RUN-OUTCOME.txt` | harness outcome |

---

## 8. Stopping point

**STOPPED AT CONTRACT AMENDMENT REVIEW, as instructed.** Implementation is paused and
nothing has been implemented against the amendment.

No commit has been made. HEAD and tree remain at `7d0ac19` / `85ea4dc2`. The
semantic surface — `mir_to_ir.rs`, `parser.rs`, `ir.rs`, `mir*.rs`, `lexer.rs`,
`convert.rs` — is at a **0-line diff**, and `golden/llvm/**` and
`certification/goldens/**` are untouched.

A full-corpus evidence run was in flight when the pause was called. It performs no
modification and is read-only data collection; it was allowed to finish. It
**completed in 20.8 min: 5 passed, 1 failed** — 92 contract failures, and those
failures are Findings 5 and 6. It is retained **as data only**, is banner-marked as
such in every artifact, and it does not close anything.

Every file in `M1-SG-EVIDENCE\` now carries this banner at the top:

```
*** DATA -- NOT ACCEPTED AS FULL-PIPELINE EVIDENCE ***
```

**How long the failures were hidden.** An earlier 8-fixture smoke run masked both:
a stricter assertion on MIR/MIR-opt distinctness fired first and aborted the test
before the cross-layer failure list was printed. The failures were present the whole
time. Removing that bad assertion exposed them. Worth recording, because it is the
strongest available argument for not trusting any single tallied pass.

Next step is **Contract Amendment Review** of
`M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md`. Only if that passes does implementation
remediation open, followed by live evidence re-run from scratch.