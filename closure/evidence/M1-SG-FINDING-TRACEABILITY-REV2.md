# M1-SG — Finding Traceability (Revision 2)

| | |
|---|---|
| **Status** | **UPDATED AFTER EVIDENCE — FOR REVIEW.** Not contract text. **No finding is `Resolved`.** |
| **Supersedes** | `M1-SG-FINDING-TRACEABILITY-REV3.md` (draft, retained for audit) |
| **Tracks** | `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md` Revision 3 |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Implementation** | **P1–P3 + B5 implemented; evidence captured.** Regression gate re-run green (3226 passed / 0 failed / exit 0). Pending review-gate sign-off. |
| **Commit state** | 0 commits since baseline. The working tree carries the uncommitted P1–P3 + B5 + evidence-test changes; **nothing is committed** pending review-gate sign-off. |

## What changed from Revision 1 of this table

1. **Finding status, Claim status and Remediation status are now separate fields.**
   An `Open` observation does not imply a repair is owed, and a `Withdrawn` claim
   does not imply the underlying problem disappeared. Reading either as the other is
   exactly the confusion this table exists to prevent.
2. **Every Rule, AC and Control now carries a precise reference** — section number and,
   where it exists, source line.
3. **X2-c gained a three-valued verdict** (§ "Verdicts for X2-c"): `Pass` / `Fail` /
   `Invalid Experiment`, per the review.
4. **F2 and F9 are stated as distinct** — the wrong behaviour versus the absent
   enforcement.
5. `Not determined` root causes are **retained verbatim** — G-031/G-035 and the
   `convert_program` mechanism.

## Status vocabulary — three independent axes

| Axis | Values |
|---|---|
| **Finding status** | `Observed` · `Unmeasured` |
| **Claim status** | `Established` · `Unestablished` · `Withdrawn — Final` · `Void` |
| **Remediation status** | `Not Authorized` · `Authorized — Pending Implementation` · `Implemented — Unverified` |

**Remediation status is graded by evidence.** `Implemented — Unverified` means code
exists; where a generated control has actually been executed it is named in the
finding's own row. It is deliberately **not** `Resolved` — the vocabulary carries no
`Resolved` grade; resolving a finding is a Closure act this track does not perform, and the
final record carries **zero findings `Resolved`**.
After the P1–P3/B5 work, **F2 and F9** each have an exercised control (their rows
record it); every other Rule in Revision 3 remains textual and every other finding
stays at or below `Implemented — Unverified`.

**BLOCKING findings** are marked. **F8** remains blocking (X2-c). **F9**'s blocking
condition — B5 must be run against the production verification entry point — is now
met, and F9 is recorded `Implemented — Unverified`; it is no longer blocking at this
gate, but it is not `Resolved`.

---

## Index

| # | Finding | Claim | Remediation |
|---|---|---|---|
| **F1** | Missing `expected.ll` — comparison succeeded with no reference | `Unestablished` | `Implemented — Unverified` |
| **F2** | Manifest published for sources that never compiled | `Void` | `Implemented — Unverified` |
| **F3** | Empty MIR body `[]` hashed as an artifact | `Unestablished` | `Authorized — Pending Implementation` |
| **F4** | OBS-1 arena divergence | `Void` | `Not Authorized` |
| **F5** | Module-name divergence, 60 of 60 anchors | `Withdrawn — Final` | `Not Authorized` |
| **F6** | `RejectAmbiguousWitness` on 8 fixtures | `Unestablished` | `Authorized — Pending Implementation` |
| **F7** | An assertion masked two findings for a full run | `Unestablished` | `Authorized — Pending Implementation` |
| **F8** | `ArenaPolicy` leakage into the artifact body — **BLOCKING** | `Unmeasured` | `Not Authorized` |
| **F9** | B5 / P1 validation boundary | `Void` | `Implemented — Unverified` |

---

## F1 — LLVM golden comparison succeeded with no reference

| Field | Content |
|---|---|
| **Finding** | **Observed.** All 15 `golden/llvm/**` directories contain `source.sha` and zero `expected.ll`. `golden_regression_llvm_tests` reported success while comparing nothing. |
| **Evidence** | Filesystem census: 15 LLVM golden dirs, 0 `expected.ll`. Vacuity demonstrated by absence of the comparison target, not inferred. |
| **Root cause** | **Determined.** The comparison counted success without a reference to compare against; a missing `expected.ll` was not a precondition for the success path. |
| **Contract rule** | Rule **E2** (amendment §3.3, line 327) — no tally may count a comparison that did not occur. |
| **Acceptance criterion** | **AC-12** — the LLVM stage must be compared by content hash on both optimiser states. |
| **Negative control** | **B4** (amendment §6, line 430) — a golden case with no `expected.ll` must not be counted as an LLVM comparison success. **Not written.** |
| **Claim status** | `Unestablished` — no real LLVM golden comparison is in evidence. |
| **Remediation status** | **`Implemented — Unverified`.** `wtd/tests/golden_test.rs:296` — `run_llvm_golden` now returns `Result<bool, String>`; a missing `expected.ll` yields `Ok(false)`, counted as skipped and named `RAN BUT COMPARED NOTHING — NOT verification`. `m1_sg_ac12_llvm_stage_is_compared_by_content` passed in the live run. |
| **Review note applied** | The repair **prevents silent success**; it does **not** provide an LLVM golden comparison. Both halves stay on the record. |
| **Status** | Not `Resolved`. **B4 does not exist as a test**, so nothing prevents a future change restoring the vacuous success path. No synthetic `expected.ll` was created (amendment §8, line 497). |

---

## F2 — Manifests published for sources that never compiled

| Field | Content |
|---|---|
| **Finding** | **Observed.** `--build-fingerprint` exited 0 and wrote a schema-valid 4-anchor manifest for all 118 fixtures, including the 88 that never reached the lowering stage. |
| **Evidence** | 118/118 CLI sweep: exit 0, manifest persisted, 4 anchors, 118 distinct identities, 0 `EMPTY_MD5`. Reachability census: 50 unparseable, 38 unanalyzable, 30 derivable. The 88 received the same successful-looking artifact as the 30. |
| **Root cause** | **Determined.** `run_determinism_pipeline` (`wtd/src/determinism.rs:53`) never checks `parser.errors()`, never checks `analyzer.errors()`, and binds the MIR error collector to `_` at `determinism.rs:84`. `generate_ir_from_mir` has no error channel — it returns `String`. The same defect shape exists one layer down on the strict path at `evidence_witness.rs:194`. Stage prerequisites are unenforced on the shipping path (`evidence_witness.rs:179,188`; `determinism.rs:112,169`). |
| **Contract rule** | Rules **P1** (line 351), **P2** (356), **P3** (361), **P4** (365), all in amendment §4; **Rule S1** (§3.1, line 281); **Rule S2** (§3.1, line 284). |
| **Acceptance criterion** | **AC-2**, reclassified — evidence-layer throughput is not compilation. **AC-6** clause 2 via Rule S1 (§5, line 382). |
| **Negative control** | **B5** — see **F9**. |
| **Claim status** | `Void` — no compilation claim is derivable from a manifest. |
| **Remediation status** | **`Implemented — Unverified`.** Rules P1–P3 are implemented: `FixtureDisposition { Accepted, Rejected, Unavailable }` (exit 0/2/3), `Disposition { outcome, terminal_stage, detail }`, a **mandatory** `EvidenceManifest.disposition`, violations `MissingDisposition` and `AnchorsPublishedWithoutAcceptance`, and V4/V5 scoped to `Accepted`. F2's **own** behavioural control — independent of B5's pass/fail — is the persisted-artifact read-back in the `m1_sg_b5.rs` process binding: `shahin --build-fingerprint` on a source known to fail compilation exits **3**, and `compiler_build.json` is written carrying the failure — `evidence.stage_anchors == []` and `evidence.disposition.outcome == "Unavailable"`. The 4-anchor success manifest for an uncompiled source is gone. |
| **Review note applied** | No reliable `disposition` existed before; that absence **was** the finding. A `disposition` now exists and is mandatory. This row records **the behaviour**, not the guard — B5/F9 is separate. |
| **Status** | Open. The behaviour is fixed **and demonstrated on the production path**; `Implemented — Unverified` is the highest grade this vocabulary carries, and **no finding is `Resolved`**. AC-11's regression baseline was re-run after the change: **3226 passed / 0 failed / exit 0**. |

---

## F3 — Empty MIR bodies

| Field | Content |
|---|---|
| **Finding** | **Observed.** 13 of the 30 derivable fixtures hash a MIR body of `[]` (2 bytes) with byte-identical 3465-byte LLVM output. |
| **Evidence** | Per-fixture source inspection. **11 legitimate:** G-024/025/090 (`enum`), G-058/059/137/139/140 (`const`), G-028/029/066 (`trait`) — these declare **no function**, and empty MIR is the correct artifact. **2 silent drops:** G-031 `دالة هوية<T>` and G-035 `دالة أكبر<T>` each declare a function and produce `[]`. Corpus census: 33 of 118 distinct files declare no function, 85 do. |
| **Root cause** | **Determined for the 11:** empty MIR is correct for a program declaring no functions. **NOT DETERMINED for G-031 and G-035** — both declare *generic* functions, but whether the drop occurs at generic instantiation or at MIR generation was **not verified**. Adjacent to historical **DoD-1** (`Rvalue::Cast` never produced); this is **not** evidence about DoD-1. |
| **Contract rule** | Rule **S2** (§3.1, line 284) — a stage that cannot run is `Unavailable`, never `Accepted`, never silently omitted. Evidence disposition `Non-substantive` (§3.3, line 304). |
| **Acceptance criterion** | **AC-6** clause 3 (§5, line 382) — declaration-to-artifact correspondence: if a fixture declares *F* functions, the MIR witness accounts for *F*, or the shortfall is reported as `Rejected`. |
| **Negative control** | **B3** (§6, line 429) — a fixture whose MIR body is `[]` **and** which declares ≥1 function must not satisfy "MIR accounts for declared functions". **Not written.** |
| **Claim status** | `Unestablished` — the existence of a hash over an empty MIR body is not evidence that lowering succeeded. |
| **Remediation status** | **`Authorized — Pending Implementation`** for the 2 drops. The 11 legitimate cases are closed by definition, not by control. |
| **Status** | Open. AC-6 clause 3 is textual; **B3 does not exist**. Whether G-031/G-035 belong to `Rejected` or to a future semantic contract is **Q8, still open** (§9.8). Their classification must not be read as a waiver. |

---

## F4 — OBS-1 arena divergence

| Field | Content |
|---|---|
| **Finding** | **Observed.** All 118 shipping-command manifests carry a lowering/codegen arena divergence — 4 OBS-1 findings each. |
| **Evidence** | Live sweep: `obs1` column = 4 on every one of 118 fixtures. Reported, never repaired. Implementation at `wtd/src/evidence_provenance.rs:796` (`obs1_findings`). |
| **Root cause** | **Determined but deliberately unrepaired.** OBS-1 findings derive from arena entry accounting across the lowering boundary. |
| **Contract rule** | Rule **P5** (§4, line 370) — OBS-1 remains detect-only. |
| **Acceptance criterion** | None. This is not an acceptance criterion and must not be converted into one. |
| **Negative control** | **None, and none is requested.** A control here would require repairing the divergence, which amendment §8 prohibits. |
| **Claim status** | `Void` — no claim is made that the divergence was repaired or removed. |
| **Remediation status** | **`Not Authorized`.** No `ArenaToMir` or `TypeId` repair is in scope (§8). |
| **Closure implication** | **No repair is required for closure of an independent evidence contract**, provided the contract never claims the divergence was fixed or removed. The divergence must remain visible in every report. |
| **Status** | `Open — by design`. A standing observation. Recording a control here would misrepresent a deliberate non-action as a defect prevented. |

---

## F5 — Module-name divergence

| Field | Content |
|---|---|
| **Finding** | **Observed and retained.** The CLI↔library bodies differ on **60 of 60** LLVM-IR anchors — all 30 derivable fixtures, both optimiser states. MIR and MIR-opt agreed on all 60 of theirs. |
| **Evidence** | `cli=017d55e7…` vs `rederived=1c6b4a4f…`. `evidence_witness.rs:40` passes `P1_WITNESS_MODULE = "p1_witness_module"`; `determinism.rs:112,169` pass `"determinism_test"`. The name is emitted at `mir_to_ir.rs:160` (comment) and **`mir_to_ir.rs:162` (`source_filename`, a real LLVM module attribute)**. |
| **Root cause** | **Determined.** The two layers call codegen with different module-name arguments and the name is inside the hashed body. MIR and MIR-opt bodies carry no module name, hence their agreement. Structural, not nondeterminism — confirmed by AC-9 byte-identical repeats. |
| **Contract rule** | Rule **X1** (§1.1, line 98) — a cross-layer comparison is meaningful only over a layer-invariant body. Rule **X2** (line 103) — claim withdrawn, decided. Rule **X5** (line 120) — the phrase "cross-layer reproducibility" is retired. |
| **Acceptance criterion** | **AC-7**, replaced (§5.1, line 397) — ArenaPolicy equivalence under controlled library invocations. |
| **Negative control** | None. X2-c is a measurement, not a rejection test. |
| **Claim status** | **`Withdrawn — Final`** — the claim *cross-layer reproducibility* is withdrawn from M1-SG. |
| **Observation status** | **`Retained`** — the 60-of-60 divergence is a standing fact and does not disappear because the claim built on it was withdrawn. |
| **Remediation status** | **`Not Authorized`.** X2-a rejected — the CLI's hashed body would carry a `source_filename` the pipeline never emitted, i.e. false provenance. X2-b rejected — normalisation of the only differing field, which Rule X4.4 forbids. `mir_to_ir.rs` and `determinism.rs` both remain at 0-line diff. |
| **Status** | Claim withdrawn; divergence retained and unaddressed. X2-c, the replacement measurement, is **Unmeasured** — see F8. |

---

## F6 — Artifacts attributable to no single authority

| Field | Content |
|---|---|
| **Finding** | **Observed.** `verify` (`evidence_witness.rs:593`) returned `RejectAmbiguousWitness { authorities: [AstToMir, ArenaToMir] }` on **32 anchors = 8 fixtures × 4 stages**: G-024, G-025, G-028, G-029, G-031, G-035, G-066, G-090. |
| **Evidence** | Verifier output during the live run. All 8 are in the empty-MIR group. The refusal is the verifier's own verdict, not an assertion by the test. |
| **Root cause** | **Determined:** a MIR body of `[]` is reproduced identically by **both** lowering authorities, so the body carries no information discriminating between them and `classify` correctly refuses. **NOT DETERMINED:** why constants (G-058, G-059, G-137, G-139, G-140) classify unambiguously while enums and traits do not — the mechanism inside `convert_program` (`wtd/src/convert.rs`) **was not verified**. |
| **Contract rule** | Rule **X3** (§1.2, line 149) — authority attribution is a per-anchor disposition, distinct from pipeline success. Rule **X3.1** (line 159) — the rejection stays visible and may not be suppressed. Rules **E1** (line 323), **E2** (327). |
| **Acceptance criterion** | Evidence disposition `Unattributable` (§3.3, line 304). |
| **Negative control** | **B2** (line 428, adjacent) — semantic/MIR failure must not yield downstream anchors. **No dedicated control exists for attribution ambiguity itself.** |
| **Claim status** | `Unestablished` — these 8 artifacts cannot support an authority claim. |
| **Remediation status** | **`Authorized — Pending Implementation`** for the reporting defect; the verifier mechanism itself needs none. |
| **Review note applied** | The rejection is correct and known. **Preventing it from being counted `Accepted` needs an implemented, proven control** — which does not exist. Rule X3.1 is textual. |
| **Status** | Partially resolved. The verifier behaved correctly; my own reporting folded these 8 into "derivable" and buried the refusal in a failure list. That reporting error is corrected in Revision 3. The 8 remain in the corpus, as required. |

---

## F7 — An assertion masked two findings for a full run

| Field | Content |
|---|---|
| **Finding** | **Observed.** An earlier 8-fixture smoke run masked F5 and F6: a stricter assertion on MIR/MIR-opt distinctness fired first and aborted the test before the mismatch list printed. Both failures were present throughout. |
| **Evidence** | The smoke run reported a distinctness assertion failure. The full run, after that assertion was removed, reported 92 failures that had been invisible. |
| **Root cause** | **Determined.** Assertion ordering — a stricter assertion fired before the list of real failures, so the test aborted early and reported nothing about the underlying defects. |
| **Contract rule** | Rule **E3** (§3.3, line 330) — every summary must state the qualifying subset beside the headline number. |
| **Acceptance criterion** | **AC-6** clause 4 (§5, line 382) — anchor distinctness is recorded, never asserted. |
| **Negative control** | **B3** (adjacent). **No control asserts that a harness reports all failures rather than aborting at the first.** |
| **Claim status** | `Unestablished` — no claim of closure rests on a pass tally alone. |
| **Remediation status** | **`Authorized — Pending Implementation`.** The masking assertion was removed once; the generic failure mode has no structural prevention. |
| **Review note applied** | **Closure is not declared before there is evidence that a failure surfaces and is not swallowed.** Nothing today produces that evidence. |
| **Status** | Partially resolved. The strongest available argument against trusting any single pass tally, and it remains unguarded. |

---

## F8 — ArenaPolicy leakage hypothesis — **BLOCKING**

| Field | Content |
|---|---|
| **Finding** | **Unmeasured.** Does `ArenaPolicy` change the artifact body? |
| **Evidence** | **Measured — experiment INVALID.** X2-c ran over the full corpus (118 distinct fixtures × 3 stages). 90 comparisons were performed; **89 bodies identical, 1 differs** (G-063/Mir, first diff at byte 1272); 264 stage derivations were refused at a prerequisite (parse/semantic/MIR), not by policy. Invariants 1–5 **PROVED**; invariant 6 **UNPROVEN**. The single cross-policy difference lands on the **same fixture** whose same-policy `Canonical` repeat is not reproducible (`lowering=1700` vs `1703`, `Mir`; `1721` vs `1724`, `MirOpt`), so the difference **cannot be attributed to `ArenaPolicy`**. Verdict = **`InvalidExperiment`**: neither Pass nor Fail may be recorded. Artifact: `m1sg_x2c_run.txt`. |
| **Root cause** | **Determined for the invalidity; NOT for policy leakage.** The same-policy repeat diverges only in `lowering_id`/`codegen_id` (e.g. `1700`→`1703`) inside one process, so a hash over a body that embeds those ids is not reproducible within a process. This is **process-global arena-state drift**, not an `ArenaPolicy` effect. The earlier "G-063 ArenaPolicy leak" reading stays **withdrawn** and must not be reported as policy leakage. |
| **Contract rule** | Rule **X4** (§1.3, line 169). Rules **X4.1** (183), **X4.2** (190), **X4.3** (198), **X4.4** (209). |
| **Acceptance criterion** | **AC-7** (new, §5.1 line 403) — two library derivations differing only in `ArenaPolicy` produce identical bodies, **or** the differing fixtures are named and reported. A difference is a finding to report, never a discrepancy to normalise away. |
| **Negative control** | None by nature — an equivalence measurement, not a rejection test. Rule **X4.1**'s proof obligation is the guard against a false pass. |
| **Claim status** | `Unmeasured`. No statement may be made in **either** direction. |
| **Remediation status** | **`Not Authorized`** — X2-c is an evidence-only test, not a compiler change. |
| **Status** | **`Unmeasured` — BLOCKING.** X2-c has now run and returned **`InvalidExperiment`** — a valid experiment did not complete, so F8 does **not** move. **X2-c is not accepted merely because two hashes match**, and it is equally not rejected because one differs under an invalid control. |

### Verdicts for X2-c

Three-valued. A match without a proved invariant is not a pass.

| Verdict | Condition |
|---|---|
| **`Invalid Experiment`** | any X4.1 invariant is unproven. **Neither Pass nor Fail.** |
| **`Fail`** | all invariants proved, and bodies differ — `ArenaPolicy` leaks |
| **`Pass`** | all invariants proved, and bodies are identical for every fixture tested |

**Measured result: `Invalid Experiment`** — invariants 1–5 proved, invariant 6 unproven.
The one body that differs across policies (G-063/Mir) is the same fixture that fails the
same-policy repeat, so no `ArenaPolicy` attribution is possible. **Neither Pass nor Fail.**

### X4.1 invariants — each must be proved, not assumed

| # | Invariant | Status |
|---|---|---|
| 1 | fixture bytes identical | **Proved** |
| 2 | compiler binary identity identical | **Proved** |
| 3 | process identity identical | **Proved** |
| 4 | stage configuration identical | **Proved** |
| 5 | module-name constant identical | **Proved** |
| 6 | the only intended difference is `ArenaPolicy` | **Unproven** — same-policy repeat not reproducible |

**If any row is unproven the verdict is `Invalid Experiment`.** Equal hashes over an
experiment whose other inputs are unverified can be explained by any varying
parameter — it proves nothing.

---

## F9 — The B5 / P1 validation boundary

| Field | Content |
|---|---|
| **Finding** | **Observed (as of the finding).** At the time of the finding the boundary between CLI manifest validation (P1 `validate()`, `evidence_provenance.rs:724`), library witness verification (`verify`, `evidence_witness.rs:593`), and ArenaPolicy equivalence (X2-c) was enforced by nothing, and the control meant to enforce it did not exist. The control (B5) now exists and is exercised — see Evidence and the Update blockquote below. The finding is retained as a record of the historical state, **not** as a current claim. |
| **Evidence** | **B5 executed (Rev 3, Rule B-R1).** Library binding: production's exact call `EvidenceManifest::validate()` rejects the adversarial manifest with **0 incidental and 1 disposition-named** violation (`MissingDisposition`). Process binding: `shahin --build-fingerprint` exits **3** (`Unavailable`) and persists `compiler_build.json` with `evidence.stage_anchors == []` and `evidence.disposition.outcome == "Unavailable"`. Rule-P3 binding: `Unavailable`→3 vs `Rejected`→2, distinct. All four B5 bindings pass. Artifact: `m1sg_b5_run.txt`. |
| **Root cause** | **Determined structurally.** At the time of the finding the production path had no `disposition` concept, so a manifest describing an uncompilable source was indistinguishable at the verification entry point from one describing a compilable source. P1–P3 added the missing concept; B5 exercises it. |
| **Contract rule** | Rule **B-R1** (§6.1, line 457) — B5 is bound to the production path **in both directions**. Rule **X4.3** (§1.3, line 198) — equal X2-c hashes do not validate the CLI manifest; P1 validation remains mandatory and untouched. |
| **Acceptance criterion** | §6.1 (line 433) — B5 as a **mandatory regression gate** before any full-pipeline acceptance claim. |
| **Negative control** | **B5 itself** (§6.1, mandated wording). |
| **Claim status** | **`Void`** — the claim *the boundary is unenforced* is refuted by measurement: B5's production binding rejected and recorded the failure. No claim that enforcement is absent survives. |
| **Remediation status** | **`Implemented — Unverified`.** B5 is written and has been exercised: both the library call site and the real production binary reject, and the rejection names a disposition or a failed stage. Rule B-R1 holds in both directions. `Implemented — Unverified` is the highest grade the vocabulary carries; **no finding is `Resolved`**. |
| **Status** | **Exercised against the production entry point; still not `Resolved`.** B5 ran against the public production verification path (`--build-fingerprint` → `validate()`, and the real binary). The guard now exists and is exercised, so the finding's blocking condition is met; it stays on the record because no finding becomes `Resolved` in this table. |

> **Documentation correction (review).** F9 previously read `Remediation: Not
> Authorized`, which conflated *the result has not been measured* with *the test is not
> authorised to run*. B5 is an enforcement test the contract **requires**; it was never
> unauthorised, only unbuilt and unrun. With implementation open, remediation was
> `Authorized — Pending`. **Finding status and Claim status are unchanged** — they do not
> move until B5 evidence exists.
>
> **Update — B5 executed.** B5 has since run against the production path (evidence
> above). The claim *enforcement is absent* is therefore `Void`, and remediation is
> `Implemented — Unverified`. **Finding status stays `Observed`** — the structural
> absence was real and remains on the record.

### F2 and F9 are distinct, not one finding

| | F2 | F9 |
|---|---|---|
| **What it is** | the **wrong behaviour** — a successful manifest for a source that failed in the compiler | the **absent enforcement** that prevents that behaviour |
| **Evidence state** | Observed 118 times; now fixed and demonstrated | B5 written and exercised against the production path |
| **Fixed by** | implementing Rules P1–P3 | implementing and running B5 |

**They are related, and neither substitutes for the other.** F2 is the hole; F9 is the
missing guard. A guard that is specified but unbuilt leaves the hole open.

### B5 acceptance — the binding that must hold

B5 must prove that the **public production verification entry point** rejects a
manifest that is formally correct but carries no evidence of successful compilation.

**If a separate helper test passes while the production entry point does not reject,
B5 has failed.** A helper is not a substitute (Rule B-R1). This is the exact shape of
F6's original reporting error and of F7's masked assertion — a check that exists but
does not guard the real path.

---

## `10 / 118` — what it does and does not mean

The figure **10 of 118 (8.5%)** counts distinct fixtures that are pipeline-`Accepted`,
fully `Attributable`, and four-way distinct.

It does **not** mean:

- **that X2-c succeeded** — X2-c is **Unmeasured** (F8)
- **that all 118 fixtures compiled** — 88 never reached the lowering stage (F2)
- **that the CLI manifest and library witness agree** — that claim is **Withdrawn — Final** (F5)
- **that this figure itself supports closure** — it does not; closure rests on the tracks named in the closure record, not on this figure. (Closure Review has since been completed and Final Closure authorised — see `M1-SG-CLOSURE-RECORD.md`.)

The prior figure `0 / 118` was the honest ceiling of the **old X1 criterion**, now
withdrawn. It was deleted rather than carried forward because it described a criterion
that no longer exists. The two figures measure different things and must never be
presented as a progression.

## Standing separation — Rule X4.3

| Check | Subject | Authority for the verdict |
|---|---|---|
| **CLI manifest validation** | the shipping `--build-fingerprint` output | P1 `validate()` — `evidence_provenance.rs:724` |
| **Library witness verification** | a `derive_witness` result | `verify` — `evidence_witness.rs:593` |
| **ArenaPolicy equivalence** | the two X2-c library invocations | the Rule X4 comparison |

None substitutes for another. P1 validation is mandatory and unaffected by X2-c.

## Status

**REVISION 3 — DIRECTION ACCEPTED · TRACEABILITY REV 2 — UPDATED AFTER EVIDENCE · F8 `Unmeasured` (X2-c `Invalid Experiment`) · F9 `Implemented — Unverified` · CONTRACT APPROVED FOR IMPLEMENTATION (LIMITED) · P1–P3 + B5 IMPLEMENTED, EVIDENCE CAPTURED · REVIEW GATE — PASSED · CLOSURE — AUTHORISED (FINAL RECORD: `M1-SG-CLOSURE-RECORD.md`) · ZERO FINDINGS `Resolved`.**

The original production of this table required no modification to Revision 3 and no
`cargo`, compile, test run, source change, commit, or golden change. **This update was
made after the P1–P3/B5 evidence runs; it changed no source, no golden, and committed
nothing** — the runs and their artifacts are named in the rows above.