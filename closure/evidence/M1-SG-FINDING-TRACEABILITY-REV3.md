# M1-SG — Finding Traceability (Revision 3)

| | |
|---|---|
| **Status** | **DRAFT for review.** Not contract text. No finding is marked `Resolved`. |
| **Tracks** | `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md` Revision 3 |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Implementation** | **PAUSED.** Nothing implemented against Revision 3. |
| **Commit state** | 0 commits since baseline. No source change made while producing this table. |

## How to read this table

Each finding gets a block with the seven required fields. **Status is graded by
evidence, not by intent:**

| Status | Meaning |
|---|---|
| **Resolved** | an implemented control, exercised and passing, demonstrates the defect cannot recur |
| **Partially Resolved** | part is implemented and verified; the rest is textual only |
| **Open** | a rule exists, but nothing prevents recurrence |
| **Pending Verification** | a rule or control is specified but has never been exercised |
| **Unmeasured** | the question was never asked; no number exists in either direction |

**No finding in this table qualifies as `Resolved`.** Every rule in Revision 3 is
textual. Not one has an implemented, exercised control behind it. A `Resolved` label
here would be the exact failure mode this exercise exists to catch — a claim of
success with no independent evidence.

---

## Index

| # | Finding | Status |
|---|---|---|
| **F1** | LLVM golden comparison succeeded with no `expected.ll` to compare against | **Partially Resolved** |
| **F2** | `--build-fingerprint` published a 4-anchor manifest for all 118 sources, including the 88 that never compiled | **Open** |
| **F3** | 13 fixtures hash an empty MIR body `[]` | **Open** (2 of 13) |
| **F4** | OBS-1 arena divergence on all 118 manifests | **Open — by design, detect-only** |
| **F5** | Module-name divergence: CLI↔library LLVM-IR bodies differ on 60 of 60 anchors | **Open** (claim withdrawn) |
| **F6** | `RejectAmbiguousWitness` on 8 fixtures × 4 anchors | **Partially Resolved** |
| **F7** | A stricter assertion masked F5 and F6 for one full 20-minute run | **Partially Resolved** |
| **F8** | `ArenaPolicy` leakage into the artifact body | **Unmeasured** |
| **F9** | The B5 / P1 validation boundary | **Pending Verification** |

---

## F1 — LLVM golden comparison succeeded with no reference

| Field | Content |
|---|---|
| **Finding** | #1. `golden_regression_llvm_tests` reported success while comparing nothing. All 15 `golden/llvm/**` directories contain `source.sha` and zero `expected.ll` files. |
| **Evidence** | Filesystem census: 15 LLVM golden dirs, 0 `expected.ll` present. The test was green. Vacuity demonstrated by absence of the comparison target, not inferred. |
| **Root cause** | **Determined.** The comparison counted success without a reference to compare against. A missing `expected.ll` was not a precondition for the success path. |
| **Contract rule** | Rule E2 — no tally may count a comparison that did not occur. |
| **Acceptance criterion** | **AC-12** — the LLVM stage must be compared by content hash on both optimiser states. |
| **Negative control** | **B4** — a golden case with no `expected.ll` must not be counted as an LLVM comparison success. |
| **Status** | **Partially Resolved.** The code repair exists: `wtd/tests/golden_test.rs:296` — `run_llvm_golden` now returns `Result<bool, String>`, a missing `expected.ll` yields `Ok(false)`, and the case is counted as skipped and named `RAN BUT COMPARED NOTHING — NOT verification`. `m1_sg_ac12_llvm_stage_is_compared_by_content` passed in the live run. **B4 does not exist as a test**, so nothing prevents a future change from restoring the vacuous success path. No synthetic `expected.ll` was created (contract §8). |

---

## F2 — Manifests published for sources that never compiled

| Field | Content |
|---|---|
| **Finding** | #2. `--build-fingerprint` exited 0 and wrote a schema-valid 4-anchor manifest for all 118 fixtures — including the 88 that never reached the lowering stage. |
| **Evidence** | 118/118 CLI sweep: exit 0, manifest persisted, 4 anchors, 118 distinct identities, 0 `EMPTY_MD5`. Reachability census: 50 unparseable, 38 unanalyzable, 30 derivable. The 88 received the same successful-looking artifact as the 30. |
| **Root cause** | **Determined.** `run_determinism_pipeline` never checks `parser.errors()`, never checks `analyzer.errors()`, and binds the MIR error collector to `_` — three upstream failures are discarded, then a manifest is built unconditionally. `generate_ir_from_mir` has no error channel at all: it returns `String`. Stage prerequisites are therefore unenforced on the shipping path (`evidence_witness.rs:179,188,194`; `determinism.rs:84,112,169`). |
| **Contract rule** | Rules **P1** (manifest must carry pipeline disposition), **P2** (anchors only under `Accepted`), **P3** (exit code follows disposition), **P4** (identity necessary, never sufficient). |
| **Acceptance criterion** | **AC-2**, reclassified — throughput is not compilation. **AC-6** clause 2 via Rule S1. |
| **Negative control** | **B5** — an adversarial but schema-valid manifest must be explicitly rejected by the public production verification entry point. See F9. |
| **Status** | **Open.** This is the most consequential finding and nothing prevents it. Rules P1–P4 are textual; P1–P3 are unimplemented, so no manifest today carries a `disposition` field. Left **detect-only** — repairing it would change shipping behaviour, which is outside an evidence contract. AC-11's regression baseline is unaffected today but unre-verified after any remediation. |

---

## F3 — Empty MIR bodies

| Field | Content |
|---|---|
| **Finding** | #3. 13 of the 30 derivable fixtures hash a MIR body of `[]` (2 bytes) with byte-identical 3465-byte LLVM output. |
| **Evidence** | Per-fixture source inspection. **11 are legitimate:** G-024/025/090 (`enum`), G-058/059/137/139/140 (`const`), G-028/029/066 (`trait`) — these programs declare **no function**, and empty MIR is the correct artifact. **2 are silent drops:** G-031 `دالة هوية<T>` and G-035 `دالة أكبر<T>` each declare a function and produce `[]`. Corpus census: 33 of 118 distinct files declare no function; 85 do. |
| **Root cause** | **Determined for the 11:** empty MIR is correct for a program declaring no functions. **Not determined for G-031 and G-035** — both declare *generic* functions, but where the drop occurs (generic instantiation or MIR generation) was not verified. Adjacent to historical DoD-1 (`Rvalue::Cast` never produced); this is **not** evidence about DoD-1. |
| **Contract rule** | Rule **S2** — a stage that cannot run is `Unavailable`, never `Accepted`, never silently omitted. Evidence disposition `Non-substantive` (§3.3). |
| **Acceptance criterion** | **AC-6** clause 3 — declaration-to-artifact correspondence: if a fixture declares *F* functions, the MIR witness accounts for *F*, or the shortfall is reported as `Rejected`. |
| **Negative control** | **B3** — a fixture whose MIR body is `[]` **and** which declares ≥1 function must not satisfy "MIR accounts for declared functions". |
| **Status** | **Open** for G-031 and G-035. The 11 legitimate cases are closed by definition, not by control. AC-6 clause 3 is textual; **B3 does not exist as a test.** Whether these two belong to `Rejected` or to a future semantic contract is **Q8, still open** (amendment §9.8). Their classification must not be read as a waiver. |

---

## F4 — OBS-1 arena divergence

| Field | Content |
|---|---|
| **Finding** | #4. All 118 shipping-command manifests carry a lowering/codegen arena divergence — 4 OBS-1 findings each. |
| **Evidence** | Live sweep: `obs1` column = 4 on every one of 118 fixtures. Reported, never repaired. |
| **Root cause** | **Determined but deliberately unrepaired.** `src/evidence_provenance.rs` OBS-1 findings derive from arena entry accounting across the lowering boundary. |
| **Contract rule** | Rule **P5** — OBS-1 remains detect-only. |
| **Acceptance criterion** | None. This is not an acceptance criterion and must not be converted into one. |
| **Negative control** | None, by design. A negative control here would require repairing the divergence, which contract §8 prohibits. |
| **Status** | **Open — by design, detect-only.** Retained as a standing observation. No `ArenaToMir` or `TypeId` repair is authorised. Recording a control here would misrepresent a deliberate non-action as a defect prevented. |

---

## F5 — Module-name divergence between the CLI and library layers

| Field | Content |
|---|---|
| **Finding** | #5. The CLI↔library cross-layer agreement failed on **60 of 60** LLVM-IR anchors — all 30 derivable fixtures, both optimiser states. MIR and MIR-opt agreed on all 60 of their anchors. |
| **Evidence** | `cli=017d55e7…` vs `rederived=1c6b4a4f…`. Cause verified in source: `evidence_witness.rs:40` passes `P1_WITNESS_MODULE = "p1_witness_module"`; `determinism.rs:112,169` pass `"determinism_test"`. The name is emitted at `mir_to_ir.rs:160` (comment) and **`mir_to_ir.rs:162` (`source_filename`, a real LLVM module attribute)**. |
| **Root cause** | **Determined.** The two layers call codegen with different module-name arguments, and the module name is inside the hashed body. MIR and MIR-opt bodies carry no module name, hence their agreement. Structural, not nondeterminism — confirmed by AC-9 (byte-identical repeats). |
| **Contract rule** | Rule **X1** (a cross-layer comparison is meaningful only over a layer-invariant body), Rule **X2** (claim withdrawn, decided), Rule **X5** (the phrase "cross-layer reproducibility" is retired). |
| **Acceptance criterion** | **AC-7**, replaced — ArenaPolicy equivalence under controlled library invocations (§5.1). |
| **Negative control** | None. X2-c is a measurement, not a rejection test; it has no negative control and cannot have one. |
| **Status** | **Open.** The claim is withdrawn (Rule X2) — that is a disposition, not a repair, and the divergence in the code is unchanged. X2-a rejected (false provenance: the CLI's hashed body would carry a `source_filename` the pipeline never emitted); X2-b rejected (normalisation of the only differing field). X2-c adopted, **unbuilt** — see F8. `mir_to_ir.rs` and `determinism.rs` both remain at 0-line diff. |

---

## F6 — Artifacts attributable to no single authority

| Field | Content |
|---|---|
| **Finding** | #6. `verify` returned `RejectAmbiguousWitness { authorities: [AstToMir, ArenaToMir] }` on **32 anchors = 8 fixtures × 4 stages**: G-024, G-025, G-028, G-029, G-031, G-035, G-066, G-090. |
| **Evidence** | Verifier output during the live run. All 8 are in the empty-MIR group. The refusal is the verifier's own verdict, not an assertion by the test. |
| **Root cause** | **Determined:** a MIR body of `[]` is reproduced identically by **both** lowering authorities, so the body carries no information discriminating between them, and `classify` correctly refuses to certify it. **Not determined:** why constants (G-058, G-059, G-137, G-139, G-140) are classified unambiguously while enums and traits are not — the mechanism inside `convert_program` was not verified. |
| **Contract rule** | Rule **X3** — authority attribution is a per-anchor disposition, distinct from pipeline success. Rule **X3.1** — the rejection stays visible and may not be suppressed. Rules **E1**, **E2**. |
| **Acceptance criterion** | §3.3 evidence disposition `Unattributable`. |
| **Negative control** | **B2** (adjacent: semantic/MIR failure must not yield downstream anchors) plus Rule X3.1's retention requirement. No dedicated control exists for attribution ambiguity itself. |
| **Status** | **Partially Resolved.** The verifier mechanism is **correct and verified** — it refused, and the refusal was accurate. What was defective is my own reporting: these 8 were folded into "derivable" and the refusal buried in a failure list. That reporting error is corrected in Revision 3. The contract forbids suppression (X3.1), but nothing enforces the reporting format, and the 8 remain in the corpus as required. |

---

## F7 — A bad assertion masked two findings for a full run

| Field | Content |
|---|---|
| **Finding** | #7. An earlier 8-fixture smoke run masked F5 and F6: a stricter assertion on MIR/MIR-opt distinctness fired first and aborted the test before the mismatch list printed. Both failures were present the whole time. |
| **Evidence** | The smoke run reported a distinctness assertion failure. The full run, after that assertion was removed, reported 92 failures that had been invisible. |
| **Root cause** | **Determined.** Assertion ordering — a stricter assertion fired before the list of real failures, so the test aborted early and reported nothing about the underlying defects. |
| **Contract rule** | Rule **E3** — every summary must state the qualifying subset beside the headline number. |
| **Acceptance criterion** | **AC-6** clause 4 — anchor distinctness is recorded, never asserted. |
| **Negative control** | **B3** (adjacent). No control asserts that a harness reports all failures rather than aborting at the first. |
| **Status** | **Partially Resolved.** The masking assertion was removed once. The generic failure mode — a tallied pass hiding a real defect — has **no structural prevention**. Rule E3 is textual. This is the strongest available argument against trusting any single pass tally, and it remains unguarded. |

---

## F8 — ArenaPolicy leakage hypothesis

| Field | Content |
|---|---|
| **Finding** | **Not a defect — an untested hypothesis.** Does `ArenaPolicy` change the artifact body? |
| **Evidence** | **None. No measurement has been made.** No number exists in either direction. Nothing in the live run bears on this question, because the run tested the retired CLI↔library comparison instead. |
| **Root cause** | **Not applicable — nothing has failed.** The question is open, not diagnosed. |
| **Contract rule** | Rule **X4** — ArenaPolicy equivalence is one narrow test with every other variable held constant. Rules **X4.1** (the only intended difference is `ArenaPolicy`, **proved not asserted**), **X4.2** (what it does and does not establish), **X4.3** (three separate checks, none substituting for another), **X4.4** (no normalisation, no substituted module identifier). |
| **Acceptance criterion** | **AC-7** (new) — two library derivations differing only in `ArenaPolicy` produce identical bodies, **or** the differing fixtures are named and reported. A difference is a finding to report, never a discrepancy to normalise away. |
| **Negative control** | None, by nature. This is an equivalence measurement, not a rejection test. Rule X4.1's proof obligation is the guard against a false pass. |
| **Status** | **Unmeasured.** X2-c is unbuilt. This is the single largest open question in Revision 3. |

---

## F9 — The B5 / P1 validation boundary

| Field | Content |
|---|---|
| **Finding** | The boundary between CLI manifest validation (P1 `validate()`), library witness verification (`verify()`), and ArenaPolicy equivalence (X2-c) is not enforced by anything, and the control meant to enforce it does not exist. |
| **Evidence** | **None — B5 has never been run, because it has never been written.** §10 of the amendment records that the live run produced no B5 result. |
| **Root cause** | **Determined structurally.** The production path has no `disposition` concept, so a manifest describing an uncompilable source is indistinguishable from one describing a compilable source at the verification entry point. The hole in F2 and the absence of B5 are the same fact. |
| **Contract rule** | Rule **B-R1** — B5 is bound to the production path in **both directions**. Testing a helper production does not use is not a substitute; testing a helper production does use is still insufficient if the production entry point can diverge from it. Rule **X4.3** — equal X2-c hashes do not validate the CLI manifest; P1 validation remains mandatory and untouched. |
| **Acceptance criterion** | §6.1 — B5 as a **mandatory regression gate** before any full-pipeline acceptance claim. |
| **Negative control** | **B5 itself.** Adversarial but schema-valid input: valid non-vacuous `fixture_identity`; four well-formed anchors whose hashes are **recomputed over their own bodies** so the control cannot pass for the trivial reason of a bad hash; `disposition` absent per today's schema; source known to fail compilation. Must be rejected by the same public verification entry point production uses, for the reason of missing disposition or failed stage — **a rejection caused by a corrupt hash or ill-formed manifest is not a pass.** |
| **Status** | **Pending Verification.** B5 is specified in mandated wording and has never been exercised. Expected to **fail** against current code, since today's manifest satisfies every check AC-2 performs. It stays red until P1–P3 are implemented — writing it before the fix is the point. Implementation is paused, so it cannot yet run. |

---

## What `10 / 118` does and does not mean

The figure **10 of 118 (8.5%)** counts distinct fixtures that are pipeline-`Accepted`,
fully `Attributable`, and four-way distinct.

It does **not** mean:

- **that X2-c succeeded** — X2-c has never been measured (F8)
- **that all 118 fixtures compiled** — 88 never reached the lowering stage (F2)
- **that the CLI manifest and the library witness agree** — that comparison is withdrawn (F5)
- **that M1-SG is ready for closure** — it is not, and Closure Review is not authorised

The prior figure of `0 / 118` was the honest ceiling of the **old X1 criterion**, which
has been withdrawn. It was deleted rather than carried forward because it described a
criterion that no longer exists. The two figures measure different things and must
never be presented as a progression.

## Standing separation — Rule X4.3

| Check | Subject | Authority for the verdict |
|---|---|---|
| **CLI manifest validation** | the shipping `--build-fingerprint` output | P1 `validate()` |
| **Library witness verification** | a `derive_witness` result | witness `verify()` |
| **ArenaPolicy equivalence** | the two X2-c library invocations | the Rule X4 comparison |

None substitutes for another. P1 validation is mandatory and unaffected by X2-c.

## Status

**REVISION 3 — DIRECTION ACCEPTED · TRACEABILITY TABLE — DRAFTED, PENDING REVIEW · CONTRACT APPROVAL — PENDING · IMPLEMENTATION — PAUSED.**

Producing this table required no modification to Revision 3, and no `cargo`, compile,
test run, source change, commit, or golden change. Filesystem reads only.