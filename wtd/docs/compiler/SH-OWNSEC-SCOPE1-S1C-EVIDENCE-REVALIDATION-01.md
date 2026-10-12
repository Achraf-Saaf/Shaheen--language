# SH-OWNSEC-SCOPE1 — S1-C: Evidence Revalidation & Correction Plan

- **Authority:** Architectural Lead
- **Baseline:** HEAD `7642a685245effb5ac69594dc9ac4ac165b52bfe`, branch `milestone/i9.3`, tree `ebaf5a8d3e4103de635f7a1b412044c3f69d00ef`
- **Status:** READ-ONLY EVIDENCE — DELIVERED
- **Implementation:** NOT AUTHORIZED
- **This document:** new, untracked; no existing artifact modified.

---

## §0 Read-only declaration

This artifact is documentation and evidence only. It performs no production wiring, no carrier
authorization, and no code/test/fixture/spec/frozen-contract/existing-contract change. It runs no
build, no test, and no executable. It performs no Git mutation: no stage, commit, reset, clean,
restore, stash, checkout, rebase, or branch switch. All tracked modifications, untracked files,
stashes, refs, branch, and HEAD are preserved. S6 and Scope 2 closure status are not reopened.

Where a claim cannot be verified from the tree, it is marked **UNAVAILABLE** and the missing
evidence is named. No claim of Gate wiring, freeze ratification, or verified rejection behavior is
made.

---

## §1 Authority and invariants (restated from the S1-C directive)

1. `FREEZE_R0` remains **CANDIDATE / NOT RATIFIED**.
2. `Ownership Gate` is the **intended normative authority**, not an established production
   enforcement mechanism.
3. `OwnershipPass` remains **advisory / oracle-only**.
4. No production wiring, no carrier authorization, no code/test/spec edits, no Git/GitHub writes.
5. Preserve all tracked modifications, untracked files, stashes, refs, branch, and HEAD.
6. Do not reopen S6 or Scope 2 closure status.

---

## §2 Method, notation, and version discipline

- **`HEAD`** = the content of the Git blob at `HEAD` (`git cat-file blob HEAD:<path>`), LF-only
  (`CR = 0`). **`WORKTREE`** = the file on disk (`A:\wtd\<path>`), CRLF. HEAD and WORKTREE line
  references are never combined and are always labeled.
- **HEAD line count** is the count of `LF` bytes in the raw blob (all three primary blobs end with
  LF, so `lines = LF`). **WORKTREE line count** is `(Get-Content <path>).Count`.
- HEAD identity is the **blob ID** (re-hashed with `git hash-object` to confirm). WORKTREE identity
  is the **SHA-256** of the file bytes.
- **Observation classes:** `DECLARED` (a document asserts it) · `OBSERVED` (directly reproduced from
  the tree at a stated version) · `INFERRED` (a conclusion drawn from OBSERVED facts, not directly
  executed).
- **Citation status:** `VERIFIED` · `STALE` · `UNAVAILABLE` · `CONTRADICTED`.

---

## §3 Source identity

### §3.1 Primary source files

| path | HEAD blob | HEAD bytes | HEAD lines (LF, CR=0) | WORKTREE SHA-256 | WT bytes | WT lines | WT EOL |
|---|---|---|---|---|---|---|---|
| `wtd/src/main.rs` | `4132a6982039c6a2cd4b7f64ae68a5af7d46087d` | 38533 | 969 | `C584138E224A3947EF7E665C4AC9A0C7A886BBDE3F07B3A3C9C04EAC5942E9AB` | 55578 | 2508 | CRLF |
| `wtd/src/arena_to_mir.rs` | `1bb8695396004535daa9c9cdd92a21827c3b2d91` | 345202 | 7272 | `03B789977655D6B354E02EE349F09C7E7EA4E9D33CC020E3B13ED3F0A5DA582C` | 353252 | 13646 | CRLF |
| `wtd/src/semantic_arena.rs` | `210984a80ade24a93b4c7322796ca62f4fdf9307` | 407327 | 8945 | `30D8840063D415DE8745649E6ED054F314EA5CEB49E466A5BCBDEDDFD0741E3D` | 416272 | 8945 | CRLF |

`semantic_arena.rs`: `git status --porcelain` reports **no entry** → content-identical to HEAD.
Byte delta `416272 − 407327 = 8945` = its line count, and `CR = LF = 8945` → the WORKTREE copy
differs from HEAD **only** by line-ending normalization (CRLF), not by content. All line numbers
below for `semantic_arena.rs` are therefore valid for **both** HEAD and WORKTREE.

`main.rs` (Δ `+17045` B, `2508` vs `969` lines) and `arena_to_mir.rs` (Δ `+8050` B, `13646` vs
`7272` lines) are **genuinely modified** content, not EOL-only.

### §3.2 Auxiliary files cited by this review

| path | tracked? | HEAD blob | HEAD bytes | WORKTREE note |
|---|---|---|---|---|
| `wtd/src/lib.rs` | yes (dirty) | `bd0b34459cfa4564ec0265142cc4107df6501b7a` | 186648 | SHA-256 `CCC7B9003D5A054A744A47BDBDEE6FA860D16B8DD7239ED71FC8295B8EDEA9F3`, 5335 lines; diff `+2675 / −845` |
| `wtd/src/type_properties.rs` | yes (dirty) | `8e78c82e74e0c736354231276a0dadc1744940fd` | 3896 | SHA-256 `18CFFD00D5166839A6F3B4144ECD5AA8D57F340B945E60103E14EB888F9033DA`; diff `+83 / −24` |
| `wtd/src/pass_manager/context.rs` | yes (dirty) | `18dfdd8506437d31ab0af877051bd9c00a304aed` | 2511 | SHA-256 `2B51DBCA3DB27B9AA705AD255D12EBC9D0B88DA02EC2391D07689BDCB17A0B63` |
| `wtd/src/pass_manager/manager.rs` | yes (clean) | `186074c1b18f1cc3796ac8f99341ff5ba9d7adbc` | 9167 | no porcelain entry (identical to HEAD) |
| `wtd/src/pass_manager/mod.rs` | yes (clean) | `0d1edef58995e636ceb69de4b719f3994e2e8e2c` | 8911 | no porcelain entry (identical to HEAD) |
| `wtd/src/ownership_gate.rs` | **NO — untracked (`??`)** | — (absent from HEAD) | — | SHA-256 `899AAB2F5A2DBFDF9E75DA9E0650AF3874DBDD17CCD88F6EA7DB95FCE2FA9BDD` |

### §3.3 `lib.rs` module-declaration delta (OBSERVED)

`lib.rs` is the `shahin` crate root (`Cargo.toml` `HEAD:wtd/Cargo.toml:43-45`: `[lib] name = "shahin"`,
`path = "src/lib.rs"`).

- HEAD `lib.rs` (blob `bd0b3445…`, 3505 lines): occurrences of `ownership_gate` = **0**;
  `detector_nll` = 0; `type_resolution_pilot` = 0.
- WORKTREE `lib.rs`: `:161: pub mod ownership_gate; // Ownership Gate System`; `detector_nll` = 1.

---

## §4 Evidence matrix

### §4.1 Authority & driver — does the production driver invoke the Gate?

| # | Claim | File · line · version | Class | Status |
|---|---|---|---|---|
| C1 | Production driver never references the Gate or `OwnershipForward` | `main.rs` HEAD (969 lines) — 0 matches for `ownership_gate`/`OwnershipForward`/`GateReport`; WORKTREE (2508 lines) — 0 matches | OBSERVED | VERIFIED (negative) |
| C2 | Gate pass is absent from default registration | `pass_manager/manager.rs:223-236` (HEAD **and** WORKTREE identical): registers canonicalize, validation, constant-fold, dce, copy-propagation, mir-to-ir, gvn, licm + validation/canonicalize/optimize/full pipelines — no ownership pass | OBSERVED | VERIFIED |
| C3 | The Gate output channel is unread by the driver | `pass_manager/context.rs`: HEAD has **no** `ownership_gate_report`; WORKTREE adds the field (`:33-36`) + `use crate::ownership_gate::GateReport` — but no driver reads it | OBSERVED | VERIFIED |
| C4 | `OwnershipPass` runs **advisory** and never gates exit | `main.rs` HEAD `:691 OwnershipPass::new()`, `:706 run`, `:707 if ownership.valid()` (prints only); WORKTREE `:1403 run`, `:1405 valid` | OBSERVED | VERIFIED |
| C5 | Process exit is decided by (i) `session.diagnostics.has_errors()` and (ii) `mir_errors` (lowering), not by the Gate | HEAD `:577 → :581 exit(1)`; HEAD `:745 → :751 exit(1)`; WORKTREE `:1157 → :1165`, `:1489`, `:2001 → :2011`, `:2117 → :2129` | OBSERVED | VERIFIED |
| C6 | `git log -S ownership_gate -- wtd/src/main.rs` = 0 commits | repository history | OBSERVED | VERIFIED (negative) |

**Driver flow at HEAD (OBSERVED):** parse/analyze → `session.diagnostics.has_errors()?` `:577` →
Ownership phase (advisory, `:688-711`) → arena MIR lowering; `mir_errors` non-empty ⇒ `exit(1)`
`:745-751` → `PassManager::new()` + `register_default_pipelines()` `:800-801` → canonicalize /
mir-validate / const-fold / dce / copy-prop / gvn / licm, with validation exits.

**Driver flow at WORKTREE (OBSERVED):** `use_arena` `:783`; shared diagnostics gate `:1157`; if
`use_arena` `:1281` → OwnershipPass advisory `:1403-1405` → arena MIR errors fatal `:1489` → arena
`PassManager` `:1639-1641`; arena diagnostics gate `:2001`; legacy-path diagnostics gate `:2117-2129`
and legacy `PassManager` `:2151-2153`. **Neither branch constructs or consults the Gate.**

### §4.2 Move facts & MIR carrier

| # | Claim | File · line · version | Class | Status |
|---|---|---|---|---|
| M1 | Move-fact producer is **committed at HEAD** | `semantic_arena.rs` HEAD `:379 pub struct MoveFact`, `:3481 record_move_fact`, `:3501 move_fact_for_node`, `:3770 maybe_record_move_fact`, `:3804 collect_move_facts_at`, `:3870 materialize_move_facts` | OBSERVED | VERIFIED |
| M2 | Producer call chain | `semantic_arena.rs:1273 self.materialize_move_facts(arena, root)` → `collect_move_facts_at` `:3804` → `maybe_record_move_fact` `:3770` → `record_move_fact` `:3481` (same line numbers HEAD/WORKTREE; content-identical) | OBSERVED | VERIFIED |
| M3 | Producer records only for non-Copy classes | `maybe_record_move_fact` `:3793 match self.type_prop_map.classify(tid.0)`, `:3794 PropertyClass::Copy => return`, `:3795 PropertyClass::Move \| Unresolved => {}`; tags `MoveTransferClass::{Bind,Assign,StructField,Return}` `:3815/:3832/:3843/:3854` | OBSERVED | VERIFIED |
| M4 | MIR carrier `arena_to_mir::consuming_transfer` exists **only in WORKTREE** | WORKTREE def `:1018`, `move_fact_for_node` call `:1042`, callers `:4188,:4236,:4558,:5239,:6653,:6763` | OBSERVED | VERIFIED |
| M5 | Carrier is **absent at HEAD** | `arena_to_mir.rs` HEAD (7272 lines): 0 matches for `consuming_transfer`, `move_fact_for_node`, `MoveTransferClass`, `materialize_move_facts`; `git log -S consuming_transfer` = 0 commits | OBSERVED | VERIFIED (negative) |
| M6 | Consequence at HEAD | producer emits facts but has **no consumer** ⇒ the UAM evidence surface is `Unavailable` on the committed path | INFERRED | consistent with producer contract `:26` |

### §4.3 Freeze & closure records (see §7 for reconciliation)

| # | Claim | Exact source | Class | Status |
|---|---|---|---|---|
| F1 | `FREEZE_R0` self-status = candidate/not ratified | `decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md:4` "R0 FREEZE CANDIDATE — not ratified" | OBSERVED | — |
| F2 | `FREEZE_R0` self-status = ACTIVE | same file `:50` "\| R0 Contract Freeze \| ACTIVE (this document) \|" | OBSERVED | CONTRADICTED (with F1) |
| F3 | Freeze disclaims certifying the implementation | same file `:8` "does NOT certify the current implementation"; `:210` "NO production detector exists anywhere" | OBSERVED | VERIFIED |
| F4 | OGA-UAM says freeze status "pending" | `decisions/OWNERSHIP_GATE_UAM_CONTRACT_R0.md:4` "…pending R0 FREEZE (no Execution Gate opened)" | OBSERVED | — |
| F5 | OGA-UAM calls the freeze FROZEN | same file `:7` "`OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` (**FROZEN**)" | OBSERVED | CONTRADICTED (with F1) |
| F6 | Producer carrier contract is design-only | `decisions/OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md:4` DESIGN-ONLY / "NOT an implementation authorization"; `:13` frozen producers; `:26` OGA-UAM Unavailable until BOTH carrier AND detector verification | OBSERVED | VERIFIED |
| F7 | Progress review claims Gate "closed/verified/frozen" | `ARCHITECTURE_PROGRESS_REVIEW_R0.md:78` "Ownership Gate (M6) \| closed / verified / frozen \| … e2e halt battery green" | OBSERVED | CONTRADICTED (no wiring; C1–C6) |
| F8 | Progress review one-MIR citation | `ARCHITECTURE_PROGRESS_REVIEW_R0.md:76` "one-MIR identity asserted `main.rs:866-870`" | OBSERVED | STALE |
| F9 | S6 label conflict | `AO-SH-OWNSEC-S6-CLOSURE-REVIEW-02.md:52` "SCOPE 6 NOT CLOSED — REJECTION PATH UNPROVEN" vs `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md:231` "…previously reported as `SCOPE 6 CLOSED — VERIFIED` stands" vs `SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md:226` "Scope 6 is **CLOSED — RECONCILED**" | OBSERVED | PRESERVED CONFLICT (see §7.2) |

---

## §5 Authority & driver — determination (§4.1)

- **DECLARED:** the Gate is the intended sole production verdict authority (`FREEZE_R0 §1`).
- **OBSERVED:** there is **no** production invocation of the Gate in either HEAD or WORKTREE; the
  Gate pass is not registered; the `context.rs` channel field exists in WORKTREE but is unread.
- **OBSERVED:** ownership diagnostics reach the process only through the advisory `OwnershipPass`;
  process success/failure is determined by the MIR/NLL `diagnostics.has_errors()` and by
  `mir_errors`, never by the Gate.
- **INFERRED:** the Gate's normative authority is **declared-only**; it is not an established
  production enforcement mechanism at either version.

---

## §6 Move facts & MIR carrier — determination (§4.2)

- The **producer chain is committed at HEAD** (M1–M3). The **MIR carrier is worktree-only** (M4–M5).
- **Evidence required to authorize the carrier later (NOT granted here):**
  1. a lead-issued **producer-scope authorization** consistent with
     `OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md`, which explicitly lifts the
     `arena_to_mir`/`semantic_arena` frozen-producer status for that purpose only;
  2. the carrier must be **committed** (not worktree-only) and its caller/callee chain fixed by
     evidence at a named commit;
  3. carrier verification §12 **AND** detector verification (`AC-UAM-1..7`) must both succeed
     (`…PRODUCER_CONTRACT_R0.md:26`); either alone is insufficient;
  4. the S6 MIR-carrier reliance must be evidence-closed without reopening S6 (§7.2);
  5. a named production consumer must actually read `ctx.ownership_gate_report.verdict`.

  Until then, OGA-UAM remains `Unavailable` on the committed path, and any Gate decision would be a
  decline (`Halt`), not a rejection.

---

## §7 Freeze & closure-record conflict

### §7.1 Freeze status inventory (OBSERVED)

`OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` states two incompatible self-statuses: `:4` "R0 FREEZE
CANDIDATE — not ratified" and `:50` "ACTIVE (this document)". Downstream files inherit the
ambiguity: `OWNERSHIP_GATE_UAM_CONTRACT_R0.md:4` treats the freeze as "pending", while `:7` (and the
producer contract `:8`) cite it as "(**FROZEN**)". The freeze's own `:8` disclaims certifying the
implementation, and `:210` states no production detector exists. **These are declarative conflicts,
not a change in the governing rule.** Per S1-B (read-only recommendation, pending ratification),
`FREEZE_R0` is to remain **CANDIDATE**; this document merely records the conflict and does not
ratify anything.

### §7.2 S6 record conflict — distinct meanings, preserved

- **`CLOSED — RECONCILED`** (and the earlier `CLOSED — VERIFIED`) concerns the **projection-guard
  closure / provenance**: `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md:231` explains the guard
  predates the fatal gate and that the pass→fail transition is a non-guard backend/codegen effect —
  so the **guard's correctness/closure stands** and the provenance contradiction is resolved.
- **`NOT CLOSED — REJECTION PATH UNPROVEN`** (`AO-SH-OWNSEC-S6-CLOSURE-REVIEW-02.md:52`) concerns a
  **different object**: whether the **Gate produces a production rejection** (a driver-visible HARD
  REJECT). That path is unproven because the Gate is unwired (C1–C6) and the e2e halt test cannot
  pass.
- **These are non-conflicting in meaning** (guard provenance ≠ rejection path) but **conflicting in
  label**. This document **preserves both labels**, adds no new closure verdict, and does not reopen
  S6 or Scope 2. Resolution belongs to the S6 owner.

---

## §8 Stale-citation correction table

| Citation | Prior status implied | Correction | Basis |
|---|---|---|---|
| `FREEZE_R0` "CURRENTLY IMPLEMENTED" sites (`main.rs:830/845/846-847/853-855/864`) | implemented | **STALE** — the module advanced past the freeze's as-built column; there is no Gate registration or invocation at either version | C1–C3, C6 |
| `ARCHITECTURE_PROGRESS_REVIEW_R0.md:78` "Gate … closed / verified / frozen … e2e halt battery green" | verified/frozen | **CONTRADICTED** — no wiring; the halt battery cannot pass because the driver emits no HARD REJECT (C1–C6) | §4.1 |
| `ARCHITECTURE_PROGRESS_REVIEW_R0.md:76` "one-MIR identity asserted `main.rs:866-870`" | verified | **STALE** — line references do not correspond in the current WORKTREE `main.rs` | §3.1 |
| `OWNERSHIP_GATE_UAM_CONTRACT_R0.md:7` "(FROZEN)" for `FREEZE_R0` | ratifying | **CONTRADICTED** vs `FREEZE_R0:4` "CANDIDATE — not ratified" | F1/F5 |
| `FREEZE_R0:210` "NO production detector exists anywhere" | — | **VERIFIED** — consistent with observed advisory-only `OwnershipPass` | C4 |
| Producer contract `:26` "OGA-UAM Unavailable until BOTH carrier AND detector verification" | — | **VERIFIED** — carrier absent at HEAD, detector advisory | M5, C4 |
| Producer contract `:4` DESIGN-ONLY | — | **VERIFIED** | F6 |
| S6 `REVIEW-02:52` vs `RECONCILIATION-01:231` | contradictory labels | **PRESERVED CONFLICT** — distinct meanings (§7.2) | F9 |
| Any claim that the Gate rejects in production today | enforced | **UNAVAILABLE** — no rejpath evidence; Gate unwired | C1–C6 |

---

## §9 HEAD self-consistency finding (OBSERVED, with INFERRED consequence)

**OBSERVED:** HEAD `semantic_arena.rs` (blob `210984a8…`) references
`crate::ownership_gate::MoveTransferClass` at `:382, :3483, :3773, :3815, :3832, :3843, :3854`, and
`crate::type_properties::{PropertyClass}` with `type_prop_map.classify(..)` at `:3793-3795`.

**OBSERVED:** at HEAD there is **no** `ownership_gate` module — `git ls-tree -r HEAD` lists no path
matching `ownership_gate`, HEAD `lib.rs` occurrence count of `ownership_gate` = 0, and
`git log -S ownership_gate -- wtd/src/lib.rs` = 0 commits. `MoveTransferClass` is defined **only** in
the untracked WORKTREE `ownership_gate.rs:284`.

**OBSERVED:** at HEAD `PropertyClass` appears **nowhere** except `semantic_arena.rs`; HEAD
`type_properties.rs` (blob `8e78c82e…`, 3896 B) has 0 matches for `PropertyClass` and `fn classify`.
WORKTREE `type_properties.rs` defines `:73 pub enum PropertyClass` and `:134 pub fn classify`.

**INFERRED:** taken **at HEAD alone**, the `shahin` crate root cannot resolve
`crate::ownership_gate` (module file absent and undeclared) nor
`crate::type_properties::PropertyClass` (absent) ⇒ the committed tree is **not self-consistent** /
would not compile as committed. The missing pieces are supplied only by uncommitted WORKTREE state:
untracked `ownership_gate.rs` and dirty `type_properties.rs`/`lib.rs`.

**Implication for evidence quality:** any "verified / frozen / tests green" claim that depends on
these symbols is **worktree-contingent** and not reproducible from HEAD in isolation. This refines
(does not overturn) the S1-A epistemic caveat.

---

## §10 Unresolved questions and decision owners

| # | Question | Missing evidence | Owner |
|---|---|---|---|
| Q1 | Is HEAD expected to be buildable, or is a worktree-complete build the intended state? | a documented statement of intended build state | Architectural Lead |
| Q2 | Ratify the `FREEZE_R0` status (candidate vs active) and fix `:4` vs `:50` | lead ruling; correction addendum | Architectural Lead |
| Q3 | Which document is authoritative for down-stream "FROZEN" citations (`OGA-UAM:7`, producer `:8`)? | lead ruling | Architectural Lead |
| Q4 | Resolve the S6 label conflict (`NOT CLOSED` vs `CLOSED — RECONCILED`) | S6-owner reconciliation note | S6 owner |
| Q5 | Is a production consumer for `ctx.ownership_gate_report.verdict` authorized? | producer-scope + consumer authorization | Architectural Lead |
| Q6 | Commit the MIR carrier, or keep it worktree-only pending §12? | carrier-verification evidence at a named commit | Architectural Lead |
| Q7 | Correct `ARCHITECTURE_PROGRESS_REVIEW_R0.md:76,:78` | documentation correction pass | Architectural Lead |

---

## §11 Explicit exclusions

- No source, test, fixture, spec, frozen contract, or existing document was modified.
- No Gate wiring, no production consumer, no carrier authorization, no `FREEZE_R0` ratification.
- No build, no test, no probe, no executable run.
- No Git mutation of any kind; no GitHub write; S6 and Scope 2 not reopened.
- No new track, no Scope 2 implementation, no Scope 9.

---

## §12 Final state

```
S1-C: EVIDENCE REVALIDATED — READ-ONLY
SOURCE IDENTITY: HEAD vs WORKTREE SEPARATED (main.rs, arena_to_mir.rs, semantic_arena.rs)
AUTHORITY: Gate = DECLARED-ONLY, NOT EFFECTIVE; OwnershipPass = ADVISORY; NO PRODUCTION WIRING
CARRIER: producer committed at HEAD; consuming_transfer WORKTREE-ONLY (absent at HEAD)
HEAD SELF-CONSISTENCY: NOT SELF-CONSISTENT (undeclared crate::ownership_gate; absent PropertyClass)
FREEZE_R0: CANDIDATE (conflict preserved, not ratified)
S6 LABEL CONFLICT: PRESERVED WITH DISTINCT MEANINGS (no new closure verdict)
EXISTING ARTIFACTS: UNMODIFIED
GIT/GITHUB WRITES: NONE
STOP
```
