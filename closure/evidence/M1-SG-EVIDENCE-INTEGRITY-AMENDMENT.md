# M1-SG — Evidence Integrity Amendment (Draft for Contract Amendment Review)

| | |
|---|---|
| **Status** | **REVISION 3 — DECISIONS ISSUED.** X1 withdrawn-final · X2-c approved, narrow scope · B5 approved and rebound · Finding 6 rejection retained. Awaiting final text review. |
| **Amends** | `A:\wtd\closure\evidence\M1-SG-CONTRACT-DRAFT.md` |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Implementation** | **PAUSED.** No code written against this amendment. |
| **Purpose** | Make it impossible to read *evidence produced* as *compilation succeeded*. |
| **Revision** | **3** — records the review decisions: X1 withdrawn **final** (§1.1), X2-c adopted with controlled invariants (§1.3, Rule X4), B5 rebound to the public production verification entry point (§6.1), `N1–N5` → `B1–B5`, AC-7 replaced (§5.1), findings→rules→ACs traceability table (§11) |

This document changes **no compiler behaviour**. It changes what the evidence layer
is permitted to claim. Every proposal below is either a definition, a rule about
what may be persisted, or a control that must fail when the rule is broken.

---

## 0. Why an amendment is required

The AC-2 sweep is **verified as data**:

```
118/118 fixtures  →  exit 0, manifest persisted, 4 anchors, 118 distinct
                     identities, 0 EMPTY_MD5
```

That result is true and is **not** evidence that any of the 118 fixtures
compiled. The sweep measured the evidence layer's ability to produce a manifest,
and the evidence layer produces one unconditionally.

The corpus is not the executable corpus the contract assumed:

| Reachability under the strict path | Distinct programs |
|---|---|
| Unparseable (parser errors) | **50** |
| Unanalyzable (semantic errors) | **38** |
| Derivable | **30** |
| — MIR body `[]` | **13** |
| — four mutually distinct bodies | **10** |

**88 of 118 sources never reached the lowering stage at all, yet all 88 received a
successful-looking 4-anchor manifest from the shipping command.**

---

## 1. Root cause: stage prerequisites are unevenly enforced

This is the load-bearing section. It is not a judgement about the compiler; it is
what the two code paths do today.

| Stage | Prerequisite | `lower()` — strict path | `run_determinism_pipeline` — shipping path |
|---|---|---|---|
| Parse | `parser.errors()` empty | **enforced** (`evidence_witness.rs:179`) | **NOT enforced** |
| Semantic | `analyzer.errors()` empty | **enforced** (`:188`) | **NOT enforced** |
| MIR | `generate_mir_from_program` error collector empty | **NOT enforced on the `AstToMir` branch** — the collector is bound to `_` (`:194`) | **NOT enforced** (`:84`) |
| MIR-opt | PassManager ran | runs unconditionally | runs unconditionally |
| LLVM-IR | `generate_ir_from_mir` | **no error channel exists** — returns `String` | **no error channel exists** |

Two consequences the contract does not currently forbid:

1. **A MIR failure still publishes downstream anchors**, even on the strict path,
   because the `AstToMir` branch discards the MIR error collector.
2. **An LLVM-IR anchor exists for every fixture that reaches codegen**, including
   fixtures whose MIR is `[]`. That 3465-byte body is a module preamble containing
   no function definitions. It is real text, and it is evidence of nothing.

Note also that the strict path's parser check (`:179`) sits **before** the authority
match, so it correctly guards both `AstToMir` and `ArenaToMir`. The MIR check does
not — it is inside the `ArenaToMir` branch only.

---

## 1.1 Finding 5 — the cross-layer agreement M1-SG was built on is impossible for LLVM-IR

This is the amendment's most serious content, because it invalidates the mechanism
M1-SG was chartered to demonstrate.

The full-corpus run failed AC-7's cross-layer check on **60 of 60 LLVM-IR anchors** —
all 30 derivable fixtures, both optimizer states:

```
G-001.sha: AC-7 cross-layer mismatch for LlvmIr/Some(PrePassManager):
  cli=017d55e743c0dc7f4cec71728e50461a5a17304ffe2a737f7529e5bc5824cf24
  rederived=1c6b4a4f49ed2517f43b5889b30bda875f6f71540e70e09b120d2ba362bba633
```

**Cause: the two layers generate LLVM IR under different module names.**

| Layer | module name argument |
|---|---|
| strict `lower()` | `P1_WITNESS_MODULE` = `"p1_witness_module"` (`evidence_witness.rs:40`) |
| shipping `run_determinism_pipeline` | `"determinism_test"` (`determinism.rs:112,169`) |

The module name is embedded in the emitted IR text, so the bodies differ by a
constant salt. MIR and MIR-opt bodies carry no module name, and **all 60 of those
anchors agreed**. The failure is specific and structural, not nondeterminism.

**Rule X1 — a cross-layer comparison is only meaningful over a layer-invariant
artifact body.** Before any cross-layer claim is made, the body must be proven
invariant to the parameters that differ between the layers. Today that invariant
holds for MIR and MIR-opt and provably fails for LLVM-IR.

**Rule X2 — DECIDED. The CLI↔library cross-layer agreement is withdrawn from M1-SG
permanently and is not re-establishable under this contract.**

Grounds as found: the two layers emit `source_filename` under different module names
(`P1_WITNESS_MODULE` at `evidence_witness.rs:40` vs `"determinism_test"` at
`determinism.rs:112,169`); the module name is a **real LLVM module attribute**
(`mir_to_ir.rs:162`), not a comment; the divergence appears on **60 of 60** LLVM-IR
anchors; and agreement on MIR and MIR-opt **does not** establish agreement on LLVM-IR.

Options considered, and their disposition:

| Option | Mechanism | Disposition |
|---|---|---|
| **X2-a** | both layers emit the same module name | **REJECTED** — the CLI's hashed body would carry a `source_filename` the shipping pipeline never emitted. That is false provenance inside the evidence body, the same defect family as Finding 2. It would also alter the shipping command's emitted `.ll`. |
| **X2-b** | exclude the module name from the hashed body, record it as separate metadata | **REJECTED** — it is a normalisation. `source_filename` is the *only* differing field, so normalising it makes the bodies equal by construction. The result would be "identical modulo module name", and no normalisation may be presented as preserving artifact identity before the contract proves it does. |
| **X2-c** | both derivations are library invocations differing **only** in `ArenaPolicy` | **APPROVED — NARROW SCOPE.** Defined in §1.3. |

**Rule X5 — the phrase "cross-layer reproducibility" is retired.** It must not appear
in any AC, tally, artifact, report or closure record as a claim of success. §1.3
defines the one comparison that is permitted, under a different name and a narrower
scope. Equal hashes on that comparison are not cross-layer reproducibility.

---

## 1.2 Finding 6 — 8 fixtures produce artifacts that are not attributable to any one authority

`verify` returned `RejectAmbiguousWitness { authorities: [AstToMir, ArenaToMir] }`
on **32 anchors — 8 fixtures × 4 stages**:

```
G-024  G-025  G-028  G-029  G-031  G-035  G-066  G-090
```

Every one of the 8 is in the empty-MIR group (§2.2). The reason is structural: a
MIR body of `[]` is reproduced identically by **both** lowering authorities, so the
body carries no information that discriminates between them. `classify` correctly
refuses to certify it.

**This is the verifier behaving correctly, and it is the same vacuity as Finding 1
in a different place.** The distinction matters for how results are counted:

* An empty artifact is **not** a failed verification. It is an artifact **unusable
  as authority evidence**.
* Under the old M1-SG counting these 8 were folded into "derivable" and their
  rejection was buried in a failure list. That was a reporting error.

**Rule X3 — authority attribution is a per-anchor disposition, distinct from
pipeline success.** An anchor whose body is reproducible by more than one authority
is `Unattributable` and must not be published as authority evidence, and must not be
counted toward any acceptance tally.

Note the interaction with §2.2: the **11 legitimately-empty** fixtures are not a
compiler defect, but 8 of them still cannot serve as authority evidence. "Correct
artifact" and "discriminating artifact" are different properties. The amendment
requires both to be stated.

**Rule X3.1 — the rejection is retained and stays visible.** `RejectAmbiguousWitness`
must remain present in reported results. These 8 fixtures may not be counted
`Accepted`, and may not be removed from the corpus. Suppressing the rejection — by
weakening `classify`, by excluding the fixtures, or by burying the refusal in an
unread failure list — is prohibited.

---

## 1.3 X2-c — ArenaPolicy equivalence, and the exact limit of what it proves

**Rule X4 — ArenaPolicy equivalence is one narrow test, with every other variable held
constant.** The only question is: *does `ArenaPolicy` itself change the artifact body?*
It is answered by two library invocations over the same fixture:

| | |
|---|---|
| Side A | `derive_witness(..., ArenaPolicy::HeadFaithful)` |
| Side B | `derive_witness(..., ArenaPolicy::Canonical)` |
| Fixture bytes | identical |
| Compiler identity | identical — same binary, same process |
| Stage configuration | identical — same stages, same order, same optimiser settings |
| Module name | one shared constant |
| CLI process | **none** |

**Rule X4.1 — the only intended difference is `ArenaPolicy`, and that must be proved,
not asserted.** Before any hash comparison is reported, the test must demonstrate that
the two sides differ in the policy argument and in nothing else. A comparison whose
remaining inputs are unverified proves nothing: any other varying parameter can
equally explain agreement *and* disagreement. Reporting the comparison without this
proof is a contract violation even if the hashes happen to match.

**Rule X4.2 — what X2-c does and does not establish.**

| X2-c DOES establish | X2-c does NOT establish |
|---|---|
| that `ArenaPolicy` does not leak into the artifact body, for the fixtures tested | that the CLI manifest is correct |
| a property of the evidence layer under controlled inputs | any CLI↔library agreement |
| | compilation success (§3.2) |

**Rule X4.3 — three separate checks; none substitutes for another.**

| Check | Subject | Authority for the verdict |
|---|---|---|
| **CLI manifest validation** | the shipping `--build-fingerprint` output | P1 `validate()` — schema, anchors, hashes, identity |
| **Library witness verification** | a `derive_witness` result | witness `verify()` — authority classification and attribution |
| **ArenaPolicy equivalence** | the two library invocations above | the Rule X4 comparison |

Equal hashes between the two X2-c sides do **not** validate the CLI manifest. P1
validation remains mandatory and is untouched by X2-c.

**Rule X4.4 — no normalisation, no substituted module identifier.** X2-c excludes both
X2-a and X2-b mechanisms: nothing is stripped from any body, and no module identifier
is replaced. Any future proposal to normalise a body requires a fresh contract revision
and a proof that the normalisation is narrow.

---

## 2. Definitions

### 2.1 What "Derivable" means

> **Derivable** — the strict path produced a MIR witness for the fixture *and* the
> fixture declares at least one program entity that MIR is obliged to represent.

The second clause is new. Under the old meaning, a fixture consisting only of an
`enum` declaration was "derivable" and produced `[]`, which was then indistinguishable
from a fixture whose function was silently dropped. Both counted as success.

### 2.2 What the 13 `[]` fixtures actually are

Inspected byte-for-byte. They are **not** all vacuous:

| Fixture | Source | `[]` verdict |
|---|---|---|
| G-024, G-090 | `enum` declarations | **legitimate** — no function declared |
| G-025 | generic `enum` | **legitimate** |
| G-058, G-059, G-137, G-139, G-140 | `const` declarations | **legitimate** |
| G-028, G-029, G-066 | `trait` declarations | **legitimate** |
| **G-031** | `دالة هوية<T>(قيمة: T) -> T { ارجع قيمة }` | **SILENT DROP** — declares a function |
| **G-035** | `دالة أكبر<T: قابل_للمقارنة>(أ: T, ب: T) -> T { … }` | **SILENT DROP** — declares a function |

**11 legitimate, 2 silent drops.** An empty MIR is the *correct* artifact for a
program that declares no functions. Conflating "correctly empty" with "failed to
lower" is the error the amendment removes. G-031 and G-035 declare functions and
produce nothing — that is the same family as the historical **DoD-1** gap
(`Rvalue::Cast` never produced), and it stays OPEN.

### 2.3 Are the 88 Unparseable/Unanalyzable failures, or expected outcomes?

**Neither — they are `Unavailable`.** They are the front end's unimplemented feature
surface, not regressions. Sampled sources:

| Construct | Fixtures | Front-end state |
|---|---|---|
| `استورد وقت::{…};` — import statements | G-124 | parse error |
| `تطبيق … لـ … { }` — impl blocks | G-093 | parse error |
| trait method with a non-`ذات` parameter | G-030 | parse error |
| tuple destructuring in `طابق` | G-045 | parse error |
| top-level `متغير س = 10` | G-060, G-074 | semantic error |

The boundary is sharp and demonstrable: `G-029` (`trait` with a **unary** `ذات`
method) parses cleanly; `G-030` (same `trait` with a **binary** method) does not.

Today these are indistinguishable from successes, because the shipping command
publishes a 4-anchor manifest for them. That indistinguishability is what this
amendment ends.

---

## 3. Per-fixture pipeline state machine

### 3.1 Stages and prerequisites

An artifact anchor may exist for stage *S* only if **every** prerequisite holds:

| Stage | Requires |
|---|---|
| `Mir` | parse clean **AND** semantic clean **AND** MIR error collector empty |
| `MirOpt` | `Mir` accepted **AND** PassManager reported execution |
| `LlvmIr` (pre) | `MirOpt` accepted |
| `LlvmIr` (post) | `MirOpt` accepted **AND** PassManager reported execution |

**Rule S1 — no anchor may exist for a stage whose prerequisite failed.** Today
`LlvmIr` anchors exist whenever MIR exists, regardless of MIR success.

**Rule S2 — a stage that cannot run is `Unavailable`, never `Accepted` and never
silently omitted.** `Absent` already exists in `BuiltManifest.absent`; it must be
promoted to a first-class, persisted, per-stage disposition rather than an
in-memory afterthought.

### 3.2 Terminal fixture dispositions

Every fixture resolves to exactly one. These are mutually exclusive and exhaustive;
a fixture that resolves to none is a contract violation and **must fail the suite**.

| Disposition | Meaning | Manifest persisted? | Anchors published? |
|---|---|---|---|
| `Accepted` | every prerequisite held; the declared artifacts exist and are attributable | yes | yes |
| `Rejected` | the compiler attempted the pipeline and it failed at a known stage | yes, **carrying the failure** | **no** |
| `Unavailable` | the source uses a construct the compiler does not implement; the compiler can neither accept nor reject | yes, **carrying the blocked construct** | **no** |

The distinction between `Rejected` and `Unavailable` is the substance of this
amendment. A compiler that cannot parse `استورد` has **no verdict** on that program.
Publishing four anchors is not a weak verdict; it is a fabricated one.

### 3.3 Evidence disposition — a second, independent axis

§3.2 classifies the **pipeline**. Findings 5 and 6 show that pipeline success and
evidence usability are separate questions, so each anchor carries its own
disposition. The two axes never substitute for each other.

This axis is **only** about authority attribution. It is deliberately separate from
ArenaPolicy equivalence (§1.3), which is a different question about a different pair
of artifacts, and from CLI manifest validation (Rule X4.3).

| Evidence disposition | Meaning |
|---|---|
| `Attributable` | the body discriminates exactly one lowering authority |
| `Unattributable` | the body is reproduced by more than one authority (Finding 6) — real artifact, no authority claim |
| `Non-substantive` | the body is legitimately empty because the program declares nothing at this stage — valid, but evidences nothing |

The Revision 2 disposition `Non-reproducible` is **removed**. It described the withdrawn
CLI↔library comparison and has no referent under X2-c.

**Rule E1 — an anchor's evidence disposition must be persisted, not inferred at read
time.** Today it is computed transiently by `verify` and then discarded, which is how
8 fixtures ended up counted as successes.

**Rule E2 — no tally may count an `Unattributable` or `Non-substantive` anchor as
verification.** This is the rule whose absence produced the AC-2 result.

**Rule E3 — every summary must state the qualifying subset beside the headline
number.** For this corpus the qualifying subset is **10 of 118** (8.5%): fixtures that
are pipeline-`Accepted`, fully `Attributable`, and four-way distinct. ArenaPolicy
equivalence is a **separate and not-yet-measured** figure and must never be folded into
this one (Rule X4.2). Any summary citing 118, 30 or 22 without naming the subset
overstates.

---

## 4. Redefined `--build-fingerprint` persistence semantics

Current behaviour, `main.rs:248-300`:

```
read fixture (fail loudly if unreadable, if empty)
report = run_determinism_pipeline(&source)      // discards all errors
if report.evidence.validate() is Err -> exit 1
write compiler_build.json                        // ALWAYS, for every source
return                                           // exit 0
```

**Rule P1 — the persisted manifest must describe the pipeline's disposition, not the
evidence layer's ability to emit a file.** The manifest gains a mandatory
`disposition` field carrying `Accepted | Rejected | Unavailable`, the terminal stage,
and the failing/blocked construct.

**Rule P2 — anchors are published only under `Accepted`.** Under `Rejected` and
`Unavailable` the manifest is persisted with `stage_anchors: []` plus the recorded
reason. Publishing anchors for a pipeline that failed is prohibited, not merely
discouraged.

**Rule P3 — exit code must follow disposition.** `Accepted` → 0. `Rejected` and
`Unavailable` → non-zero, and **distinct from each other** so a caller can tell a
compiler verdict from a missing-feature block without parsing text.

**Rule P4 — fixture identity is necessary and never sufficient.** A non-vacuous
`fixture_identity` proves only that the bytes read were the bytes hashed. It is not
evidence of compilation and must never appear in a summary as though it were.
Identity must be reported *alongside* disposition, never in place of it.

**Rule P5 — OBS-1 remains detect-only.** Unchanged by this amendment.

---

## 5. AC-6, redefined

The previous wording required the four anchors to be mutually distinguishable. **That
criterion was wrong and is withdrawn.** Mutual distinctness is not an invariant: for a
program declaring no functions, MIR and MIR-opt are *both correctly* `[]`, and the
LLVM bodies are the same preamble. Requiring distinctness would force the evidence
layer to fabricate difference.

**AC-6 (new) — anchor attribution and non-derivability.**

1. Every published anchor is attributable to a declared program entity.
2. **No anchor is published for a stage whose prerequisite failed** (Rule S1).
3. **Declaration-to-artifact correspondence** — if a fixture declares *F* functions,
   the MIR witness accounts for *F* functions, or the shortfall is reported as
   `Rejected`. This is the invariant that catches G-031 and G-035 without punishing
   enums, constants and `trait` declarations.
4. Anchor distinctness is **recorded, never asserted**. It is an observation about
   the corpus, not a criterion on the compiler.

Clause 3 is the real replacement. It is checkable, it is non-vacuous, and it fails
today on exactly two fixtures — which is the correct outcome for a measurement
harness.

### 5.1 AC-7, replaced — ArenaPolicy equivalence under controlled inputs

The previous AC-7 required the shipping command's `artifact_hash` to equal an
independently re-derived `body_hash`. **That criterion is withdrawn together with the
claim it carried (Rule X2) and must not appear in any tally.**

**AC-7 (new):**

1. Two library derivations of the same fixture, differing only in `ArenaPolicy`
   (`HeadFaithful` vs `Canonical`), produce identical artifact bodies — **or** the
   fixtures on which they differ are named and reported.
2. Rule X4.1 is proved for every comparison reported, not assumed.
3. The result is reported as **ArenaPolicy equivalence**, never as cross-layer
   reproducibility, and never as CLI manifest validation (Rule X4.3, Rule X5).

A difference found here is a **finding to be reported**, not a discrepancy to be
normalised away. If `ArenaPolicy` does change the body, that is precisely what this
criterion exists to detect.

---

## 6. Required negative controls — B1–B5

Each must **fail** if its property is violated. A control that passes regardless is
itself a vacuity hole, and each one below is the direct negation of a hole this
exercise has already found. Revision 2 labelled these `N1–N5`; the numbering is unified
to `B1–B5` so that one label governs the contract and the review.

| # | Control | Property proven |
|---|---|---|
| **B1** | A fixture with a parser error must not yield `Accepted`, and must not yield any anchor | parse failure cannot produce successful full-pipeline evidence |
| **B2** | A fixture with a semantic **or MIR** error must not yield downstream anchors | semantic/MIR failure cannot produce successful downstream anchors |
| **B3** | A fixture whose MIR body is `[]` **and** which declares ≥1 function must not satisfy "MIR accounts for declared functions" | `[]` does not automatically become proof of successful MIR |
| **B4** | A golden case with no `expected.ll` must not be counted as an LLVM comparison success | missing reference cannot produce comparison success |
| **B5** | an adversarial but schema-valid manifest must be **explicitly rejected by the public production verification entry point** | fixture identity plus a well-formed manifest is not proof of compilation |

### 6.1 B5 — mandated wording and binding

B5 is the direct control for Finding 2, and is a **mandatory regression gate** before
any full-pipeline acceptance claim.

> **B5** — Invoke **the same public verification entry point, with the same options and
> policy, that every shipping-produced manifest passes through**, with an input
> constructed to be maximally favourable to a false pass:
>
> - a schema-valid manifest;
> - a correct, non-vacuous `fixture_identity`;
> - `stage_anchors` populated with four well-formed anchors whose hashes are
>   **recomputed over their own bodies**, so no anchor is internally inconsistent and
>   the control cannot pass for the trivial reason of a bad hash;
> - `disposition` absent — today's schema;
> - the corresponding source text **known to fail compilation**.
>
> B5 passes **only if** that entry point returns an explicit rejection naming a
> disposition or a rejected stage — and rejects for that reason, not incidentally. A
> rejection caused by a corrupt hash or an ill-formed manifest is **not** a pass.
>
> B5 **fails if and only if** the production path itself is changed to accept. It must
> not be satisfiable by calling a helper the production path does not use.

**Rule B-R1 — B5 is bound to the production path in both directions.** Testing a
helper that production does not use is not a substitute. Testing a helper that
production *does* use is still insufficient if the production entry point can diverge
from it.

Under current code B5 is **expected to fail**: today's manifest satisfies every check
AC-2 performs. It stays red until P1–P3 are implemented. Writing it before the fix is
the point.

B1–B4 are expected to pass: B1/B2 already hold on the strict path, B3 will pass once
AC-6 clause 3 is implemented, B4 holds as of the `golden_test.rs` repair.

---

## 7. Reclassified prior results

| Prior claim | Status |
|---|---|
| "AC-2: 118/118 succeeded" | **RECLASSIFIED** — verified as evidence-layer throughput, not as compilation. Per contract §16 the corpus is **not** reduced; the 118 stand, reclassified. |
| "The cross-layer hash agreement is the load-bearing claim of the whole exercise; it is asserted for every anchor of every fixture." | **FALSIFIED.** It fails on **60 of 60** LLVM-IR anchors — structurally, due to module-name salt (Finding 5). MIR/MIR-opt agreed on all 60. **Withdrawn — final.** (Rule X2) |
| "13 fixtures hash an empty MIR, schema-valid" | **PARTLY WITHDRAWN** — 11 are legitimate (§2.2); 2 are silent drops (G-031, G-035). |
| "only 10/118 produce four distinct bodies" | **WITHDRAWN AS A CRITERION** — true as an observation, invalid as an acceptance criterion (§5). |
| "AC-7 covers 30 of 118" | **REPLACED** — the original CLI↔library cross-layer check is retired (Rule X2). AC-7 is now **ArenaPolicy equivalence** under controlled library invocations (§5.1, Rule X4). |
| "AC-12 vacuity in `golden_regression_llvm_tests`" | **RETAINED** — the repair stands; B4 institutionalises it. |
| "OBS-1 on all 118" | **RETAINED** — detect-only, unchanged. Confirmed live on all 118. |
| M1 historical obligations (DoD-1…DoD-5) | **REMAIN OPEN / UNPROVABLE** — untouched. G-031/G-035 are adjacent to DoD-1 but are **not** evidence about it. |

### The net result, stated plainly

| Stage of qualification | Fixtures |
|---|---|
| Tracked corpus | 150 files |
| Distinct programs | **118** |
| Pipeline `Accepted` | **30** |
| …and fully `Attributable` across all four anchors | **22** |
| …four-way distinct | **10** |
| **Maximum honestly claimable today** | **10 of 118** (8.5%) — pipeline-`Accepted`, fully `Attributable`, four-way distinct. ArenaPolicy equivalence is not counted here (Rule X4.2). |

---

## 8. Explicit non-actions

This amendment authorises **none** of the following, and implementing any of them
under this amendment is out of contract:

- no change to semantic compiler behaviour
- no deletion or exclusion of the 88 `Unavailable` fixtures
- no redefinition of corpus authority to reduce visible coverage
- no making every fixture fail to satisfy a criterion
- no `ArenaToMir` or `TypeId` repair
- no synthetic `expected.ll`
- no reconstruction of the historical M1 candidate, `M1-R2.patch` or `llvm_evidence.rs`

`mir_to_ir.rs` must remain at a **0-line diff** against `7d0ac19`. That is the
standing proof that no semantic repair was smuggled in under an evidence heading.

---

## 9. Decision requested

**On the integrity model**

1. **Adopt** the three-state pipeline disposition (§3.2) and the stage prerequisite
   table (§3.1)?
2. **Adopt** the second, independent evidence-disposition axis (§3.3, Rules E1–E3)?
3. **Adopt** the redefined `--build-fingerprint` persistence semantics P1–P4 (§4)?

**On the falsified mechanism — these block the rest**

4. **Adopt** X2-c (§1.3, Rules X4–X4.4) — ArenaPolicy equivalence with the invariants
   stated, narrow scope. Reject X2-a and X2-b (§1.1).
5. **Accept the final withdrawal** of the CLI↔library cross-layer agreement (Rules X2,
   X5). AC-6 replaced (§5), AC-7 replaced (§5.1).
6. **Accept** B5 with the behavioural wording (§6.1) as a mandatory regression gate.
   Approve B1–B5 unification and Rule B-R1 (§6.1).
7. **Confirm** the 88 `Unavailable` fixtures remain in the corpus and are reclassified
   rather than removed (§8). The rejection for Finding 6 is retained (§1.2, Rule X3.1).

**On the two fixtures that genuinely fail**

8. **Adjudicate G-031 and G-035** — a declared function producing `[]`. These are
   silent drops in the strict path. Do they belong to this amendment's
   `Rejected` disposition (§3.2), or to a future semantic contract? This amendment
   classifies them; it does not repair them, and the review must not let the
   classification read as a waiver.

On approval the sequence is: update contracts/tests to use the three-axis model → X2-c
as an **evidence-only test** under invariants → B5 turns green → **re-run live evidence
from scratch**. The existing full-corpus run is **retained as data**, is
banner-marked as such, and is not re-run; it is superseded, not invalidated, and is
never reused to close anything: it ended in 92 contract failures.

## 10. Run outcome, for the record

The full-corpus run completed in 20.8 min: **5 passed, 1 failed.**

| Test | Result |
|---|---|
| `m1_sg_ac1_fixture_authority_is_stated_not_assumed` | pass |
| `m1_sg_corpus_reachability_is_fully_classified` | pass |
| `m1_sg_ac8_authority_forgery_is_rejected` | pass |
| `m1_sg_ac9_repeat_runs_are_byte_identical` | pass |
| `m1_sg_ac12_llvm_stage_is_compared_by_content` | pass |
| `m1_sg_evidence_contract` | **FAIL — 92 contract failures** |

The 92 failures are the two findings above and nothing else: 60 CLI↔library LLVM-IR
mismatches (the retired AC-7 check) and 32 `RejectAmbiguousWitness` rejections. No
nondeterminism, no ICE, no fixture-identity failure, no AC-2/3/4/5/10 failure. OBS-1
diverged on all 118 as expected. AC-9 confirmed determinism on both sides for all
three fixtures compared.

**A note on why this took a 20-minute run to surface.** An earlier 8-fixture smoke
run masked both findings: a stricter assertion on MIR/MIR-opt distinctness fired
first and aborted before the mismatch list was reported. The failure was always
present. Removing the bad assertion exposed it. That is itself an argument for
§5's replacement criterion and for the review not to trust any single tallied pass.