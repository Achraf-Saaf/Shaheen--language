# M1-SG — Closure Review Decision Report

| | |
|---|---|
| **Contract** | `M1-SG-EVIDENCE-INTEGRITY-AMENDMENT.md` Revision 3 |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Authorization** | **CLOSURE REVIEW AUTHORIZED — FINAL CLOSURE NOT AUTHORIZED** |
| **Scope reviewed** | AC-11 · X2-c/F8 · B5/F9 · F2 · F1/F3/F6/F7 |
| **Status** | **REVIEW COMPLETE — SUBMITTED FOR ARCHITECTURAL APPROVAL.** No closure declared by this report. **Nothing committed.** |
| **Inputs** | Review-Gate Report; Finding Traceability Rev 2; Implementation Report; Amendment Rev 3; `m1sg_regression.txt`; `m1sg_regression_rerun2.txt`; `m1sg_b5_run.txt`; `m1sg_x2c_run.txt` |

This is the deliverable named by the architectural decision. It **performs** the six
Closure-Review scope items and returns a recommendation. It does **not** declare final
closure; that decision belongs to the architectural authority.

---

## 0. Authorization and boundaries actually observed

| Constraint | State |
|---|---|
| No implementation changes | **Honoured** — no source changed during this review |
| No additional tests outside review scope | **Honoured** — only the existing AC-11 gate was re-run (scope item 5) |
| No commits or merges | **Honoured** — 0 commits; HEAD stays `7d0ac19` |
| Preserve working-tree state | **Honoured** — same 12 modified + 10 untracked files (8 test files + 2 source files); HEAD unchanged; no new files authored |
| Evidence runner regex correction | **Applied** — corrected panic-detection retained; original backed up (scope item 1 condition) |

The only artifact this review creates is **this report**; the only tool artifact it
regenerates is the AC-11 reproduction output (§6). No finding was moved, and no evidence
document was edited, so the material under review is unchanged.

---

## 1. Scope items → what was checked

| # | Scope item | Where answered |
|---|---|---|
| 1 | Evidence-to-claim traceability | §2 |
| 2 | Report ↔ Traceability Rev 2 consistency | §3 |
| 3 | `--reproducible-check` P3 gap as explicit disclosure | §5 |
| 4 | No classification promoted beyond its proof | §4 |
| 5 | AC-11 reproducibility + corrected panic logic | §6 |
| 6 | Unresolved limitations and outstanding claims | §7 |

---

## 2. Evidence-to-claim traceability matrix

Each accepted item is traced from **claim → contract rule → artifact → what the proof
establishes → what it explicitly does NOT establish**. The last column is the guard
against promotion (§4).

| Accepted claim | Rule / AC | Artifact | Establishes | Does **not** establish |
|---|---|---|---|---|
| **AC-11 PASS** (3226 / 0 / exit 0) | AC-11 | `m1sg_regression.txt`; independent reproduction `m1sg_regression_rerun2.txt` | The non-ignored suite did not regress; `passed ≥ 3226`, `failed = 0`, `exit = 0`; reproduced over a second full run | That M1-SG is complete; that any M1-SG evidence test ran (they are all `#[ignore]`d) |
| **X2-c = `InvalidExperiment`** | §1.3, X4.1–X4.4 | `m1_sg_x2c.rs`; `m1sg_x2c_run.txt` | Invariants 1–5 hold; invariant 6 does **not**, so the experiment is invalid | **Nothing** about `ArenaPolicy` leakage; **nothing** about CLI↔library agreement; not a Pass, not a Fail |
| **B5 PASS** | §6.1, B-R1, P1–P3 | `m1_sg_b5.rs`; `m1sg_b5_run.txt` | The named production entry point (`--build-fingerprint` → `validate()`, and the real binary) rejects an adversarially-successful manifest, naming a disposition, not incidentally | That F8 is answered; that F2 is `Resolved`; that `--reproducible-check` obeys P3 (§5) |
| **F9 = `Implemented — Unverified`; claim `Void`** | B5 / B-R1 | B5 artifact | The guard now exists and is exercised against production | That F9 is `Resolved`; that any *other* boundary is enforced |
| **F2 = `Implemented — Unverified`** | P1–P3 | persisted `compiler_build.json` read-back in B5's process binding | The behaviour is fixed on the production output (`stage_anchors == []`, `disposition.outcome == Unavailable`, exit 3) | That F2 is `Resolved`; the proof is F2's own, **not** inferred from B5's pass |

**Traceability verdict: complete.** Every accepted claim has a named artifact, a contract
clause, and an explicit non-claim.

---

## 3. Report ↔ Traceability Rev 2 consistency

The Review-Gate Report §6 status table and the Traceability Rev 2 **Index** were compared
field by field:

| Finding | Review-Gate Report §6 | Traceability Rev 2 Index | Match |
|---|---|---|---|
| F1 | `Unestablished` / `Implemented — Unverified` | same | ✅ |
| F2 | `Void` / `Implemented — Unverified` | same | ✅ |
| F3 | `Unestablished` / `Authorized — Pending Implementation` | same | ✅ |
| F4 | `Void` / `Not Authorized` | same | ✅ |
| F5 | `Withdrawn — Final` / `Not Authorized` | same | ✅ |
| F6 | `Unestablished` / `Authorized — Pending Implementation` | same | ✅ |
| F7 | `Unestablished` / `Authorized — Pending Implementation` | same | ✅ |
| F8 | `Unmeasured` / `Not Authorized` | same | ✅ |
| F9 | `Void` / `Implemented — Unverified` | same | ✅ |

The F8 per-invariant table (1–5 `Proved`, 6 `Unproven`) and the measured
`Invalid Experiment` verdict appear identically in both documents. **Consistency: no
divergence.** Documentation staleness observations are recorded in §8; none is a
status divergence between these two documents.

---

## 4. Classification-promotion audit

| Question | Finding | Evidence |
|---|---|---|
| Was X2-c promoted to `Pass` or `Fail`? | **No** | Verdict logic returns `InvalidExperiment` and the test fails by design; the run reported invariant 6 `UNPROVEN` |
| Was the lone cross-policy difference reported as policy leakage? | **No** | It is reported as coincident with the same-policy instability on the same fixture; not attributed to `ArenaPolicy` |
| Was a hash match turned into CLI↔library agreement? | **No** | Agreement claim is `Withdrawn — Final` (F5); Rule X4.3 separation is stated in both documents |
| Was F8 moved off `Unmeasured`? | **No** | F8 stays `Unmeasured` / `Not Authorized` |
| Were F2/F9 marked `Resolved`? | **No** | Both `Implemented — Unverified`; the vocabulary carries no `Resolved` grade and it is stated |
| Did B5's pass leak into F2's status? | **No** | F2's behavioural proof is its own persisted-artifact read-back, explicitly labelled independent of B5 |
| Was AC-11 promoted? | **No** | Reported as a false-positive reconciliation; the substantive bar (3226 / 0 / exit 0) is what is accepted |
| Did P1–P3 execution become "all findings fixed"? | **No** | F3/F6/F7 unchanged; no finding resolved |

**Promotion verdict: none found.**

---

## 5. Explicit disclosure — `--reproducible-check` P3 gap

### 5.1 What the option is expected to do

Rule P3 (amendment §4, line 361) is unqualified: **"exit code must follow disposition —
`Accepted` → 0; `Rejected` and `Unavailable` → non-zero, and distinct."**

### 5.2 What it actually does today

`wtd/src/main.rs:333-453`. In order: runs the pipeline `iterations` times; compares seven
hashes; prints an environment snapshot; calls `baseline.evidence.validate()` and exits 1
if it is `Err` (`:425-431`); surfaces OBS-1; writes `compiler_build.json`; then

```rust
return;   // main.rs:452  -> exit 0
```

It **never calls `report.exit_code()`**. Consequences, stated exactly:

- An **invalid** manifest is correctly stopped (the `validate()` gate at `:425`).
- A **valid** manifest for a `Rejected` / `Unavailable` source — i.e. one that truthfully
  records a failed compilation with `stage_anchors: []` and a non-`Accepted` disposition
  — is persisted and the command **exits 0**. `--build-fingerprint` on the same source
  exits **3**.

So the gap is narrow and precise: `--reproducible-check` applies the *validity* gate but
not the *disposition* exit-code rule.

### 5.3 Is it in scope, and does it affect any evidence?

| Question | Answer |
|---|---|
| Named production entry point for B5? | **No** — the contract names `--build-fingerprint` (§6.1, Rule X4.3). B5 binds to it. |
| Does the gap invalidate B5? | **No** — B5 does not use `--reproducible-check`. |
| Does it invalidate F2's behavioural proof? | **No** — F2's proof reads the `--build-fingerprint` artifact. |
| Does it affect X2-c or AC-11? | **No** — X2-c is library-only; AC-11 is a test-count gate. |
| Is it in the *spirit* of P3? | **Yes** — P3 is stated generally, and this is a second command that publishes `compiler_build.json`. |

### 5.4 Why it was not repaired in scope

Applying `exit_code()` there changes `--reproducible-check`'s exit code for non-`Accepted`
sources, which **risks flipping** the currently-passing A4/A5 remediation test
`bom_only_gap_is_unchanged_and_is_not_an_invalid_persistence` (`tests/p1_a4_a5_remediation.rs:452`,
which asserts `Some(0)` on that path) — depending on the BOM-only input's disposition,
which this review did not measure. Either way, making that change is an
implementation/test change, outside this review's authorization.

### 5.5 Classification — recommendation (decision belongs to the architectural authority)

> **Recommended: Known Limitation / Bookmark, not a standalone M1-SG Finding.**
> Rationale: the contract's B5 entry point is `--build-fingerprint`; the gap changes no
> accepted evidence; and it is a P3-conformance gap in a secondary publishing command.
> **Escalation trigger:** if the architectural authority reads Rule P3 as binding on
> *every* publishing command, this becomes an **independent Finding** — a second
> enforcement gap of the same family as F9 — and would require its own negative control
> (a B5-shaped test bound to `--reproducible-check`) plus its own acceptance evidence.
> Either way it is **recorded now and must not be silently dropped at final closure.**

---

## 6. AC-11 reproducibility and corrected panic-detection logic

### 6.1 The corrected predicate, retained in the evidence runner

The original predicate flagged `VIOLATED` on a passing test because of a case-insensitive
regex:

```powershell
# OLD (false positive): 'abort' matched the NAME of a passing test:
#   inv_e1_7_shadow_mode_does_not_abort_clean_program
$panics = @($txt | Where-Object { $_ -match 'panicked at|error: test failed|abort' }).Count

# CORRECTED (retained): case-sensitive, no bare 'abort'
$panics = @($txt | Where-Object { $_ -cmatch 'panicked at|error: test failed' }).Count
```

The corrected runner is now `C:\Users\user\AppData\Local\Temp\opencode\m1sg_regression.ps1`;
the original is preserved at `m1sg_regression.ps1.orig`, and the original output at
`m1sg_regression.txt`.

### 6.2 Reproducibility attempt 1 — blocked by an environment OOM

The first reproduction (`cargo clean` + full suite, corrected runner) **did not
complete**. After `cargo clean` removed 16.4 GiB, recompiling the `shahin` library
aborted:

```
rustc-LLVM ERROR: out of memory
Allocation failed
error: could not compile `shahin` (lib); 97 warnings emitted
Caused by: process didn't exit successfully: rustc.exe ... (exit code: 1073741845)
```

- The host had **16 GB RAM but only ≈2.8 GB free virtual memory** at the time
  (Opera/Discord/agent processes resident).
- This is an **environment resource failure**, not a test failure and not a code
  regression: rustc never finished the `lib` crate, so **no test executed** (the tally
  correctly shows 0 targets).
- The corrected runner still behaved correctly on that input: it reported
  `0 targets / 0 passed / 0 failed / exit 101` and **`VIOLATED`** — which is the honest
  verdict for a run in which the build could not produce a test binary.

### 6.3 Reproducibility attempt 2 — result: COMPLETE

Attempt 2 resumed from the already-compiled dependencies (`cargo clean` **not** repeated)
with `-j 1`, and **completed in 25.2 minutes**. Full console log: `m1sg_regression_rerun2.txt`.

```
=== exit=0  elapsed=25.2 min ===
---- AC-11 tally (CORRECTED panic detection) ----
  test targets                : 124
  aggregated passed           : 3226
  aggregated failed           : 0
  ok lines                    : 3226
  FAILED lines                : 0
  ignored lines               : 37
  REAL panics/errors          : 0
  (informational) names with 'abort': 1
  OOM markers                 : 0
  cargo exit                  : 0
  AC-11 NON-REGRESSION : HOLDS
```

### 6.4 AC-11 result of this Review

| Metric | Original run (`m1sg_regression.txt`) | Independent reproduction (`m1sg_regression_rerun2.txt`) |
|---|---|---|
| test targets | 124 | **124** |
| passed | 3226 | **3226** |
| failed | 0 | **0** |
| ignored | 37 | **37** |
| real panics / `error: test failed` | 0 | **0** |
| names containing `abort` (informational) | 1 | **1** |
| OOM markers | — | **0** |
| cargo exit | 0 | **0** |
| verdict (corrected) | **HOLDS** | **HOLDS** |

**Independent reproduction = PASS.** The reproduction is byte-for-byte consistent with the
original on every gate: same target count (124), same passes (3226), zero failures, zero
panics/`error: test failed`, zero OOM markers, and `exit = 0`. The larger literal target
count vs. the historical `121` is the documented three all-`#[ignore]`d evidence binaries.

The corrected panic-detection logic is also confirmed against the original artifact:
re-running the corrected predicate over `m1sg_regression.txt` yields `real panics = 0` and
`names containing 'abort' = 1`, isolating the prior false positive to the passing test name
`inv_e1_7_shadow_mode_does_not_abort_clean_program`.

**Scope item 5: satisfied** — AC-11 reproduces, and the corrected panic logic is retained
and re-validated on a fresh run.

---

## 7. Unresolved limitations and outstanding claims register

| # | Limitation / outstanding claim | Source | State |
|---|---|---|---|
| 1 | Does `ArenaPolicy` change the artifact body? | F8 / X2-c | **UNANSWERED** — `InvalidExperiment` |
| 2 | In-process arena-state non-determinism (`lowering`/`codegen` ids; `1700`→`1703`) | AC-9 corrected | **OPEN** — determinism holds across processes, not within |
| 3 | 88/118 sources never compiled (front-end unimplemented surface) | F2 / F3 | **OPEN** — imports G-124, impl G-093, binary trait methods G-030, tuple patterns G-045, top-level stmts G-060/074 |
| 4 | G-031/G-035 declared generics yield `[]` MIR | F3 | **NOT DETERMINED** — Q8 open |
| 5 | Why constants classify unambiguously but enums/traits do not | F6 | **NOT DETERMINED** |
| 6 | B3 not written; B4 not written | F3 / F1 | **MISSING** controls (B1/B2 hold; B5 passes) |
| 7 | No structural prevention of first-failure masking | F7 | **OPEN** |
| 8 | CLI↔library agreement | F5 | **WITHDRAWN — FINAL**; 60/60 module-name divergence retained |
| 9 | Historical M1 obligations DoD-1, DoD-2, DoD-4, DoD-5 | Impl Report §6 | **OPEN / UNPROVABLE** — untouched |
| 10 | `--reproducible-check` P3 gap | §5 | **KNOWN LIMITATION** (bookmark; escalate per §5.5) |
| 11 | Goldens rendering `مت变量` where `متغير` expected | out of scope | **UNRESOLVED**, not investigated |
| 12 | `10 / 118` four-distinct-body observation | Impl Report | **OBSERVATION ONLY**, not a criterion |
| 13 | Any finding marked `Resolved` | — | **NONE** |

**Outstanding claim that must not be made:** that M1-SG is closed, that `ArenaPolicy` is
safe, or that CLI and library agree.

---

## 8. Documentation consistency observations (non-blocking)

1. **Traceability Rev 2, "`10 / 118`" section** — the clause "and Closure Review is not
   authorised" is now stale: Closure Review **is** authorised (final closure is not). The
   section's conclusion (not ready for closure) still holds. *Recommend a one-line
   correction at final closure; not changed here to preserve the reviewed artifact.*
2. **Traceability Rev 2, F9 `Finding` prose** is present-tense ("enforced by nothing"),
   which now describes a fixed state; the adjacent **Update — B5 executed** blockquote
   resolves it. *Cosmetic.*
3. **Implementation Report** is a **pre-amendment snapshot** ("PAUSED — AMENDMENT
   REQUIRED", "STOPPED AT CONTRACT AMENDMENT REVIEW"). Its AC-11 row ("not re-run") and
   Known Limitation 5 ("detect-only, unfixed") describe the pre-remediation state and are
   superseded by the Review-Gate Report and Traceability Rev 2. *Not a live status
   document; flagged so it is not read as current.*
4. **Working-tree count reconciliation.** The architectural decision records "12 modified
   + 8 untracked". `git status --porcelain` reports **12 modified + 10 untracked** — the
   8 test files (`m1_sg_b5`, `m1_sg_evidence`, `m1_sg_x2c`, `p1_a4_a5_remediation`,
   `p1_control_ledger`, `p1_evidence_controls`, `p1_nc7_named_control`,
   `p1_provenance_assertions`) **plus** the 2 untracked source files
   (`src/evidence_provenance.rs`, `src/evidence_witness.rs`). No file was added or removed
   during this review; the count is stable across the whole exercise.

---

## 9. Closure Review decision (recommendation to the architectural authority)

The six scope items are complete:

1. **Traceability** — complete (§2).
2. **Consistency** — Review-Gate Report ↔ Traceability Rev 2: no divergence (§3).
3. **P3 gap** — disclosed with expected/actual behaviour, scope, evidence impact, and a
   classification recommendation (§5).
4. **No promotion** — no classification exceeds its proof (§4).
5. **AC-11 reproducibility + corrected logic** — corrected predicate retained and
   re-validated; **independent reproduction = PASS** (124 targets / 3226 passed / 0 failed
   / 37 ignored / 0 panics / exit 0; attempt 1 was a host OOM, attempt 2 completed).
6. **Limitations register** — every unresolved limitation and outstanding claim recorded
   (§7).

**Recommendation:** the Closure Review finds **no ground to reopen P1–P3**, and confirms
the mandatory finding states — **F8 `Unmeasured`; F9 `Implemented — Unverified` (claim
`Void`); F2 `Implemented — Unverified`; F1/F3/F6/F7 unchanged; no finding `Resolved`** —
as required. Evidence for X2-c, B5 and AC-11 is internally consistent and not promoted
beyond its proof.

**Conditions the review places on any final-closure decision:**

1. `--reproducible-check` P3 gap (Limitation 10) must be **either** explicitly accepted as
   a Known Limitation **or** promoted to an independent Finding with its own control —
   it may not be dropped.
2. F8 stays `Unmeasured`; no final-closure text may imply `ArenaPolicy` equivalence.
3. The stale lines in §8 should be reconciled so the record has no present-tense
   contradictions.

**This report does not close M1-SG.** On the architectural authority's acceptance, final
closure may be issued; until then the state is: **Closure Review authorized, final closure
not authorized, nothing committed.**

---

## 10. Stop condition

Review complete. **Stop after review**, as instructed. No implementation change, no
commit, HEAD at `7d0ac19`, working tree preserved.
