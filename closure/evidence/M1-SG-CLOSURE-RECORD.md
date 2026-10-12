# M1-SG — Final Closure Record

| | |
|---|---|
| **Track** | M1-SG evidence-integrity amendment & review (Contract Revision 3) |
| **Baseline** | HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`, tree `85ea4dc27eb15c824a8ca1b4329916087672bb1b` |
| **Authority** | Architectural Closure Decision — **FINAL CLOSURE AUTHORIZED**, subject to three conditions |
| **Closure semantics** | Closing the **evidence-integrity review track** — **not** declaring the compiler architecture defect-free |
| **Status** | **M1-SG = CLOSED / VERIFIED (evidence-integrity track)** |
| **Commit state** | **None** — HEAD and working tree preserved; no commit, no merge |
| **Findings resolved** | **ZERO** |
| **Supersedes for closure status** | `M1-SG-REVIEW-GATE-REPORT.md`, `M1-SG-CLOSURE-REVIEW-DECISION-REPORT.md` |
| **Record review** | `M1-SG-CLOSURE-RECORD-REVIEW.md` — verdict: no substantive change |

---

## 1. Closure semantics — the architectural boundary

M1-SG closes the **evidence-integrity amendment/review track**: the question of *whether the
evidence this project produces is trustworthy*. It does **not** declare the compiler
free of architectural defects, and it does **not** resolve the underlying findings.

- **Zero findings are `Resolved`.** No finding may be promoted to `Resolved` by this record.
- The distinction must survive into the permanent record:
  **closed evidence-integrity track ≠ defect-free compiler.**
- Statements of `ArenaPolicy` equivalence/safety and any claim of CLI↔library agreement are
  **prohibited** in closure language (§7).

---

## 2. Accepted evidence (frozen)

### 2.1 AC-11 — PASS / VERIFIED

The independent reproduction satisfied the last required review item.

| Metric | Value |
|---|---|
| test targets | 124 |
| passed | 3226 |
| failed | 0 |
| ignored | 37 |
| real panics / `error: test failed` | 0 |
| OOM markers | 0 |
| cargo exit | 0 |
| parallelism / elapsed | `-j 1` / 25.2 min |

Attempt 1 is classified **environmental OOM** (host memory), not a regression.
The corrected panic predicate (`-cmatch 'panicked at|error: test failed'`, no bare `abort`)
is the authoritative interpretation for this review. `AC-11 = PASS / VERIFIED`.

### 2.2 X2-c / F8 — InvalidExperiment / Unmeasured

The evidence established that **same-policy execution is itself not stable enough to
isolate `ArenaPolicy` as the independent variable**. Therefore the experiment is
`InvalidExperiment` and **F8 = `Unmeasured`**, and this remains so in the final record.

- No statement such as `ArenaPolicy`-safe, `ArenaPolicy`-equivalent, or CLI↔library
  agreement may appear in the closure language.
- The `1700 → 1703` drift remains an **open determinism limitation**, not a resolved defect.

### 2.3 B5 / F9 — accepted

The production chain `validate() → production entry point → disposition → persisted
artifact → distinct exit code` is established. The architectural record retains
**B5 = PASS** and **F9 = `Implemented — Unverified`**, claim **`Void`**. No promotion to
`Resolved`.

### 2.4 F2 — accepted as independently evidenced

The persisted-artifact read-back establishes the claimed behavioural change independently
of B5. **F2 = `Implemented — Unverified`.** No promotion to `Resolved`.

### 2.5 P3 `--reproducible-check` — accepted Known Limitation

`--reproducible-check` applies the *validity* gate (`validate()`) but **not** the
*disposition* exit-code rule: a valid manifest for a `Rejected`/`Unavailable` source is
persisted with **exit 0**, whereas `--build-fingerprint` exits **3**. This is accepted as a
**Known Limitation / Bookmark** for this closure (§4). This is an explicit acceptance, **not**
a statement that P3 is fully implemented.

---

## 3. Final Finding Ledger

Preserved **exactly** as issued by the architectural closure decision:

| Finding | Final state |
|---|---|
| **F1** | `Unestablished` / `Implemented — Unverified` |
| **F2** | `Void` / `Implemented — Unverified` |
| **F3** | `Unestablished` / `Authorized — Pending Implementation` |
| **F4** | `Void` / `Not Authorized` |
| **F5** | `Withdrawn — Final` / `Not Authorized` |
| **F6** | `Unestablished` / `Authorized — Pending Implementation` |
| **F7** | `Unestablished` / `Authorized — Pending Implementation` |
| **F8** | `Unmeasured` / `Not Authorized` |
| **F9** | `Void` / `Implemented — Unverified` |

**Zero Findings = `Resolved`.**

---

## 4. Accepted Known Limitation — P3 `--reproducible-check`

**Decision: Known Limitation / Bookmark** (accepted by the architectural authority).

Rationale for acceptance:

- B5's contracted production entry point is `--build-fingerprint`; B5 evidence does not
  depend on `--reproducible-check`.
- F2 evidence does not depend on it; AC-11 and X2-c are unaffected.
- The gap is explicitly documented and carries an escalation rule.

**Escalation rule (retained, not discharged):** if P3 is subsequently interpreted as binding
to **every** publishing command, this becomes a **separate Finding** with its own negative
control and its own acceptance evidence. The limitation **must remain visible** in this
record and must not be silently dropped. Accepted limitation ≠ P3 fully implemented.

---

## 5. Outstanding limitations preserved

| # | Limitation / outstanding claim | Source | State at closure |
|---|---|---|---|
| 1 | Does `ArenaPolicy` change the artifact body? | F8 / X2-c | **UNANSWERED** — `InvalidExperiment` |
| 2 | In-process arena-state non-determinism (`lowering`/`codegen` ids; `1700`→`1703`) | AC-9 corrected | **OPEN** — holds across processes, not within |
| 3 | 88/118 sources never compiled (front-end unimplemented surface) | F2 / F3 | **OPEN** |
| 4 | G-031/G-035 declared generics yield `[]` MIR | F3 | **NOT DETERMINED** — Q8 open |
| 5 | Why constants classify unambiguously but enums/traits do not | F6 | **NOT DETERMINED** |
| 6 | B3 not written; B4 not written | F3 / F1 | **MISSING** controls |
| 7 | No structural prevention of first-failure masking | F7 | **OPEN** |
| 8 | CLI↔library agreement | F5 | **WITHDRAWN — FINAL**; 60/60 module-name divergence retained |
| 9 | Historical M1 obligations DoD-1, DoD-2, DoD-4, DoD-5 | Impl Report §6 | **OPEN / UNPROVABLE** — untouched |
| 10 | `--reproducible-check` P3 gap | §4 | **ACCEPTED KNOWN LIMITATION** |
| 11 | Goldens rendering `مت变量` where `متغير` expected | out of scope | **UNRESOLVED**, not investigated |
| 12 | `10 / 118` four-distinct-body observation | Impl Report | **OBSERVATION ONLY**, not a criterion |
| 13 | Any finding marked `Resolved` | — | **NONE** |

---

## 6. Documentation reconciliation performed (Order 1)

Documentation-only. **No source implementation change, no new behavioural work, no new
experiment.**

| # | Point | Action |
|---|---|---|
| 1 | Traceability Rev 2, "`10 / 118`" section said *Closure Review is not authorised* | Corrected: the figure does not itself support closure; Closure Review completed and Final Closure authorised, referring to this record |
| 2 | Traceability Rev 2, F9 `Finding` prose presented the pre-remediation state as current | Rewritten as of-the-finding / past tense; notes the B5 control now exists and is exercised |
| 3 | Implementation Report read as live status | Explicitly marked **HISTORICAL / PRE-AMENDMENT SNAPSHOT**; AC-11/AC-13/limitation rows flagged as superseded |

For full consistency, the Traceability Rev 2 footer was also reconciled
(`REVIEW GATE — PASSED · CLOSURE — AUTHORISED · ZERO FINDINGS Resolved`) and the stale
"resolving a finding is not authorised" phrase in its preamble was corrected. **No
classification was changed by any of these edits.**

---

## 7. Statements prohibited in closure language

The following must **not** appear in any closure text:

- that M1-SG declares the compiler architecture defect-free;
- that `ArenaPolicy` is safe or equivalent;
- that CLI and library agree;
- that any finding is `Resolved`;
- that P3 is fully implemented.

---

## 8. Conditions and disposition

| Condition (from the closure decision) | Disposition |
|---|---|
| AC-11 independent reproduction | **Met** — PASS / VERIFIED |
| X2-c `InvalidExperiment` retained; F8 `Unmeasured` | **Met** — preserved |
| B5 `PASS`, F9/F2 `Implemented — Unverified`, no `Resolved` | **Met** — preserved |
| P3 `--reproducible-check` accepted Known Limitation | **Met** — §4 |
| Documentation-only reconciliation of the three stale points | **Met** — §6 |
| No substantive change to evidence or classifications | **Confirmed** — `M1-SG-CLOSURE-RECORD-REVIEW.md` |

---

## 9. Freeze and state

- **M1-SG = CLOSED / VERIFIED** (evidence-integrity track).
- **Zero findings `Resolved`.**
- HEAD `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`; **0 commits**; working tree preserved
  (12 modified + 10 untracked, unchanged by this closure).
- No source implementation change, no P3 implementation, no ArenaPolicy determinism work,
  no F3/F6/F7 remediation, no new experimental track, no commit/merge.

**This record closes the evidence-integrity review, not the underlying compiler
architecture work.**
