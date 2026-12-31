# SH-OWNSEC — SCOPE 1 AUTHORITY & STATUS DECISION (S1-B)

Date: 2026-10-11
Phase: **S1-B — Read-only Authority & Status Decision**
Mode: **READ-ONLY / DOCUMENTATION ONLY**
Requester: Architectural lead (per the S1-A ruling)
Basis: `A:\wtd` worktree @ `milestone/i9.3` @ `7642a685245effb5ac69594dc9ac4ac165b52bfe`; S1-A reconciliation addendum SHA256 `EA417277BF4F866C846D884C07FFA211BB822DC2929D9868F081D4A3C0A2AB9E`.
Status: **DECISION-READY — recommendations recorded; formal ratification reserved to the lead (freeze §12).**

Exclusions in force: **no Gate wiring; no source/test/fixture/spec/frozen-contract/existing-contract change; no build/test/probe/executable run; no staging/commit/reset/stash/branch/remote/GitHub write.** All dirty/untracked work, stashes, refs, and worktrees are preserved. This document is advisory: it does **not** ratify itself, and it selects no implementation mechanism.

---

## 0. Mandate and method

The lead's S1-A ruling asked this phase to settle, by reading and documentation only, the two decisions that block progress:

1. **D-1** — Is `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md` formally adopted as the authority reference, or does it remain a **candidate** until its contradictions are addressed?
2. **D-2** — What is the **production authority boundary** between the Ownership Gate, `OwnershipPass`, and the Legacy path?

Plus two supporting determinations: (a) re-verify the old freeze citations, and (b) determine whether granting a production scope to add move carriers is a **precondition** — without granting or implementing it.

Method: static reads of the current source, the freeze and its downstream contract family, and the retained S6/Scope-2 records. No execution. Where a fact is a static inference rather than executed behavior, it is marked **inferred**. Per the freeze's own governance (`:14-64` three-layer rule; `:299-301` §12), a document's status is not inferred from downstream citations: it requires an explicit ratification act.

---

## 1. The two blocking decisions at a glance

| ID | Question | Recommended answer | Nature |
|---|---|---|---|
| D-1 | Adopt `FREEZE_R0` as the authority reference, or leave it a candidate? | **Leave it a CANDIDATE.** Its *normative rule* is already the operative reference the downstream family relies on; its *evidence/as-built layer* is stale and must be re-verified before the document can be promoted to RATIFIED. | Contract / authority (lead) |
| D-2 | Production authority boundary — Gate vs `OwnershipPass` vs Legacy? | **The Gate is the *declared* authority but NOT the effective production authority today.** `OwnershipPass` is oracle/advisory (must not be relabeled); the Legacy fatal gate is scoped to MIR/NLL diagnostics. No wiring. | Contract / architecture (lead) |

Neither recommendation authorizes implementation.

---

## 2. Decision D-1 — `FREEZE_R0` adoption status

### 2.1 Evidence

**The document does not ratify itself.**
- `decisions/OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md:4` — `Status: **R0 FREEZE CANDIDATE — not ratified**`.
- same, `:50` — ledger row `R0 Contract Freeze | ACTIVE (this document)`.
- same, `:301` (§12) — `After ratification, Team 1 reviews this document against the code (read-only) before any implementation contract is drafted.`

**Downstream documents assert "FROZEN" without a ratification record.**
- `decisions/OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md:6` — `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md (**FROZEN**, accepted 2026-09-20)`.
- `decisions/OWNERSHIP_GATE_UAM_CONTRACT_R0.md:7` — lists `FREEZE_R0 (**FROZEN**)`, **while its own header `:4` says** `… pending R0 FREEZE (no Execution Gate opened)`.
- `decisions/OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md:6`, `decisions/OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md:8`, `decisions/OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md:6` — each lists `FREEZE_R0` as a **FROZEN** basis.
- `docs/compiler/ARCHITECTURE_PROGRESS_REVIEW_R0.md:78` — `Ownership Gate (M6) | **closed / verified / frozen** | … 88/88 gate, e2e halt battery green`.

**The evidence layer of the document does not reproduce (S1-A F-02…F-16).** The as-built column (`CURRENTLY IMPLEMENTED`) cites `main.rs:830/845/846-847/853-855/864` and `ownership_gate.rs:230/311/225-229/361-371/382-385`, none of which host the claims in the current tree (see §4). In particular:
- `ARCHITECTURE_PROGRESS_REVIEW_R0.md:78`'s "e2e halt battery green" is **contradicted** by `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md` (the `ownership_gate_e2e_halt` battery is `1 passed / 3 failed`; "the gate never rejected").

### 2.2 Options

- **Option A — Adopt now, as written.** Rejected: it would ratify a document whose as-built column and "verified" claims do not reproduce against the current source, and whose §12 review handoff is not evidenced as executed.
- **Option B — Keep it a CANDIDATE; perform the §12 re-verification; then ratify (with corrections).** Recommended.
- **Option C — Declare it superseded by the individually-frozen obligation-contract family** (UAM / BORROW / NLL / DROP / DBLFREE, several of which carry explicit lead `APPROVED / RATIFIED / FROZEN` labels). Rejected as a *primary* disposition: it would drop the unifying **Gate-Centric Authority** rule (`FREEZE_R0.md:12-39`) that Scope 2 §11.3 (`SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md:369-371`) relies on to name the Gate as verdict authority.

### 2.3 Recommendation (D-1)

**Leave `FREEZE_R0` a CANDIDATE (Option B), with an explicit split of the document into two layers:**

- **Normative layer — the operative reference.** The *rule* — Gate-Centric Authority (`:12-39`), the single-MIR/one-authority envelope (`:100-105`), tri-state semantics (`:107-115`, `:179-184`), the obligation set and availability rule (`:149-160`), and the enforcement/halt rule (`:135-140`) — is **already the basis the downstream frozen family and Scope 2 §11.3 rely on**. Record it as the **operative contract rule** so downstream work is not destabilized.
- **Evidence layer — withheld pending re-verification.** The `CURRENTLY IMPLEMENTED` / `CURRENTLY VERIFIED` statements, the §5 table (`:207-214`), the §9 "proven at production path" claims (`:258-264`), and every file:line citation are **stale** (§4). They must not be relied upon until the §12 read-only re-verification closes and a correction addendum is accepted.
- **Document status — CANDIDATE until** (i) re-verification closes and (ii) the lead signs a ratification.

This directly answers the lead's either/or: **it remains a candidate** — not because its rule is unusable, but because its *record* is not yet clean enough to promote.

**Decision wording (D-1):**
> `FREEZE_R0` is **not formally adopted** as the authority reference. It remains a **CANDIDATE**. Its **normative Gate-Centric Authority rule is the operative reference** for existing downstream work; its **as-built/evidence layer is withheld** pending the §12 read-only re-verification and an accepted correction addendum. Promotion to RATIFIED requires that re-verification plus an explicit lead ratification.

---

## 3. Decision D-2 — production authority boundary

### 3.1 Evidence (from S1-A §3.4; re-confirmed)

- **Gate (`OwnershipForward`) — declared sole authority, no production consumer.**
  `src/ownership_gate.rs:546` (`OwnershipForward`), `:3279` (`impl Pass`), `:3281` (`name() == "ownership-gate"`), `:3292` (writes `ctx.ownership_gate_report`). **Not registered** — `src/pass_manager/manager.rs:223-237` and `src/pass_manager/mod.rs:239-251` omit it; **never invoked** in `src/main.rs` (0 hits). `ctx.ownership_gate_report` is read only at `ownership_gate.rs:3445` (test helper `run_gate_pass`). `pipeline_decision`/`PipelineAction` occur only in `ownership_gate.rs` (`:988-1013`; tests `:4017`, `:5108`).
- **`OwnershipPass` — the only ownership analysis actually run; advisory only.**
  `src/main.rs:1373` (`OwnershipPass::new()`), `:1377/:1387/:1403` (feed + run), `:1405-1419` (prints `ownership.valid()`), **no halt**. This is the class the freeze declares `ORACLE / DIFFERENTIAL ONLY` (`FREEZE_R0.md:39`, `:119`).
- **Legacy fatal gate — scoped to MIR/NLL diagnostics, not ownership verdicts.**
  `src/main.rs:2117-2133` — `if session.diagnostics.has_errors() { … if !use_force { std::process::exit(1) } }`. This is the **legacy** `mir_errors`/NLL diagnostic gate; it is **not** the Ownership Gate and does not evaluate ownership obligations.
- **The tri-state channel is binary at the transport level.** `src/pass_manager/result.rs:59-60` — `pub struct PassResult { pub success: bool, … }`. The Gate's tri-state is therefore carried out-of-band (`ownership_gate_report: Option<GateReport>`, `src/pass_manager/context.rs:33-36`), consistent with `FREEZE_R0.md:184`.

### 3.2 Options

- **Option A — Effective authority = Gate.** Requires wiring (register + consume), i.e., **implementation** — not authorized in S1-B.
- **Option B — Record the boundary as observed.** No effective production ownership-verdict authority exists today; the Gate is declared-only; `OwnershipPass` is advisory; the Legacy fatal gate is MIR/NLL-diagnostics-only. Defer wiring.
- **Option C — Relabel `OwnershipPass` as the authority.** **Forbidden** by the freeze (`:39`, `:119`, `:271` "No relabeling … as Gate authority").

### 3.3 Recommendation (D-2)

**Adopt Option B — record the boundary and defer.**

- The **Gate is the *declared* sole verdict authority but is NOT the effective production authority on the current path** (it has no registered pass and no verdict consumer).
- **`OwnershipPass` remains ORACLE / DIFFERENTIAL ONLY and advisory**; it must **not** be relabeled as authority (freeze `:39`/`:271`).
- **The Legacy fatal gate is scoped to MIR/NLL diagnostics only**; it is not an ownership-obligation verdict.
- **No wiring, no relabeling, no code change** in this phase. Promotion of the Gate to *effective* authority requires a **separate, explicit implementation authorization** and is contingent on D-1 and on the §4 correction schedule.

**Decision wording (D-2):**
> The Ownership Gate is the **declared** sole production verdict authority but is **not effective** on the current shipping path (no registered pass; no verdict consumer). `OwnershipPass` is **oracle/advisory only** and is **not** relabeled. The Legacy fatal gate is scoped to **MIR/NLL diagnostics**. No wiring is authorized; the boundary is recorded as-is.

---

## 4. Re-verification of old freeze citations (correction schedule)

Read-only re-check of the freeze's file:line claims against the current tree. **Disposition**: every row is a *proposed additive correction* to the freeze's evidence layer; **nothing is edited** in this phase.

| Freeze citation | Claim | Current status | Evidence in current tree | Disposition |
|---|---|---|---|---|
| `:74` | Gate "registered and run first (`main.rs:830,845`)" | **Absent** | No gate symbols in `main.rs`; `manager.rs:223-237`, `mod.rs:239-251` omit it | Withdraw / re-verify |
| `:74`, `:145` | "Reject fatal in driver (`main.rs:853-855`)" | **Absent**; nearest is Legacy gate | `main.rs:2117-2133` (legacy `mir_errors`, not the Gate) | Withdraw / re-verify |
| `:74`, `:120`, `:127`, `:190` | verdict term `oracle_valid && oga_07_count == 0` (`:311`) | **Symbol absent** | `overall_verdict` `ownership_gate.rs:966-980` has no oracle term; `oracle_consulted:false` is a report stamp `:440` | **AC-1 satisfied at module level**; correct the citation |
| `:115`, `:182`, `:214` | Unavailable → `PassResult{success:true,warnings}` (`:361-371`), prints ACCEPT (`main.rs:846-847`) | **Contradicted** | `GateVerdict::Unavailable → success:false` + "NO VERDICT (OGA-SUSPEND)" `ownership_gate.rs:3305-3317` | **AC-3 satisfied at module level**; correct the citation |
| `:126`,`:128` | fence sites 1/3: `oracle_valid` `:230`; replay `:225-229` | **Absent** | no `oracle_valid`; no `set_type_props`/`set_node_type_ids`/`set_spans`/replay in the gate module | Sites evidently closed; correct the citation |
| `:130` | fence site 5: `requires()` replay claim `:382-385` | **Absent** | `requires()` `ownership_gate.rs:3321-3326` = provenance + shipping MIR only | Site 5 closed; correct the citation |
| `:131` | fence site 6: standalone oracle run `main.rs:692-715` | **Mismatch** | `main.rs:692-715` = `--health-dashboard` | Correct the citation |
| `:105` | one-MIR "holds accidentally (`main.rs:743/833/358`)", not asserted | **Stale citations** | no such gate wiring; HEAD `main.rs` = 883 lines, working = 2508 | Withdraw / re-verify |
| `:209` | §5: use-after-move "NOT Gate-owned: oracle-only" | **Contradicted** | Gate declares `OGA-UAM*` + obligation `ownership_gate.rs:90-127` | Correct the §5 row |
| `:260` | §9: provenance chain "fully wired … hard exit" | **Contradicted** | verify lives in the unrun Gate; only driver hard-exit is Legacy `main.rs:2117-2133` | Withdraw / re-verify |
| `:264` | epistemic caveat (untracked; `git log -S OGA-07` = 0) | **Standing** | `ownership_gate.rs` untracked; `git log -S ownership_gate -- wtd/src/main.rs` = 0 | Keep |
| `:144-147` | `--force` at `main.rs:392`; suppression at `:853-855`; skip at `:872-875` | **Stale** | `use_force` `main.rs:785`; suppression sites `:1351/:1539/:1573/:1601/:1675/:1733/:2127/:2195/:2257/:2325` | Correct the citation |

**Cross-document stale citations (same class, from the downstream family):** `DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT.md:38/112/214` ("run `main.rs:844,:865`"; "`run_pass("ownership-gate")` `:865`"; verdict-render `main.rs:899-936`); `DROP_R0_CONTRACT_AND_EVIDENCE_REPORT.md:36`; `BORROW_IMPLEMENTATION_REPORT_R0_CLOSURE_REVIEW.md:97-98`; `ARCHITECTURE_PROGRESS_REVIEW_R0.md:76` ("one-MIR asserted `main.rs:866-870`"). None resolve against HEAD or the working tree. This is the **P-10** correction list referenced by S1-A §5.

*Static inference note:* the "Absent/Contradicted" verdicts above are source-reading facts; the conclusion that the Gate could not reach driver control flow is a static inference (symbol search + registry check), dispositive but not executed.

---

## 5. Move-carrier producer-scope — precondition determination

The lead asked: **is granting a production scope to add move carriers a precondition?** (Determination only; no grant, no implementation.)

### 5.1 Evidence

- **The move-fact *producer* is committed at HEAD.**
  `src/semantic_arena.rs` (`MoveFact` `:379`; `move_facts` `:429`; `move_fact_ids` `:432`; `record_move_fact` `:3481`; `move_fact_for_node` `:3501`; `collect_move_facts_at` `:3804`; `materialize_move_facts` `:3870`; invoked at `:1273`) is **not dirty** and is present in `HEAD:wtd/src/semantic_arena.rs` (`git log -S materialize_move_facts` → `7642a68`). It records facts only at transfer hosts **Bind / Assign / StructField / Return** (`collect_move_facts_at` `:3813-3861`).
- **The MIR *carrier* is uncommitted working-tree content.**
  `src/arena_to_mir.rs` is dirty (` M`); `consuming_transfer` (`:1018-1102`) flips `Copy→Move` **iff** `semantic.move_fact_for_node(source_node)` is `Some` and the place is whole (`:1040-1094`); a projection source pushes a `lower_errors` diagnostic and does **not** flip (`:1072-1078`). It has **0 hits at HEAD** and no commit (`git log -S consuming_transfer` → empty); `git diff --stat` = **+7,434 / −1,060**; working file 13,646 lines vs HEAD 7,272.
- **The carrier's workstream (S6) has conflicting closure labels in its own record.**
  `AO-SH-OWNSEC-S6-CLOSURE-REVIEW-02.md:52` — `SCOPE 6 NOT CLOSED — REJECTION PATH UNPROVEN`; vs `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md:231` — "the Scope 6 projection-guard closure previously reported as `SCOPE 6 CLOSED — VERIFIED` stands"; and `SH-OWNSEC-SCOPE2-BACK-EDGE-OWNERSHIP-CONTRACT-01.md:226` — "Scope 6 is **CLOSED — RECONCILED**".
- **The UAM producer-carrier contract explicitly withheld authorization.**
  `decisions/OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md:4` — `DESIGN-ONLY / READ-ONLY … NOT an implementation authorization`; `:13` — `arena_to_mir.rs` and `semantic_arena.rs` remain **frozen producers**.

### 5.2 Determination

- **Is it a precondition?** **Yes — but only for a Gate-owned `Reject` on use-after-move (hence for Scope 2 enforcement).** It is **not** a precondition for D-1, for D-2, or for wiring the Gate alone.
- **Its subject is narrower than "add move carriers from scratch."** The **facts producer already exists and is committed**. What lacks an **authorized, committed, closure-verified** form is the **MIR carrier** (`consuming_transfer`), which today exists **only** as uncommitted S6 worktree content whose closure record is itself conflicted.
- **Consequence for the shipping path:**
  - At **HEAD (committed)** the producer runs but **has no consumer** → `OGA-UAM` = **Unavailable** (matches S1-A's "no move carriers" reading for the committed state).
  - In the **working tree** the carrier exists, but the **Gate is unwired** → still **no enforcement**.
- **Therefore the precondition resolves to one of:** (i) an explicit **lead producer-scope authorization** consistent with the UAM producer-carrier contract, and/or (ii) **closing or superseding S6's carrier** as a committed, evidence-closed producer. Neither is granted or performed here.

### 5.3 Recommendation (precondition)

Record the precondition as **binding on Scope 2 enforcement only**, with its subject restated as **"authorize/close the MIR carrier"** rather than "add a carrier." Do **not** grant the scope and do **not** touch `arena_to_mir.rs`/`semantic_arena.rs` in S1-B. Note that the S6 closure-label conflict must be resolved by the authority owning S6 before the carrier can be relied upon — without reopening S6.

---

## 6. Authorization boundary (what this document does not do)

- It does **not** ratify `FREEZE_R0`; it recommends keeping it a candidate.
- It does **not** wire, register, or consume the Ownership Gate.
- It does **not** relabel `OwnershipPass`, and does **not** change the Legacy gate.
- It does **not** grant a producer scope, alter `arena_to_mir.rs`/`semantic_arena.rs`, or reopen Scope 6.
- It does **not** edit the freeze, the Gate source, the Scope 1 report, the Scope 2 artifacts, the specifications, the tests, or any other existing file.
- It does **not** authorize Scope 2 implementation, Scope 9, or any unrelated track.

---

## 7. Lead ratification block

The freeze's own §12 (`FREEZE_R0.md:301`) reserves ratification to the lead. Until this block is completed, §2–§5 above are **recommendations**, not adopted decisions.

| Item | Recommended | Lead decision | Date |
|---|---|---|---|
| D-1 (`FREEZE_R0` status) | Keep a **CANDIDATE**; normative rule operative; evidence layer withheld pending §12 re-verification | ☐ accept ☐ amend | ______ |
| D-2 (production boundary) | Gate **declared-only / not effective**; `OwnershipPass` advisory; Legacy = MIR/NLL only; no wiring | ☐ accept ☐ amend | ______ |
| §4 correction schedule | Accept as the P-10 read-only re-verification list | ☐ accept ☐ amend | ______ |
| §5 precondition | Binding on **Scope 2 enforcement only**; subject = "authorize/close the MIR carrier"; no grant now | ☐ accept ☐ amend | ______ |

---

**Terminal state:** `S1-A: REVIEW COMPLETE / S1-B: READ-ONLY AUTHORITY DECISION PREPARED — PENDING LEAD RATIFICATION / SCOPE 2 IMPLEMENTATION: NOT AUTHORIZED / GIT-GITHUB WRITES: NOT AUTHORIZED / STOP`
