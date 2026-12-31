# M1-SG — Self-Grounded Contract Draft

**Track:** M1 — The Executable Canyon
**Sub-track:** M1-SG — Self-Grounded Re-baselining
**Mode:** CONTRACT DRAFTING ONLY (read-only exploration output)
**Baseline:** `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
**Tree:** `85ea4dc27eb15c824a8ca1b4329916087672bb1b`

**Verdict:** **CONTRACT-READY**

**No implementation authorization is implied by this document.**

---

## 0. Headline — what this contract is and is not

This is a **foundation** contract. It re-baselines stage identity and evidence
over the current production pipeline. It does **not** deliver the Executable
Canyon.

Stated plainly, because the name `M1-SG` could otherwise be read as "M1
recovered":

| Historical M1 obligation | Status under M1-SG |
|---|---|
| DoD-1 `Rvalue::Cast` never produced | **REMOVED / UNPROVABLE** — semantic, requires implementation |
| **DoD-2 void ABI: a void user function is forged as `i64`** | **REMOVED / UNPROVABLE** — semantic, requires implementation |
| DoD-3 LLVM IR text byte-stable | **IN SCOPE** — and currently *vacuously* verified (§4) |
| **DoD-4 executable capstones run via the production driver** | **REMOVED / UNPROVABLE** — the driver has no executable-emission flag |
| DoD-5 e2e accept fixtures without manual env | **REMOVED** — toolchain/environment concern |
| DoD-6 mutation-proven regression gate | already **CLOSED** |
| DoD-7 full-regression baseline | **IN SCOPE** — re-baselined to 3226/0 |

The Executable Canyon — **void-ABI correctness and a production driver that can
actually emit an executable** — remains **OPEN**. M1-SG supplies the
byte-grounded reference frame that any future canyon work would require. It does
not replace that work, and it does not claim to.

---

## 1. Authority

| Element | Authority | Basis |
|---|---|---|
| Lowering authority | **`AstToMir`**, mechanically derived | Observed on 15/15 sampled goldens; `NC-7` proves it cannot be forged (`REJECTED — claimed=ArenaToMir observed=AstToMir`) |
| Stage witness | **Layer-2 re-derivation** (`evidence_witness::derive_witness`) | Mandatory. `classify` compares `body_hash` (SHA-256 of canonical body) only |
| Manifest authority | **`EvidenceManifest::validate()`** (P1) | Enforced on **both** manifest-emitting paths before persistence (`main.rs:274`, `main.rs:396`) |
| Fixture authority | **HEAD-tracked golden corpus** (§6) | 150 tracked files, byte-identical to HEAD |
| Pipeline authority | `mir_to_ir.rs` **unmodified** vs HEAD | `git diff -- wtd/src/mir_to_ir.rs` = **0 lines** |

No authority is inferred from historical labels, doc titles, or prior statements.

**Provenance observed this cycle** (measured, not asserted):
`ast_to_mir.rs`, `arena_to_mir.rs`, `semantic_arena.rs` carry **+3 / +3 / +18**
lines respectively, and every one is P1 evidence plumbing —
`note_ast_to_mir_entry()`, `note_arena_to_mir_entry()`, and the
`instance_id` observation field. **No semantic lowering change is present in the
P1 worktree.**

---

## 2. Scope

**In scope:** establishing a byte-grounded, reproducible reference for
MIR / MIR-opt / LLVM-IR stage identity at current HEAD, over a HEAD-tracked
fixture corpus, under a frozen production policy, using the P1-validated evidence
path.

**Out of scope:** everything in §13 (Exclusions).

---

## 3. Provenance discontinuity

**Permanent and explicit.**

The historical M1 candidate does not exist in this repository. `M1-R2.patch` is
absent. `llvm_evidence.rs` is absent. No committed tree containing the 25
classified M1 hunks without the interleaved I11 delta exists
(`M1_DEPENDENCY_CLOSURE_R1.md` §4, "Missing artifact").

Consequently:

* Historical M1 provenance = **`PERMANENTLY UNAVAILABLE`**.
* No historical candidate artifact may be treated as authoritative.
* Reconstruction is not recovery. Re-implementation cannot manufacture
  provenance.
* M1-SG makes **no continuity claim** to the historical M1. It asserts a **new
  baseline** at `7d0ac19`.

---

## 4. Why M1-SG is needed — a byte-grounded finding

The exploration found that the current green suite **does not actually verify
LLVM IR**, despite reporting green.

`wtd/tests/golden_test.rs::run_llvm_golden` ends with:

```rust
} else {
    // LLVM expected file missing — skip LLVM comparison, OK for non-LLVM builds
}
```

Measured state of `wtd/tests/golden/llvm/`:

```
subdirs = 15      with source.sha = 15      expected.ll files = 0
```

So `golden_regression_llvm_tests` runs the full pipeline for 15 programs and
compares **nothing**. It contributes to `3226 passed / 0 failed` while asserting
no LLVM IR property whatsoever.

This is precisely the failure class this track exists to reject: **green from
vacuity**. It is also why the historical report recorded DoD-3 as failing 15/15 —
and why it cannot be closed by the legacy golden mechanism in its present state.

M1-SG addresses this with a different mechanism: the P1 **manifest anchors**
carry `artifact_hash` — a SHA-256 content hash of each stage artifact — which is
compared, not skipped. Anchor comparison has no "expected file missing" branch.

---

## 5. Frozen production policy

The reference is valid only under a frozen policy. Any change here invalidates
the reference and requires re-baselining.

| Element | Frozen value | Current location |
|---|---|---|
| Lowering authority | `AstToMir` | `arena_to_mir` / `ast_to_mir` |
| Arena policy (production) | **`Canonical`** — same arena for lowering and codegen | `evidence_witness.rs:59-62`; production `real_main` |
| Arena policy (OBS-1 measurement) | **`HeadFaithful`** — fresh arena, reproduces the divergence | `evidence_witness.rs:55-58`; `run_determinism_pipeline` |
| Optimizer | PassManager, `run_count=6`, measured | manifest `optimization` field |
| Anchor set | 4 anchors: `Mir`, `MirOpt`, `LlvmIr` (pre-opt), `LlvmIr` (post-opt) | observed on 15/15 |
| Manifest schema | `p1-evidence-1` | `evidence.schema_version` |
| Fixture digest | legacy MD5 (`fixture_identity`), SHA-256 (`fixture_hash`) | both preserved for golden compatibility |
| Binary identity | SHA-256 streaming + memoized | `compiler_binary_identity` |

---

## 6. Fixture-selection authority

Order §5 requires this to be *established*, not assumed. Basis:

1. **Tracked at HEAD.** `wtd/tests/certification/goldens/G-001.sha … G-150.sha` —
   **150/150** files tracked (`git ls-files`).
2. **Byte-clean.** `git status --porcelain -- wtd/tests/certification/goldens` →
   **empty**. Every fixture is byte-identical to HEAD.
3. **Regression-governed.** Already loaded by `golden_programs::load_golden_programs()`
   and asserted ICE-free by the existing control `certification_golden_programs_no_ice`
   (`certification_tests.rs:13`). Authority derives from the **suite that
   governs them**, not from historical M1 usage.
4. **Distinctness — stated honestly.** 150 files contain **118 distinct
   contents** (32 files are duplicate pairs). The corpus is **118 distinct
   programs**, not 150. Any claim of "150 distinct fixtures" would be false.

### 6.1 Feasibility measured this cycle

Sampling 15 programs evenly across the 118 distinct contents:

| Fixture | Exit | Persisted | `fixture_identity` | Anchors | Authority |
|---|---|---|---|---|---|
| G-001 | 0 | yes | `736f15be71712bd34aeef2d53e8bae17` | 4 | AstToMir |
| G-009 | 0 | yes | `9c1d94c618749be97071610cfad9f06f` | 4 | AstToMir |
| G-017 | 0 | yes | `991d2708570638aa7ba3c73c22ec4dec` | 4 | AstToMir |
| G-025 | 0 | yes | `9c6d350c1eb49329d0821437b0172ad6` | 4 | AstToMir |
| G-033 | 0 | yes | `04a2314c4d70f42c95024987a81df877` | 4 | AstToMir |
| G-041 | 0 | yes | `f0810412081b7079141ca540a3f30eb8` | 4 | AstToMir |
| G-049 | 0 | yes | `d30c5b6bd1ec0958a13b5f3c67dac657` | 4 | AstToMir |
| G-057 | 0 | yes | `8197a2ab78d80e3054396bb7c525bb75` | 4 | AstToMir |
| G-065 | 0 | yes | `aa46b467f985bdde4d705e679abd227e` | 4 | AstToMir |
| G-073 | 0 | yes | `74add458eb02adc0ba90e3e7c1a51094` | 4 | AstToMir |
| G-081 | 0 | yes | `e011cac975b11ac130abf0373001a128` | 4 | AstToMir |
| G-093 | 0 | yes | `53feb0996b5cdd774556bfd28912a87e` | 4 | AstToMir |
| G-113 | 0 | yes | `9a8fb63fc0de8aa34a586a4395282e34` | 4 | AstToMir |
| G-129 | 0 | yes | `67c674a3825e58c1b1e1041e2cfb76de` | 4 | AstToMir |
| G-145 | 0 | yes | `865a691ffe18ee63df6a039353224c09` | 4 | AstToMir |

**15/15 succeeded.** Distinct identities; none equal to `EMPTY_MD5`
(`d41d8cd98f00b204e9800998ecf8427e`); all four anchors present; authority
uniformly `AstToMir`.

**Not yet demonstrated:** the full 118. This is a *pending evidence
requirement*, not a blocker — §15 makes the full sweep an acceptance criterion.

---

## 7. Evidence Plan

For each of the 118 distinct fixtures:

1. Invoke the production path with cwd pinned to a scratch directory.
2. Require `manifest.validate() == Ok` before persistence (P1 gate).
3. Record `evidence.fixture_identity`, `evidence.compiler_binary_identity`,
   `evidence.schema_version`.
4. Record all 4 anchors: `stage`, `authority`, `artifact_hash`, `artifact_bytes`.
5. Record `obs1_findings()` — reported, never repaired.
6. Re-derive each anchor via Layer-2 `derive_witness` and confirm
   `artifact_hash == witness_hash`.
7. Repeat the run a fixed number of times and require byte-identical anchors.

---

## 8. Witness derivation

* Layer-2 re-derivation is **mandatory** and independent of the emitting path.
* The oracle is `witness.body_hash` (SHA-256 of the canonical body), never a
  label, never a caller-supplied authority.
* NC-7 remains the decisive anti-forgery control: a truthful `AstToMir` artifact
  with `authority := ArenaToMir` **must** yield
  `RejectAuthorityForgery { claimed: ArenaToMir, observed: AstToMir }`.
* If a claim cannot be re-derived independently, it is **not** evidence.

---

## 9. MIR / MIR-opt / LLVM-IR stage identity

| Stage | Token | Anchor requirement |
|---|---|---|
| MIR | `Mir` | present; `authority = AstToMir`; content hash recorded |
| MIR-optimized | `MirOpt` | present; **distinct** from `Mir` |
| LLVM IR pre-opt | `LlvmIr` | present; **distinct** from `MirOpt` |
| LLVM IR post-opt | `LlvmIr` (2nd) | present; recorded separately |

All four must be pairwise distinct on real programs. (On degenerate short inputs
the six PassManager passes are a no-op and the two LLVM anchors may coincide; the
stage label and arena `codegen_id` still distinguish them. Recorded as a known
limitation, not hidden.)

---

## 10. Pre/post-PassManager boundary

The PassManager boundary is an explicit measurement, not an inference:

* `optimization` reports `passmanager:run_count=6`.
* Pre- and post-optimizer LLVM IR are **separate anchors**.
* The optimizer is characterized as **measured** — where it is a no-op on a
  given fixture, that is recorded as a measurement, not assumed away.

---

## 11. Arena policy

Chosen explicitly, per order §4:

* **`Canonical`** — the policy for the M1-SG production reference. Production
  `real_main` uses one arena for lowering and codegen. The reference must
  describe the path that actually runs.
* **`HeadFaithful`** — retained **only** for OBS-1 detection, because it is the
  configuration in which the arena divergence is observable.

Both are observation channels. Neither repairs anything.

---

## 12. OBS-1 handling

**Detect-only. Unchanged. Not repaired by this contract.**

OBS-1 is surfaced on both manifest-emitting paths as a warning and is never used
to suppress persistence or to alter a hash. If a future, separately approved
contract proposes an arena repair, that is a **different contract**.

---

## 13. Exclusions

This contract does **not** authorize, and M1-SG does **not** deliver:

* Recovery, continuation, or reconstruction of the historical M1 candidate.
* Recreating `M1-R2.patch` or `llvm_evidence.rs`.
* Modifying M1 goldens (`wtd/tests/certification/goldens/**`).
* Modifying `wtd/tests/golden/llvm/**` or adding `expected.ll` files.
* Any ArenaToMir semantic repair; any global TypeId repair.
* DBLFREE changes.
* Void-ABI implementation (DoD-1, DoD-2).
* Production-driver executable emission (DoD-4).
* Integration Sweep, M1 Closure Review, M2/M3.
* Any commit.

---

## 14. Dependencies

| Dependency | Status |
|---|---|
| Production pipeline at `7d0ac19` | available |
| P1 evidence validation boundary | available (CLOSED / VERIFIED / FROZEN) |
| Layer-2 witness re-derivation | available |
| HEAD-tracked golden corpus (118 distinct) | available |
| `mir_to_ir.rs` unmodified | confirmed (0-line diff) |
| Historical M1 candidate provenance | **unavailable — permanently** |
| Semantic void-ABI authority | **unavailable — removed from this contract** |

---

## 15. Acceptance Criteria

All demonstrable from current HEAD. None requires the lost candidate.

**AC-1 — Fixture authority.** The corpus is 150 tracked files containing exactly
118 distinct contents; all byte-identical to HEAD; the distinct count is stated,
not inflated.

**AC-2 — Full-corpus evidence.** All **118** distinct fixtures produce a
persisted manifest with `validate() == Ok`. *(Not yet demonstrated — 15/15
sampled. This is the principal outstanding evidence obligation.)*

**AC-3 — No vacuous digest.** No persisted manifest has
`fixture_identity == d41d8cd98f00b204e9800998ecf8427e`; none is empty.

**AC-4 — Anchor completeness.** Every manifest carries exactly 4 anchors, each
with `stage`, `authority`, `artifact_hash`, `artifact_bytes`.

**AC-5 — Authority uniformity.** Every anchor reports `authority = AstToMir`,
derived mechanically. No label is trusted.

**AC-6 — Anchor distinctness.** On real programs the 4 `artifact_hash` values are
pairwise distinct; the degenerate short-input exception is recorded, not hidden.

**AC-7 — Witness agreement.** For every anchor,
`artifact_hash == witness_hash` under independent Layer-2 re-derivation.

**AC-8 — Anti-forgery.** NC-7 yields
`RejectAuthorityForgery { claimed: ArenaToMir, observed: AstToMir }`, unmodified.

**AC-9 — Determinism.** Per fixture, repeated runs yield byte-identical anchors
and identical `fixture_identity`.

**AC-10 — Binary identity.** `compiler_binary_identity` is a non-empty 64-hex
SHA-256, never `"unknown"`, never the vacuous digest.

**AC-11 — Non-regression.** Full regression stays at **≥ the current baseline**:
121 suites, 3226 passed, 0 failed, 0 panics/aborts, exit 0.

**AC-12 — LLVM verification is no longer vacuous.** The LLVM-stage comparison
actually compares something. Either the anchor-based evidence covers the stage
(AC-4/AC-7), or `golden_regression_llvm_tests` is explicitly documented as
comparing nothing. A green test that asserts nothing must not be counted as
verification.

**AC-13 — Scope integrity.** M1 goldens, `golden/llvm/**`, `mir_to_ir.rs`,
`M1-R2.patch`, `llvm_evidence.rs` unchanged. OBS-1 detect-only.

---

## 16. Failure semantics

* If any AC fails → M1-SG is **FAILED**, not partially passed.
* If `validate()` rejects any manifest → **STOP**; do not persist, do not proceed.
* If AC-2 shows any fixture that cannot produce valid evidence → **STOP** and
  report the exact fixture. Do not shrink the corpus silently.
* If AC-8 ever yields `Ok` for forged authority → **STOP immediately**; the
  two-layer design is broken and nothing else matters.
* If the full sweep is infeasible for resource reasons → record as
  **environmental**, never as a source failure, and do not claim AC-2.

---

## 17. Required live evidence

Written to `closure/evidence/M1-SG-EVIDENCE/`:

| Artifact | Content |
|---|---|
| `M1-SG-FIXTURE-AUTHORITY.txt` | tracked count, distinct count, duplicate pairs, byte-clean proof |
| `M1-SG-FULL-CORPUS-MANIFEST.txt` | all 118 results: exit, identity, anchors, hashes |
| `M1-SG-DETERMINISM-REPEAT.txt` | per-fixture repeat runs, byte-identical anchors |
| `M1-SG-WITNESS-AGREEMENT.txt` | `artifact_hash == witness_hash` per anchor |
| `M1-SG-NC7-POST.txt` | anti-forgery verdict |
| `M1-SG-LLVM-VACUITY-AUDIT.txt` | proof of the §4 finding + how AC-12 is met |
| `M1-SG-FULL-REGRESSION.txt` | exit, suites, failures, panics, aborts |
| `M1-SG-SCOPE-AUDIT.txt` | porcelain, per-file authorization, exclusions honoured |

No fabricated or hand-transcribed results.

---

## 18. Closure criteria

M1-SG may be declared CLOSED only when **all** of:

1. AC-1 … AC-13 satisfied with live evidence attached.
2. Every artifact in §17 present and byte-grounded.
3. A **separate** Closure Review has verified them.
4. The §19 non-continuity statement is reproduced verbatim in the closure record.

Implementation green alone does **not** authorize closure.

---

## 19. Explicit non-continuity statement

> **M1-SG asserts a new baseline at `7d0ac19`. It is NOT a continuation, recovery, or resumption of the historical M1. The historical M1 candidate is permanently unavailable and is not treated as authoritative anywhere in this contract. No claim of identity to that candidate is made or required. The Executable Canyon — void-ABI correctness (DoD-1, DoD-2) and production-driver executable emission (DoD-4) — remains OPEN and is NOT addressed by this contract.**

---

## 20. Conclusion

**CONTRACT-READY**

Every mandatory authority and evidence condition is sufficiently defined for
separate approval:

* Authority is the current production path with mechanically derived `AstToMir`,
  mandatory Layer-2 re-derivation, and mandatory P1 validation — all observed.
* Fixture authority is **established** on HEAD-tracked, byte-clean,
  regression-governed content, with the 118-vs-150 distinction stated honestly.
* Evidence capability is **demonstrated**: 15/15 sampled fixtures yield fresh,
  validated, 4-anchor manifests with distinct identities.
* The one historical criterion that genuinely translates (DoD-3) is in scope and
  its current vacuous verification is diagnosed with a byte-grounded cause.
* The historical criteria that cannot honestly translate are marked
  **REMOVED / UNPROVABLE**, not silently replaced.

The single outstanding obligation is **AC-2**: the full 118-fixture sweep, which
is pending evidence, not a missing authority.

**No implementation authorization is implied. Awaiting Contract Review / Approval.**

```text
M1 Exploration          ✓ complete
      ↓
M1-SG Contract Draft    ✓ THIS DOCUMENT — CONTRACT-READY
      ↓
Contract Review / Approval   ← next, separately authorized
      ↓
Implementation                ← NOT AUTHORIZED
```