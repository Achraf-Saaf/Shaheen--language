# AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01

**Audit ID:** AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01
**Subject:** Define the **smallest sound correction** for the proven `OGA-DROP`
evidence-integrity defect established by
`AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01.md` (Revision 2), as a **design contract
and evidence plan** — not an implementation.
**Authority:** Architecture owner
**Mode:** READ-ONLY CONTRACT + EVIDENCE PLAN
**Repository:** `A:\wtd\wtd` • **Branch:** `milestone/i9.3`
**Baseline HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Reviewer:** Big Pickle (AI auditor)
**Date:** Tue Oct 13 2026
**Upstream:** `AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01.md` (Revision 2, observed
per-obligation matrix); `AO-DROP-B1-REMEDIATION-CONTRACT-01.md` (Options A/B/C,
INV-P/INV-G, P0/P1); `AO-DROP-B1-PRODUCER-WITNESS-02.md` (W1–W5);
`AO-DROP-B1-CARRIER-REACHABILITY-01.md`; `AO-DROP-SCHEDULE-FIX-CONTRACT-01.md`
(format precedent).

> **This document is a proposal for architectural ruling.** It makes **no**
> source, test, specification, gate, build, or codegen change. The only artifact
> it adds to the repository is this file. The implementation scope in §10 is a
> proposal for a **later, separately authorized** track.

---

## 0) Scope, authorization, and evidence discipline

### 0.0 What was done here

Read-only. This review performed file reads and greps of `src/main.rs`,
`src/ast_to_mir.rs`, `src/borrow_check.rs`, `src/drop_elaboration.rs`,
`src/mir_canonicalize.rs`, `src/mir_optimize.rs`, `src/ownership_gate.rs`,
`src/type_properties.rs`, `src/semantic_arena.rs`, `src/mir.rs`, and read-only
`git rev-parse/status/diff`. **No** source/test/spec/gate edit, **no** new flag,
**no** build, **no** LLVM run, **no** staging/commit/reset/stash/cleanup.

### 0.1 Evidence tags

| Tag | Meaning |
|---|---|
| `[SRC]` | **Source-observed** — an exact source location read for this contract. |
| `[EXE-2]` | **Measured** on the working-tree `target/debug/shahin.exe` (SHA-256 `CEE848763DD0B4E4480033ABC10F4DC8AC22BDB40A1ACE274DCB77E8AFE79BF2`, built 2026-10-13), carried from `…GATE-OBLIGATION-EVIDENCE-01.md` §9. |
| `[DED]` | **Deduction** from `[SRC]`+`[EXE-2]`, stated as such. |
| `[PRED]` | **Prediction** — an expected post-fix outcome that is **not** observed and must be measured. |
| `[PROPOSED]` | A design element this contract asks the owner to rule on (never applied here). |
| `[OPEN]` | Unresolved; requires an observation or a ruling. |

### 0.2 Inputs carried (not re-derived here)

- The defect is **proven** and **obligation-observed**: `OGA-DROP` produces
  `Unavailable` for every witness; `OGA-DBLFREE` is a secondary, downstream
  victim for `a2`/`b4`/`p5` only (`[EXE-2]`, upstream §9.2/§9.4). Root-cause
  taxonomy (upstream §9.4): **M-A** stale schedule (snapshot before the second
  `elaborate_drops` and before the PassManager), **M-B** block-index vs block-id
  coordinate confusion, **M-C** misleading `class == None` label.
- `need_drop(Str=7) = Drop`, `need_drop(struct=17) = Drop` (`[SRC]`
  `type_properties.rs:36-44,159-171`; `semantic_arena.rs:1211-1250`). The prior
  `need_drop`-gap hypothesis is refuted and **stays refuted**.

### 0.3 Non-claims and invariants (binding on everything below)

- **Do not weaken** the one-to-one destruction-schedule audit.
- **Do not redefine `Unavailable`** and do not change verdict precedence.
- **Do not infer** that `a2`, `b4`, or `p5` must `Reject` after correction — that
  is unverified (`[OPEN]`, §8).
- **Do not infer** that `t2`, `g1`, or `p3` are ownership-safe merely because
  `OGA-DBLFREE` currently reports `Satisfied` (`[SRC]`+`[DED]`; §8).
- **Do not conflate** evidence-integrity defects with producer-side
  conditional-`Drop` defects.
- Preserve `Satisfied` / `Failed` / `Unavailable` as distinct.
- Runtime Drop Flags remain a separate architectural question; **not** in scope.
- `--arena` carrier, B2 (partial moves), B3 (unwind), B4 (terminator moves)
  remain out of scope.

---

## 1) The defect restated as an evidence-contract failure

### 1.1 What `drop_records` is today `[SRC]`

`MirFunction::drop_records: Vec<MirDropRecord>` (`mir.rs:596-599`), where each
record is `{ place, ty, location: { block, statement }, terminal, fact }`
(`mir.rs:342-358`). The MIR comment calls it "MIR scheduling evidence for
OGA-DROP only; never DBLFREE evidence — guardrail G2" (`mir.rs:596-598`), and the
detector comment repeats it: "`drop_records` are SCHEDULING evidence for OGA-DROP
only" (`ownership_gate.rs:206`). The `fact` field is explicitly reserved for a
future canonical binding (`mir.rs:355-357`).

### 1.2 The central design constraint: **non-vacuity**

Let `E(f,V)` be the multiset of **emitted** destruction sites in function `f` at
the gate's observation stage `V` (each site has a place and a type), and `S(f,V)`
the **schedule** available at `V`. The audit `INV-D-I-3`
(`ownership_gate.rs:2604-2607`) demands a **bijection** between `S` and `E`
respecting place (and type). `[SRC]`

> **Vacuity condition.** If `S(f,V)` is *constructed from* `E(f,V)` — e.g. by
> scanning the same MIR's `Instruction::Drop` instructions — then the bijection
> is the identity and the audit is a **tautology**: it can no longer detect
> (a) a scheduled destruction that failed to be emitted, nor (b) an emitted
> destruction that was never scheduled.

Therefore the contract requires that `S` be derived from a source **independent**
of `E`. Exactly two forms of independence exist in this codebase:

- **I-1 (stage independence).** `S` is committed at an earlier stage `S*` by the
  emitter and **carried** to `V` by an identity the intermediate transformations
  must respect. Independence is temporal + identity: `S` cannot be re-derived at
  `V`.
- **I-2 (authority independence).** `S` is derived from a *different artifact* —
  a canonical destruction-fact table in `SemanticArena`, the way moves are
  anchored to `move_facts` (`semantic_arena.rs:429-454`, `MirMoveRecord.fact`
  `mir.rs:323-326`). This is the strongest and matches the reserved
  `MirDropRecord.fact` (`mir.rs:355-357`), but today **no `drop_facts` table
  exists** (`[SRC]` grep: only `borrow_facts`/`move_facts` are materialised,
  `semantic_arena.rs:417-454,3483-3516`).

### 1.3 The three measured mechanisms `[EXE-2]`/`[SRC]`

| ID | Mechanism | Evidence |
|---|---|---|
| **M-A** | **Stale schedule.** The snapshot is taken at `ast_to_mir.rs:595-616`, *before* the second `elaborate_drops` (`ast_to_mir.rs:638` → `borrow_check.rs:1672`→`:1683`→`:889-890`) and before the whole PassManager (`main.rs:2213-2313`). Nothing refreshes it. The `ast_to_mir.rs:589-594` comment ("the schedule is now final … taken AFTER elaboration so the records describe what the shipping MIR actually executes") is **false**: the second elaborator and the PassManager run after it. | `t2` snapshot = 3 sites at blocks `(0,2),(2,0),(2,1)` vs shipping **1** site at `(0,2)`, with block ids unchanged `[0]→[0]` (`[EXE-2]` §9.3). |
| **M-B** | **Coordinate mismatch.** `collect_emitted_drops` keys emissions by **enumerate index** (`ownership_gate.rs:872-882`), while records key by the **snapshot block id** (`effective_drop_location` → `rec.location`, `:767-776`; `record_map` `:2624-2631`). `OGA-DBLFREE` keys `drops_at` by the snapshot id (`:1416-1420`) but looks up by the **current** block id (`:1471-1504`). `BlockId = usize` (`mir.rs:14`), so the compiler cannot catch the confusion. | `g1`/`p3`: gate-visible `idx2 → id3`; emission reported at "block 2", records at "block 3" (`[EXE-2]` §9.3). |
| **M-C** | **Misleading `class == None` label.** `Some(Unresolved) | None` share one arm whose message says "unregistered dropped type" (`:1539-1552`), conflating a *coordinate miss* (`None`) with a *genuine classifier gap* (`Some(Unresolved)`). `drops_at` also uses `insert` (`:1419`), silently collapsing duplicate records. | `a2`/`b4`/`p5`: `DBLFREE-EVIDENCE` "unregistered dropped type" although `ty=7/17` both classify `Drop` (`[EXE-2]` §9.2). |

### 1.4 The transformations between `S*` and `V` `[SRC]`

The `drop_records` snapshot (`ast_to_mir.rs:595`) precedes:

1. a **second `elaborate_drops`** (`ast_to_mir.rs:638` → `borrow_check.rs:1683/889-890`),
   which may **remove** a `Drop` (`DropStyle::Dead` — "goto target",
   `drop_elaboration.rs:16,746-748`), **wrap** it with flag `Assign`s
   (`Conditional`, `:753-770`), or **expand** it per-field (`Open`, `:771-837`) —
   changing both the drop **multiplicity** and every subsequent **statement
   index**, and prepending entry `Assign`s to block 0 (`insert_drop_flag_inits`,
   `:848-899`);
2. `canonicalize` (`main.rs:2235`; `mir_canonicalize.rs:6`): `remove_empty_blocks`
   + `merge_linear_blocks` append the merged block's instructions to its
   predecessor and **renumber** blocks (`:29-92`, `:99-148`, `:438-464`);
3. `constant-fold`, `dce`, `copy-propagation`, `gvn`, `licm`
   (`main.rs:2265-2305`): `dce` removes **unreachable blocks**
   (`mir_optimize.rs:46`) without renumbering and removes dead `Assign`s
   (`:64-105`) — shifting statement indices. **No PassManager pass ever removes
   or invents a `Drop` in a reachable block**: `dce` keeps `Drop` (`:89-94`,
   `:140-142`), and the other passes only *read* `Drop` to maintain their
   const/copy maps (`mir_canonicalize.rs:180`, `mir_optimize.rs:387,642`).

**Consequence (`[DED]`):** between `S*` and `V`, a destruction site is
(a) **relocated** (merge/renumber/statement shift) or (b) **removed only when its
whole block becomes unreachable**. The drop *set* is otherwise invariant in the
shipping PassManager. This is what makes a stage-carried identity sufficient and
makes the records' stale coordinates the sole cause of the observed gaps.

---

## 2) Authoritative MIR observation point

### 2.1 The pipeline, per function `[SRC]`

| # | Stage | Site | Drop-mutating? |
|---|---|---|---|
| 1 | `insert_automatic_drops` | `ast_to_mir.rs:584` | create |
| 2 | `elaborate_drops` #1 | `ast_to_mir.rs:587` | rewrite |
| 3 | **records snapshot (current)** | `ast_to_mir.rs:595-616` | — |
| 4 | MIR type-check / NLL validate | `ast_to_mir.rs:620-628` | no |
| 5 | **`borrow_check`** → `elaborate_drops` #2 | `ast_to_mir.rs:638` → `borrow_check.rs:1672/1683/889-890` | rewrite |
| 6 | PassManager: canonicalize, validate, constant-fold, dce, copy-prop, gvn, licm, validate | `main.rs:2213-2313` | relocate + unreachable-block removal |
| 7 | **gate `evaluate(&mir_functions)`** | `main.rs:2423` | — |
| 8 | codegen | `main.rs:2466` | — |

### 2.2 The contract `[PROPOSED]`

- **Schedule-commit point `S*` = stage 5 (immediately after the final
  `elaborate_drops`, before the PassManager).** This is the last stage at which a
  destruction site may be **created or intentionally removed**, so it is the only
  stage at which an authoritative *destruction schedule* can be committed. The
  current snapshot at stage 3 is one pass too early (M-A).
- **Validation point `V` = stage 7 (the shipping MIR the gate already reads).**
  `S` must be committed at `S*` and validated against `V`.
- **The records are never re-derived at `V`.** Re-derivation is the vacuity
  condition (§1.2) and is explicitly rejected.

### 2.3 Why not move the gate to `S*` `[SRC]`/`[OPEN]`

- Because the gate exists to validate **what ships** (`main.rs:2423` reads the
  post-PassManager vector), a schedule validated at `S*` would not by itself
  certify `V`; the PassManager would need a separate *preservation lemma*
  (proved + regression-tested) that it never loses/invents a reachable `Drop`.
  §1.4 shows this lemma is currently true, but a lemma is a weaker control than a
  mechanical identity. This variant is recorded in §4.4 (A3) as the **smaller
  fallback**, not the recommendation.

---

## 3) `drop_records`: complete consumer trace `[SRC]`

`grep drop_records` across `src/` finds the following consumers. (The Arena
carrier `arena_to_mir.rs:982` is not the default path; `alias_analysis.rs:*` and
`mir_canonicalize.rs` test fixtures are non-shipping.)

| # | Consumer | Site | Coordinate used | Purpose | Failure mode today |
|---|---|---|---|---|---|
| C1 | `OGA-DROP` emission map | `collect_emitted_drops` `:872-882` → `:2608-2614` | **enumerate index** | build `E` | index ≠ id (M-B) |
| C2 | `OGA-DROP` record map | `:2624-2631` via `effective_drop_location` `:767-776` | **snapshot id** | build `S` | stale id (M-A, ×M-B) |
| C3 | `OGA-DROP` 1:1 audits | `:2632-2665` | compares C1 vs C2 | orphan/missing detection | false gaps |
| C4 | `OGA-DROP` class loop | `:2671-2699` | `rec.ty` | `need_drop` class | `sites_checked` counts *records* not emissions (`:2673`) |
| C5 | `OGA-DROP` double-drop rule | `:2701-2746` | record id vs **index** (`:2732`) | repeated-place detection | mixing id/index |
| C6 | `OGA-DROP` missing-drop exemption | `:2760` | record place | exempt emitted/moved | uses stale records |
| C7 | `OGA-DBLFREE` `drops_at` build | `:1416-1420` | **snapshot id**; `insert` (last-write-wins) | class lookup | stale id; **collapses duplicates** |
| C8 | `OGA-DBLFREE` class lookup | `:1502-1504` | keyed by **current id** | class before `judge_drop` | miss → `None` → M-C |
| C9 | CLI dump | `main.rs:2448-2449` | prints stored coords | observation only | none (additive) |
| C10 | default producer | `ast_to_mir.rs:595-616` (`clear` + rebuild) | `block.id` at stage 3 | the snapshot | M-A |
| C11 | non-default producer | `arena_to_mir.rs:982` | stage-3 equivalent | — | same class of staleness if used |

**Invariance requirement per consumer.** C1–C6 and C7–C8 must all operate against
one **transformation-invariant identity**. Today none of them do; C1 uses an
index, C2/C5/C7/C8 use a stage-3 id, and C3/C5 compare the two directly.

> **Adjacent instance (out of scope, disclosed).** `OGA-07` compares an emitted
> borrow at `Location { block: bidx, statement: sidx }` (enumerate index,
> `:3045-3049`) against `BorrowData.location` built with `block.id` (`:3051`).
> Same index/id pattern; it does **not** reproduce on the witnesses but belongs to
> the same class of defect and is noted for a future evidence-integrity sweep.

---

## 3.5) Where the class actually lives `[SRC]`

For both obligations, the *class* of a destruction site is a property of the
**place being dropped in the shipping MIR**, not of the record. The record's `ty`
was itself derived from `func.locals[place.local()].ty` at stage 3
(`ast_to_mir.rs:599-603`, `unwrap_or_else(number_type)`). At `V` the same lookup
is available directly from `Instruction::Drop(place)` via
`func.locals[place.local()].ty`. Therefore the records are **not needed** to
obtain a class; they are needed only to carry the *independent schedule*. This
observation underpins §7 and one `[PROPOSED]` policy element of §10.

---

## 4) Candidate designs

All candidate designs are evaluated against the **non-vacuity constraint** (§1.2)
and two questions:

1. **Resolution** — does the design correctly *resolve* the measured stale
   divergence `t2` (committed 3 sites vs shipping 1 site)?
2. **Non-vacuity** — does the design still *fire* on an injected "silently lost
   reachable `Drop`" (the decisive test)? A design that answers (1) only by making
   `S := E` fails (2).

### 4.1 Design A — refresh / rebuild records after all schedule- and CFG-mutating passes

Two distinct readings must be separated:

- **A1 — re-**`derive`** the records by scanning the final MIR's `Drop`s.**
  This is exactly the vacuity condition: `S := E`. It would make `t2`'s 3→1
  divergence invisible and would *recreate the very record the audit is meant to
  verify*. **Rejected — voids the 1:1 audit.**
- **A2 — re-anchor a *preserved* schedule into `V`'s coordinates.** This keeps
  `S` independent (committed at `S*`) and only recomputes the coordinates. But
  "re-anchor" presupposes that each schedule entry can be *found again* in `V` —
  i.e. that it has a **transformation-invariant identity**. Without such an
  identity, "re-anchoring" is only possible by re-deriving from `E`, i.e. A1.

> **Conclusion:** A is sound **iff** it carries an identity; and that is Design B.
> A-pure is unsound. There is no "coordinate-only" refresh that preserves the
> audit.

### 4.2 Design B — stable destruction-site identities that survive permitted transformations

Assign every emitted destruction site a stable token (`DropId`) minted by the
emitter and **carried through** every permitted transformation; carry the
committed schedule `S` as `Vec<{ id, place, ty, retired: Option<Reason> }>`. The
audit becomes:

```
bijection( live_tokens(E(f,V)), active_ids(S(f,V)) )  ∧  place/type agree
```

Properties:

- **Non-vacuous.** `S` is committed at `S*` and cannot be re-derived at `V`. A
  `Drop` silently lost by a pass leaves an *active* schedule entry with no live
  token → **missing**; a `Drop` invented by a pass has a live token absent from
  `S` → **orphan**. The decisive injected-silent-loss test (R-7) fires. It also
  *resolves* `t2`: committed at `S*`, its schedule is 1 site, matching shipping.
- **Relocation-invariant.** Renumber/merge/statement-shift do not change tokens,
  so the current false gaps vanish *without* weakening the audit.
- **Duplicate-safe.** Distinct sites get distinct tokens, so duplicate places and
  duplicate coordinates are preserved (fixes C7's `insert`-collapse).
- **Legitimate-removal-aware.** A pass that removes an unreachable block must
  **retire** its entries with reason `Unreachable`; a silent loss (no retirement)
  remains a gap. This is the "do not weaken" guarantee.
- **Honest about scope.** After the fix, `OGA-DROP`'s 1:1 audit is a
  **pipeline-integrity** check (did the PassManager faithfully carry the emitted
  schedule?); **producer correctness** (unguarded `Drop` at a `MaybeInit` join)
  remains `OGA-DBLFREE`'s remit (R3). This matches the gate's own statement of
  scope ("G2: this detector proves drop SCHEDULING integrity only",
  `ownership_gate.rs:2593-2596`). It is **not** a weakening: the schedule remains
  an independent commitment; the audit retains its designed meaning.

Cost: a token on `Instruction::Drop` (or an equivalent per-site side channel that
every Drop-preserving pass maintains). Mechanical but broad (≈30 `Drop` match
sites; the PassManager passes that move blocks must update the side table).

### 4.3 Design C — reconstruct the audit records from the final MIR

- **C-pure (reconstruct by scanning `E`).** Vacuous (§1.2). **Rejected.**
- **C-authority (reconstruct from an independent authority).** Sound: derive the
  destruction obligations from the `SemanticArena` (a **`drop_facts` table**,
  mirroring `move_facts`, using the reserved `MirDropRecord.fact`), then match
  them to `E(f,V)` by fact identity. This is the architecturally-consistent
  target — the same shape as `MirMoveRecord.fact` (`mir.rs:323-326`) and
  `CanonicalMoveTable` (`ownership_gate.rs:313-315`) — but it is a **producer +
  semantic-analysis change** (a new golden authority), i.e. beyond B1
  evidence-integrity. It is the sound form of the owner's "reconstruct on the
  final MIR" intuition: independent **authority**, not a rescan of the same MIR.

### 4.4 Design A3 (fallback) — validate at `S*` + a PassManager preservation lemma

The smallest change on paper: commit `S` at `S*` (stage 5) and run the **drop
obligation** on the `S*` MIR, with an explicit, tested lemma that the PassManager
preserves the reachable destruction multiset (§1.4). It resolves `t2`, and since
it commits an independent `S` it is non-vacuous. But it validates a stage that is
**not** the shipping MIR, so the guarantee "what ships is what was validated"
rests on the lemma rather than on a carried identity: a future PassManager pass
that loses a reachable `Drop` would be caught by the *lemma's tests* only, not
mechanically. Sound only as long as the lemma holds and is regression-guarded.

### 4.5 Comparison

| Design | `S` independent of `E`? | Non-vacuous? | Relocation-invariant? | Duplicate-safe? | MIR/pass change | Verdict |
|---|---|---|---|---|---|---|
| A1 rebuild-by-scan | **No** | **No** | n/a | n/a | tiny | **Rejected** |
| A2 re-anchor preserved schedule | Yes (needs identity) | Yes | Yes | Yes | = B | **= B** |
| **B stable identities** | **Yes** | **Yes** | **Yes** | **Yes** | medium (token) | **Recommended** |
| C-scan reconstruct | **No** | **No** | n/a | no | small | **Rejected** |
| C-authority (`drop_facts`) | Yes | Yes | Yes | Yes | large (semana + MIR + gate) | Durable target, out of B1 |
| A3 stage-local + lemma | Yes | Yes | n/a | partial | small | Fallback (weaker guarantee) |

### 4.6 Recommendation

**Recommend Design B — stable destruction-site identities — implemented on top of
the two mandatory prerequisites in §5, and explicitly reject "rebuild/reconstruct
from the final MIR" (A1/C-scan), which would void the audit.** Rationale:

1. It is the **smallest design that mechanically preserves** the one-to-one
   audit's non-vacuity (I-1), which is the binding invariant.
2. It eliminates M-A, M-B in one move (identity, not coordinates, is the link;
   the commit point moves to `S*`); §7 handles M-C.
3. Its residual scope is honest and matches the gate's declared purpose.

The owner's initially preferred shape — "rebuild/re-anchor the destruction
evidence on the final MIR the gate sees, with one coordinate system" — is
**answered**: the *coordinate-unification half is correct and mandatory*, but the
"rebuild/reconstruct on the final MIR" half is **sound only if the schedule
source is independent** (I-1 carried identity, or I-2 `drop_facts`). Reconstruction
by scanning the final MIR would hide a missing `Drop` and would reproduce the
record the audit must verify, so it must **not** be adopted.

---

## 5) Source-of-truth and lifecycle contract `[PROPOSED]`

### 5.1 Canonical lifecycle of a destruction record

| Phase | Who | What | Invariant |
|---|---|---|---|
| **Create** | emitter (`insert_automatic_drops` / `elaborate_drops`) | mint `DropId`; create site + schedule entry `{id, place, ty}` | a site is created only here; ids are unique per function and monotone |
| **Commit** | stage `S*` (`borrow_check` return, pre-PassManager) | freeze `S = Vec<entry>` | `S` is never re-derived from the MIR afterwards |
| **Transform** | PassManager (stages 6) | relocate (carry token), or remove-with-retirement (`retired=Unreachable`) | no silent loss; no invention |
| **Validate** | gate `evaluate` (stage 7) | build live `E`(token, place, ty) at `V`; compare to `active(S)` | bijection over tokens; place/type agree |
| **Report** | gate / CLI | coordinates resolved from `V` (`id → index`), never from the record | one coordinate system |

### 5.2 Source of truth, stated once

`[PROPOSED]` **The destruction schedule `S` committed at `S*` is the sole source
of truth for *which* destructions must occur. The shipping MIR `E(f,V)` is the
source of truth for *what actually executes*. `drop_records` is a transported
commitment, never an authority re-derived from the MIR.** The `SemanticArena`
remains the authority for `need_drop` class and for any future `drop_facts`
(I-2).

---

## 5.5) Lifecycle contract details `[PROPOSED]`

### 5.5.1 Creation
Only the emitter (stages 1–2, 5) may create a destruction site. Each creation
mints a fresh `DropId`. `MirDropRecord` gains the token (reusing the reserved
`fact` field is an option only if I-2 is adopted; otherwise a dedicated
`DropId`).

### 5.5.2 Commit
At `S*`, freeze `S`. Remove the stage-3 snapshot (`ast_to_mir.rs:595-616`) or
re-point it to `S*`. After `S*`, **no pass may re-derive `S` from the MIR**.

### 5.5.3 Transform
The PassManager passes fall into two behaviours:

- **Relocation** (canonicalize merge/renumber; DCE dead-`Assign` removal): tokens
  are carried unchanged. Nothing to do beyond the token living on the
  instruction (B) or the side entry being reachable from it.
- **Whole-block removal** (constant-fold → dce): the pass that removes a block
  must **retire** that block's destruction entries with reason `Unreachable`.
  Retirements are recorded and reported, never silent.

No PassManager pass may create a destruction site (`[SRC]`: none does).

### 5.5.4 Validate
At `V`, build the **live set** from `E(f,V)` (`{ token, place, ty }`) and compare
against `S`'s active entries. Report the **resolved** coordinate
(`id → index`, computed once at `V`), never the stored coordinate.

### 5.5.5 Report
`guardrail`: coordinates in diagnostics are **derived at `V`**. `sites_checked`
must count **emissions** (`|E|`), matching the `DropClass` loop's intent — today
it counts records (`:2671-2673`), which is why `a2`'s reason says "4 drop
site(s) checked" for a function with one emission.

---

## 6) Matching rules and failure semantics

Let `E = live destruction sites at V` and `S = active committed schedule`
(entry has `id, place, ty`; retired entries excluded but reported).

### 6.1 Cardinality and bijection
- **Rule 1 (bijection).** `|E| == |S|`, and there is a bijection `token ↔ token`.
- **Rule 2 (agreement).** For a matched pair, `E.place == S.place` **and**
  `E.ty == S.ty` (the latter = `func.locals[place.local()].ty` at `V`, or the
  committed `ty`; both must agree). A token match with a place/type mismatch is a
  **distinct** diagnostic (a *replaced* site), not a plain match.

### 6.2 Enumerated cases

| Case | Definition | Diagnostic category | Status (unchanged this track) |
|---|---|---|---|
| **Orphan record** | active `S` entry, no live `E` with that token | `…-MISSING-DESTRUCTION` | `Unavailable` (evidence gap) |
| **Missing record** | live `E`, token absent from `S` | `…-UNSCHEDULED-DESTRUCTION` | `Unavailable` |
| **Duplicate `Drop`s** | two live `E` with the same place | allowed iff distinct tokens; **duplicate token** in `E` = malformed MIR | `…-DUPLICATE-ID` → `Unavailable` |
| **Repeated place** | multiple sites drop the same place (different tokens) | allowed; the double-drop rule (§`ownership_gate.rs:2701-2746`) / R1 handle co-sited repeats | unchanged |
| **Relocation** | token's coordinate differs from its stored coordinate | **not a failure** — recompute coordinate at `V` | `Satisfied` contribution |
| **Type/place mismatch** | token matches but `place`/`ty` disagree | `…-STALE-IDENTITY` | `Unavailable` |
| **Legitimate removal** | entry retired with reason `Unreachable` | reported, not a gap | excluded from Rules 1/2 |
| **Duplicate record coordinates** | two `S` entries same `(block,stmt)` | allowed | (fixes `drops_at` `insert`-collapse, C7) |

### 6.3 Failure semantics (verdict-neutral in this track)
- Every rule above maps to the **existing** `Unavailable` cap; **no verdict
  semantics change** in this track (`[PROPOSED]` only). The change is in
  *coverage/accuracy of diagnostics*, not in `overall_verdict`
  (`ownership_gate.rs:996-1010`).
- **No `Failed` is fabricated** from an evidence gap, and **no `Accept` is
  fabricated** from a missing gap. `Failed` remains reserved for concrete
  counter-evidence (R1/R2/R3).

---

## 7) `class == None`: correct handling and diagnostic taxonomy

### 7.1 The conflation `[SRC]`
`OGA-DBLFREE`'s class lookup is `drops_at.get(&(b, idx)).map(|r| props.need_drop(r.ty.0))`
(`:1504`). It produces **four** distinct situations, but the code collapses them:

| Observed value | Real situation | Meaning |
|---|---|---|
| `None` | **no record matched** the emission at `(b, idx)` | either **stale/coordinate miss** (M-A/M-B plumbing) **or** genuinely unplanned destruction |
| `Some(Unresolved)` | a record matched; its type is **unregistered** | genuine **classifier** gap |
| `Some(NoDrop)` | a record matched; its type is registered non-drop | **classifier↔emitter disagreement** |
| `Some(Drop)` | resolved | judged (R1/R2/R3) |

Today `Some(Unresolved) | None` share the message "drop of place … on an
unregistered dropped type" (`:1539-1552`), so a **coordinate miss** is reported
as a **class fault** (M-C). For `a2`/`b4`/`p5` the dropped types are `Drop`
(`need_drop(7)=need_drop(17)=Drop`), so the message is provably wrong.

### 7.2 Proposed categories `[PROPOSED]` (verdict-neutral)
Introduce distinct diagnostics, all still gaps → `Unavailable`:

| Situation | Proposed code | Message intent |
|---|---|---|
| No record matched the emission | `DBLFREE-EVIDENCE-COVERAGE` | "no scheduled destruction record matched this emitted `Drop` (evidence plumbing / coverage gap)" |
| Record matched, class `Unresolved` | `DBLFREE-EVIDENCE-CLASS-UNRESOLVED` | "dropped type is unregistered — class unresolved" |
| Record matched, class `NoDrop` | `DBLFREE-CLASS-DISAGREE` | "classifier forbids dropping this type" |

This is a **rename + split**, not a verdict change.

### 7.3 `[PROPOSED]` policy element (needs explicit sign-off)
Because the class is derivable from the **shipping** place (§3.5), `OGA-DBLFREE`
can obtain it as `props.need_drop(func.locals[place.local()].ty)` directly from
`E(f,V)`, **removing its dependence on `drop_records` for the class** and making
`DBLFREE-EVIDENCE-COVERAGE` structurally impossible for the class path. This
changes `OGA-DBLFREE`'s *declared evidence policy* (`ownership_gate.rs:2832-2843`)
and therefore requires a ruling; it is **semantically neutral for the class**
(same `ty` source) and cannot weaken R1/R2/R3.

---

## 8) Witness evidence plan (measured vs predicted)

### 8.1 Measured current `[EXE-2]` (carried from upstream §9.2/§9.3)

| W | program | exit | overall | `OGA-DROP` | `OGA-DBLFREE` | `judge_drop` reached | R1/R2/R3 |
|---|---|---|---|---|---|---|---|
| — | `t1_trivial` | 1 | Accept | Satisfied (0) | Satisfied (0) | n/a | no |
| ctl | `t2_str_decl` | 2 | Unavailable | **Unavailable (2)** | Satisfied (1) | yes → Ok | no |
| W1 | `a2` | 2 | Unavailable | **Unavailable (4)** | **Unavailable (1)** | **no** | no |
| W2 | `b4` | 2 | Unavailable | **Unavailable (4)** | **Unavailable (1)** | **no** | no |
| W3 | `g1` | 2 | Unavailable | **Unavailable (6)** | Satisfied (2) | yes → Ok | no |
| W4 | `p3` | 2 | Unavailable | **Unavailable (10)** | Satisfied (2) | yes → Ok | no |
| W5 | `p5` | 2 | Unavailable | **Unavailable (4)** | **Unavailable (1)** | **no** | no |

Measured records vs gate-visible blocks (`[EXE-2]` §9.3): `t2` records
`(0,2),(2,0),(2,1)` for one shipping `Drop(0)` at `(0,2)`; `a2/b4/p5` records at
`(3,1),(6,1),(6,2)`; `g1` `(1,2),(3,3),(5,1),(5,2),(5,5),(5,6)`; `p3`
`(1,2),(3,0),(3,5),(5,1),(5,2),(5,5),(5,6)` (+ per upstream). Gate-visible drop
counts: `t2` 1; `a2/b4/p5` 1; `g1`/`p3` 2. Block sets: `a2/b4/p5`
`[0,1,2,3,4]→[0,1,2]`; `g1/p3` `[0,1,2,3]→[0,1,3]`.

### 8.2 Predicted post-fix under the recommended design (all `[PRED]`)

Basis: commit `S` at `S*` (kills M-A); carry tokens (kills M-B); class from the
shipping place (§7.3, if ruled). Under B, `S` at `S*` equals the emitter's `S*`
emission by construction; the only non-trivial audit is **`S* → V` fidelity**,
which §1.4 shows the shipping passes preserve.

| W | predicted `OGA-DROP` | predicted `OGA-DBLFREE` | predicted overall | confidence / caveat |
|---|---|---|---|---|
| `t1` | Satisfied (0) | Satisfied (0) | **Accept** | high (no drops) |
| `t2` | **Satisfied** | Satisfied (1) | **Accept** `[PRED]` | high — its only measured gap is M-A staleness (3→1); DBLFREE already Ok |
| `a2` | **Satisfied** | **indeterminate** | **∈ {Accept, Reject}** `[PRED]` | **must be measured** — with the class resolved, `judge_drop` *is* reached; whether the merge state triggers R3 is the open question. **Do not pre-commit to Reject.** |
| `b4` | Satisfied | indeterminate | ∈ {Accept, Reject} `[PRED]` | same |
| `g1` | Satisfied | Satisfied (2) | **Accept** `[PRED]` | medium — DBLFREE already Satisfied; `g1` has no other measured gap |
| `p3` | Satisfied | Satisfied (2) | **Accept** `[PRED]` | medium — same |
| `p5` | Satisfied | indeterminate | ∈ {Accept, Reject} `[PRED]` | same as `a2` |

### 8.2.1 Explicit prediction cautions (the order's invariants)

- The `a2`/`b4`/`p5` outcomes are **not** asserted. The evidence fix only makes
  the gate *reach* the real decision; whether that decision is `Failed` (R3) or
  `Satisfied` is the producer question (INV-P / Option A) and is **unverified**.
- `t2`/`g1`/`p3` predicted `Accept` is a prediction from the evidence fix, **not**
  an ownership-safety claim. Their `OGA-DBLFREE = Satisfied` is *carried*, and
  under the fix their `OGA-DROP` is predicted to close; neither substitutes for a
  runtime/`R3` verification.

### 8.3 What the fix does **not** predict
- It does **not** predict the producer defect is repaired (INV-P remains a
  separate track).
- It does **not** predict that any witness is runtime-safe.

---

## 9) Regression / evidence plan

Each case below must be an **additive** gate fixture (drive the gate on a
hand-built `MirFunction` or a source) measuring the **obligation matrix**, not
merely the overall verdict. None are added in this track.

| # | Case | Construction | Property it must pin |
|---|---|---|---|
| R-1 | **Block renumbering, no drop move** | dense 0..n → gaps, no reachable `Drop` moved | `OGA-DROP` `Satisfied` (identity survives renumber); no false gap |
| R-2 | **Unreachable-block removal with a `Drop`** | constant branch → fold → dce removes the arm holding a `Drop` | entry **retired `Unreachable`**, reported, **not** a gap; other drops untouched |
| R-3 | **Dead-`Assign` removal shifting a `Drop`'s statement index** | an `Assign` before the `Drop` becomes dead | `OGA-DROP` `Satisfied` (statement shift is not a relocation failure) |
| R-4 | **Repeated elaboration** | a `Drop` classified `Dead` by a second `elaborate_drops` | the removed site is reflected; no ghost record (this is the `t2` 3→1 shape) |
| R-5 | **Mismatched place/type metadata** | a record whose `ty` disagrees with the shipping local's `ty` | `…-STALE-IDENTITY` → `Unavailable` (no silent match) |
| R-6 | **Duplicate `Drop`s of one place** | two co-located/all-path drops of the same place | distinct tokens preserved; double-drop/R1 still fire |
| R-7 | **Injected silent loss** (the decisive test) | remove a reachable `Drop` **without** retiring its entry | `…-MISSING-DESTRUCTION` → `Unavailable` (proves non-vacuity) |
| R-8 | **Orphan injection** | add a `Drop` with no schedule entry | `…-UNSCHEDULED-DESTRUCTION` → `Unavailable` |
| R-9 | **Duplicate-coordinate records** | two records at the same `(block, stmt)` | multiplicity preserved (fixes C7 `insert`-collapse) |
| R-10 | **DBLFREE class from shipping place** (if §7.3 approved) | record absent but shipping local registered `Drop` | class resolves; no `DBLFREE-EVIDENCE-COVERAGE` |

**Limitations.** (i) R-2 fixes *one* interpretation of legitimate removal
("unreachable"), which the owner must ratify; a pass that removes a reachable
drop **must** remain an error. (ii) The regression plan verifies the **gate**; it
does not verify producer `INV-P`, runtime safety, B2/B3/B4, the `--arena` carrier,
or non-CLI entry points. (iii) The decisive tests R-7/R-8 require the identity
change to exist, so they cannot precede the implementation.

---

## 10) Minimal proposed implementation scope (later, separate track)

> **Not implemented here.** Ordered so that each stage is independently
> defensible; the owner may authorize a subset.

**P0 — single authoritative commit point (fixes M-A; mandatory).**
Move the destruction-schedule commit from stage 3 (`ast_to_mir.rs:595-616`) to
`S*` (after `borrow_check`, stage 5). Re-measure; this alone changes `t2`'s
schedule from 3 sites to 1.

**P1 — one coordinate system (fixes M-B).** Introduce a single
`id_to_idx: block.id → index` resolver at the gate; key **all** maps
(`collect_emitted_drops`, `record_map`, `drops_at`, the double-drop filter) by
**block id**, or resolve once and use indices consistently; make
`collect_emitted_drops` emit `block.id`. (`[SRC]` `:872-882`, `:2601-2665`,
`:2701-2746`, `:1416-1420`.) Cheap; removes the id≠index false gaps.

**P2 — stable identity (Design B).** Add a `DropId` to `Instruction::Drop` (or an
equivalent maintained side channel), mint it in the emitter, commit `S` at `S*`,
carry/retire it through the PassManager passes that move or remove blocks, and
switch the audit to token-bijection + place/type agreement (§6). This is the
substantive correctness fix and the only one that makes the audit non-vacuous
across `S*→V`.

**P3 — diagnostic taxonomy (fixes M-C).** Split `Some(Unresolved) | None`
(`:1539-1552`) into the three categories of §7.2; preserve multiplicity in
`drops_at`; count emissions in `sites_checked`. Verdict-neutral.

**P4 — `[PROPOSED]` policy element (needs sign-off).** Take `OGA-DBLFREE`'s class
from the shipping place (§7.3), removing the record dependency for the class.
Requires a ruling because it edits the DBLFREE evidence policy.

**Explicitly not in scope:** pure rebuild/reconstruct from the final MIR (rejected,
§4.1/§4.3), `drop_facts` (I-2, recommend as a follow-up), runtime Drop Flags,
`--arena`, B2/B3/B4.

**Proposed acceptance criteria for the implementation track** (each measured via
the obligation matrix):
- `t2` `OGA-DROP` is no longer `Unavailable` for a staleness reason; the R-1/R-3/
  R-4 fixtures pass.
- R-7 (injected silent loss) still yields `Unavailable` — i.e. the audit is
  **not** vacuous.
- No fixture that was `Satisfied`/`Failed` before the change flips to the other
  status for a reason unrelated to the defect.
- The `a2`/`b4`/`p5` outcome is **measured and recorded**, not assumed.

---

## 10.5) Traceability: design element → defect

| Defect | Fixed by |
|---|---|
| M-A stale schedule | P0 (commit at `S*`) |
| M-B index/id confusion | P1 (one resolver) |
| M-C misleading `None` label | P3 (taxonomy); optionally P4 |
| Vacuous-audit risk | P2 (identity) + rejected A1/C-scan |
| `drops_at` duplicate collapse | P3 (`insert` → multiplicity) |
| `sites_checked` counts records | P3 (count emissions) |

---

## 11) Unresolved risks and STOP

### 11.1 Unresolved `[OPEN]`
1. **`a2`/`b4`/`p5` post-fix outcome** — whether R3 fires once the evidence
   closes. Unverified by construction; must be measured (this is the producer
   question, not the evidence question).
2. **Whether P2's token should be a new `Instruction::Drop` field or a side
   table.** A field is explicit but broad; a side table needs pass maintenance.
   Interface decision for the implementation track.
3. **Whether the PassManager can ever remove a reachable `Drop`** in a future
   pass — the "retire with reason" rule (§5.5.3) is the guard, but the enumeration
   of Drop-affecting passes must be kept current.
4. **`OGA-DBLFREE` evidence-policy change (P4)** — needs the owner's ruling; it
   edits the declared evidence policy even though it is class-neutral.
5. **Adjacent `OGA-07` index/id pattern** (§3) — disclosed, out of scope.
6. **Canonical `drop_facts` (I-2)** — the durable, codebase-consistent target;
   sizing requires a separate contract.

### 11.2 Remaining uncertainty
- The current evidence is reconstructed from the *working-tree* executable plus
  source; no LLVM run is authorized, so no runtime claim is made.
- B2/B3/B4, `--arena`, and non-CLI entry points remain unapproved.

### 11.3 STOP

**STOP.** This contract proposes the design and the evidence plan only. It
implements nothing. It awaits one architectural ruling:

- **APPROVE IMPLEMENTATION** — if the evidence contract (§5–§10) is sound and its
  verification criteria are measurable;
- **RETURN FOR EVIDENCE** — if a gap remains in the source of truth or the
  matching rules (e.g. the token-vs-side-table mechanism, §11.1-2, or the
  retirement rule, §5.5.3);
- **REJECT DESIGN** — if the correction could let a stale record match a
   *different* `Drop` or could hide a missing `Drop`.

The `main.rs` diagnostic flags already present in the working tree are **unchanged**
and remain the measurement instrument. No Runtime Drop Flags work and no expansion
to B2/B3/B4 begins until a single decision is issued.

---

## 12) Implementation addendum — executor obligation and residuals `[BINDING]`

*Owner ruling: implementation of Design B authorized; the generic hardening
provisionally accepted; closure conditional on a read-only review and its
follow-ups. This section records the obligations and residuals that are now
**binding** on the implemented guard. It changes no verdict semantics.*

### 12.1 Executor obligation (the guard is a shared, mandatory step)

> **Every pass-execution entry point MUST invoke the generic guard around every
> pass: `PassContext::snapshot_drop_sites()` before `pass.run_pass`, and
> `PassContext::retire_whole_block_removals(&before)` after.**

- The guard is defined once, on `PassContext`
  (`src/pass_manager/context.rs`), precisely so it cannot be duplicated and
  diverged.
- Current compliant executors: `PassManager::run_pass_internal`
  (`src/pass_manager/manager.rs`) and `Pipeline::run`
  (`src/pass_manager/pipeline.rs`). This **supersedes** the §11.1-3 concern:
  coverage is now a structural property of the single shared helper, not a
  per-pass enumeration promise.
- Any *new* executor (or new pipeline runner) is in scope for this obligation.
- A pass that removes a block containing a committed destruction site is the
  only legitimate removal category between `S*` and `V`; the guard retires such
  sites with reason `Unreachable`, reported and never silent (§5.5.3).

### 12.2 Residual R-C — the guard certifies *kind*, not *legality* `[BINDING BOUNDARY]`

The guard proves that a site's **identity vanished together with its block**; it
does **not** re-derive reachability to prove that removing the block was
semantically legal. A transform could, in principle, remove a live block and the
guard would retire its site. This is a deliberate authority boundary, not a
correctness claim: legality of each transform remains with that transform's own
obligations. It is bounded by (a) the whole-block precondition, (b) the
fail-closed block-id-reuse behaviour, and (c) the absence of any current
intra-block `Drop` remover.

### 12.3 Residual R-B — abnormal termination is fail-closed `[BINDING PROPERTY]`

The guard runs on the normal return of `pass.run_pass`. If a pass **panics**, the
guard is skipped and the affected record stays `active`, so any later evidence
check reports a gap. The process aborts (compilation does not continue to a
verdict). Therefore a panic can never fabricate an `Accept`. Locked by regression
`panic_in_pass_leaves_lost_drop_active_fail_closed` (`pass_manager/pipeline.rs`).

### 12.4 Residual R-D — identity uniqueness is a committed post-condition `[BINDING PROPERTY]`

`commit_drop_schedule` (`src/mir.rs`) is the sole id source; after **any** commit
it must leave every emitted `Drop` served by exactly one record and the committed
ids contiguous `0..n`, unique. This is asserted as a debug-build post-condition
(`debug_assert!`), so a hypothetical non-conforming re-commit trips in tests/dev
builds. Uniqueness is thus a **checked post-condition plus convention**, not a
type-system guarantee. Regression: `commit_assigns_unique_contiguous_ids`,
`recommit_rebuilds_schedule_consistently` (`src/mir.rs`).

### 12.5 Non-vacuity evidence `[BINDING EVIDENCE]`

- Unit: `rg_generic_whole_block_guard_retires_only_block_removals`
  (`src/ownership_gate.rs`).
- End-to-end (CLI): `tests/cli_drop_loss_injection.rs` compiles a real program,
  injects a silent loss via the test-only hook `inject_drop_loss_for_test`
  (`SHAHIN_INJECT_DROP_LOSS=intra-block|whole-block`, compiled in debug and
  release builds since 2026-12-27 and inert unless that env var is set), and
  requires `Unavailable` +
  `OGA-DROP-RECORD-GAP` + exit 2.

### 12.6 Non-claims preserved

This addendum does **not** change the `Unavailable` cap or the `Accept`/`Failed`
precedence (§6.3). It adds an executor obligation and records the guard's
authority boundary and its residuals. §11.3 STOP is otherwise unaffected.

### 12.7 Root-cause closure — borrow/pointer type conflation `[BINDING FINDING]`

> **SUPERSEDED IN PART (2026-11-01) — the "unique owning handle" ruling below is withdrawn.**
> The binding contract is `spec/04_ownership.md` §3.6 + `SAFE_FFI_CONTRACT.md`
> INV-FFI-12: `Ref` is the non-owning borrow type, and `مؤشر`/`Pointer` is a
> **raw, non-owning address** — Copy, freely aliased, never destroyed by the
> scope sweep, released only by an explicit allocator call. The fix items this
> section established that remain in force: (1) borrows never lower to
> `Pointer`; (2) no automatic free is scheduled for borrow-derived or raw
> pointer values. Only the "owning handle ⇒ `is_drop:true`" characterization
> is obsolete; `type_properties_for_kind(Pointer)` and `nll::needs_drop(Pointer)`
> are both `is_drop:false` today. Evidence and adjudication:
> `docs/compiler/AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` §7 (2026-11-01) and
> `tests/ownership_ffi_pointer.rs`.

The gate's `OGA-DROP-CLASS-DISAGREE` (INV-D-I-7) surfaced a single soundness root
cause in the emitter, not in the gate. Measured with temporary instrumentation
(reverted), the corpus exhibited **three independent drop-need authorities** that
diverged on `Pointer`:

| Authority | `Pointer` verdict | Site |
|---|---|---|
| `ast_to_mir::type_needs_drop` | no-drop | `src/ast_to_mir.rs` |
| `nll::needs_drop` | **drop** (⇒ `@shahin_free`) | `src/nll.rs` |
| `TypePropertyMap::need_drop` (classifier) | `NoDrop` | `src/semantic_arena.rs` |

**Provenance:** borrows (`&T`/`&mut T`, closure captures, method receivers) were
lowered to the owning `ShahinType::Pointer(T)`, so `nll` scheduled a `Drop` for a
**borrow** and `mir_to_ir` emitted `@shahin_free` on memory the borrow does not
own (invalid-free/double-free; latent under `--force`, since the gate otherwise
rejects). All 8 corpus programs carrying the disagreement were of this shape.

**Ruling (owner, architectural):** `مؤشر`/`Pointer` is a **unique owning handle**
(no implicit copy; destroyed exactly once); a borrow is a **distinct non-owning
type** (`Ref`); `null` is not evidence of ownership.

**Fix (implemented, uncommitted):**
1. Borrow lowering now yields `ShahinType::Ref(..)`, never `Pointer`
   (`ast_to_mir::resolve_type_identifier`). `Ref` is already `is_copy:true,
   is_drop:false` in the classifier and `nll` never drops it.
2. Owning `Pointer` is now `is_copy:false, is_move:true, is_drop:true`
   (`semantic_arena::type_properties_for_kind`) and the emitter agrees
   (`ast_to_mir::type_needs_drop(Pointer) => true`), unifying all four authorities.

**Verification (this addendum's standing evidence bar):**
- Full corpus (459 `.sha`): old `252/15/1` → new `253 Accept / 15 Reject / 0
  Unavailable`; **no** `Accept → Reject`; the single verdict change is
  `src/stdlib/*` `Unavailable → Accept`. `drop_gap` went to `0` corpus-wide
  (`OGA-DROP-CLASS-DISAGREE` eliminated); `drop_violation` unchanged (no new
  violations); `OGA-DROP-RECORD-GAP` = 0.
- `cargo test --lib`: `1699 passed; 29 failed` — identical to the pre-change
  baseline (the 29 are pre-existing at `df1efa2`).
- Owning-pointer semantics produced **no** corpus change (no reachable owning
  `Pointer` population yet — `حجز`/`خصص_ذاكرة` is only name-mapped, its result is
  not registered as a typed owning pointer). This is a **residual**: registering
  the allocator's owning-pointer return type, and proving every owning `Pointer`
  is destroyed exactly once, remains open (see §11.1 P4).

Non-claim: this section does not alter the `Unavailable` cap, verdict precedence,
or any gate policy; it records an emitter/type-authority defect, its owner ruling,
and the measured fix.

### 12.8 Root-cause closure — block-scope cleanup placement vs. call continuations `[BINDING FINDING]`

*Owner ruling: adopt into §12. The bar for this section is **evidence, not only
result**. It changes no verdict semantics. It is orthogonal to §12.7 and to the
ownership-record ⇄ MIR-transform location-staleness workstream
(`MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md`, a **separate** contract); the two are
independent paths and this section makes no claim about the latter.*

**The defect.** `ast_to_mir::lower_block_statement` decides where a block's
scope-exit cleanup (`Drop` + `StorageDead` for the locals declared in the block)
is emitted. The pre-fix code placed it on `latest_active_block`, and updated that
on **every** block split:

```rust
if current_block != block_before { latest_active_block = block_before; }
```

**Real termination vs. ordinary continuation.** A statement lowers to a possibly-new
`current_block`. A split has two materially different causes:

1. **Real termination** — the statement does not fall through
   (`Terminator::Return`, `Throw`, `Unreachable`, `Break`, `Continue`,
   `TailCall`). The returned block is an *unreachable* continuation, so the
   block's cleanup belongs on the terminated block (`block_before`).
2. **Ordinary continuation** — the statement falls through into a successor
   (`Terminator::Goto`, `Call`, `SwitchInt`, `DropAndContinue`, `Yield`,
   `InlineAsm`, `CoroutineDrop`). The common case is the continuation of a **call
   terminator**: `current_block` is where the *next* statement executes. The
   cleanup belongs on that continuation, because the block's locals stay live
   until the very *end* of the block — including across inner calls.

The pre-fix code conflated the two and always used `block_before`.

**Why that ended a lifetime early.** With a mid-body call, the pre-fix cleanup
was emitted at the end of the block that terminated with the call, i.e. the
block's `StorageDead`s ran *before* the continuation block in which a later
statement still reads those locals. For `tests/features/test_auto_deref.sha`, the
locals of `main`'s body (`local0` = `ن`, `local2` = `&ن`) were `StorageDead`'d in
the block terminating the *first* expression's call, while a successor block read
the borrow `local2` (pointing at the already-storage-dead `local0`). The NLL
detector correctly reported a storage-lifetime violation.

**Fix.** A new predicate `block_falls_through(mir, block)` classifies the
split; the cleanup follows the continuation unless the block was hard-terminated.
The `is_last` expression-statement branch — previously *exempt* from updating
`latest_active_block` — now participates under the same rule.

**Reproduction, before the fix — measured `[EXE]`:**

```
[GATE-REPORT] verdict=Reject
[GATE-OBL] code=OGA-NLL name=NLL/liveness status=Failed
    reason=1 definite storage-lifetime violation(s): a reference was read after
    the StorageDead end-point of its target — MIR-level counter-evidence
[GATE-DIAG] [OGA-NLL-VIOLATION] storage-lifetime violation: borrow variable 2
    read at MIR block 1 stmt 1 AFTER StorageDead(0) — the borrow crossed its
    target's storage end-point
```

**After the fix — measured `[EXE]`:** `verdict=Accept`, `OGA-NLL status=Satisfied`.

**Generated-MIR counter-evidence `[EXE]`** (`--dump-before canonicalize`, `main`):

- *before*: the block carrying the body's first call ends
  `…, StorageDead(4), StorageDead(3), StorageDead(2), StorageDead(1), StorageDead(0)`,
  while a successor block still reads `local2`;
- *after*: that block carries **no** `StorageDead`; the same `StorageDead(4)…StorageDead(0)`
  run appears in the terminal block of the body.

**Differential attribution `[EXE]`.** Full corpus (459 `.sha`), pre-fix vs
post-fix binaries:

- verdict changes: **exactly one** — `tests/features/test_auto_deref.sha`,
  `Reject → Accept`;
- `reached` unchanged (271); **no** `Accept → Reject`; every one of the 10
  remaining `Reject`s was already `Reject` before this change;
- `cargo test --lib`: `1699 passed; 29 failed; 7 ignored` — identical to the
  pre-fix baseline.

**Non-claim.** This section covers *only* block-scope cleanup placement. It does
**not** address the ownership-record ⇄ MIR-transform location-staleness defect
surfaced by `tests/reproducers/array_borrow.sha` (the separate record-location
synchronization contract); it makes no assertion about that defect or its fix.
