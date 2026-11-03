# AO-B1A-NEXT-OBS-ARCH-REVIEW-01 — architectural review of the observability design/evidence report

**Date:** 2026-10-22.
**Reviewed artifact:** `AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md`
(design/evidence plan, read-only deliverable).
**Review scope:** the four review items set by the owner ruling of 2026-10-22.
**Restrictions honored:** no source changes, no new tests, no trial runs, no
Git. Every finding below was verified against the source tree by read-only
inspection.

**Verdict:** the design is **APPROVED AS EVIDENCE-BASE**, with **two findings
that must be corrected before the plan is used as a recording template** (F-1,
F-2), and one finding recorded as a boundary fact (F-3). None of the findings
invalidates the sample design or the blind-spot analysis; all three are
provenance-class corrections, which is exactly the class this review is for.

---

## Review item 1 — validity audit of the three event sources

### 1a. MOVE — the "move event" is not currently a recordable event

**Finding F-1 (provenance-class correction).**

The design plan (§1.1) cites `null_moved_place` and its nine call sites as an
OBSERVED instrumentation point for Move, and sample S1 says "Move event
(OBSERVED from codegen null of source)". The audit finds:

* `MirMoveRecord` (`src/mir.rs:325-342`) is a *static carrier record*, not an
  execution record. Its own contract says so: "`mir.move_records` is an
  execution record (INV-OWN-A5), never an authority" — meaning *record of the
  execution of the compiler*, not of the compiled program. It is emitted at
  lower time and audited 1:1 by the gate (`ownership_gate.rs:3053-3110`
  analogues; the same identity/place audit exists for drops).
* `null_moved_place` (`src/mir_to_ir.rs:3180-3214`) is codegen-time behavior
  of the *compiler binary*, recorded in the generated IR text. Observing it
  means observing the **artifact**, not the running program. That is a real
  observation of the compiler pipeline, but it is not a runtime Move event.

**Ruling:** Move records from MIR/IR artifacts are legitimate OBSERVED
evidence **of the compilation pipeline**, and must be labeled
`OBSERVED (build-time artifact)` — never as a runtime move execution event. A
true runtime Move observable does not exist today (the nulling is a plain
`store`, not a call — the plan's own §3 limitation). Sample S1's "what the
observer must show" must be reworded accordingly: it can show the compiled
nulling artifact, not an executed Move.

### 1b. DROP — schedule records are valid EXPECTATION-class, with two measured caveats

* `MirDropRecord` (`src/mir.rs:370-397`) is minted at the authoritative
  schedule-commit point S\* (`commit_drop_schedule`, `src/mir.rs:963-1013`;
  called at `src/ast_to_mir.rs:707` after the final `elaborate_drops`, before
  optimization). The identity contract is enforced: unique contiguous `0..n`
  ids, every emitted `Drop` served by exactly one record and vice versa,
  debug-asserted at commit (`mir.rs:999-1012`).
* Removals are explicit: `DropRetireReason::Unreachable`
  (`mir.rs:364-367`), set only by the removing pass via `retire_drops`
  (`mir.rs:1077-1081`) / `retire_whole_block_removals` (`mir.rs:1054-1068`);
  a silent disappearance remains an evidence gap by construction
  (`mir.rs:389-396`). The gate excludes retired sites from the 1:1 bijection
  and reports them (`ownership_gate.rs:3092-3110`).
* **Caveat 1 (measured):** the drop-records dump evidence exists in TWO forms
  with different completeness: `SHAHIN_DUMP_MIR_BEFORE` writes the full MIR
  *before* the pass pipeline (`ast_to_mir.rs:7271-7292`), while
  `--dump-gate-records` prints committed records from the *shipping* MIR
  (`main.rs:2501-2513`). The B1a evidence used the before-optimization dump.
  A future evidence run that cites shipping-MIR drop counts must use
  `--dump-gate-records`, not the before-dump; the two can legitimately differ
  (retirements happen in between). The plan should pin which dump each record
  came from — the `source:` field already exists for this; the sample design
  must say which is used.
* **Caveat 2 (measured):** `--dump-gate-records` prints `place/ty/block/stmt/
  terminal/fact` per record but **not the `retired` field** (`main.rs:2508`).
  A retired site therefore looks identical to an active one in that artifact.
  Until that field is added (a change, not authorized here), the before-dump
  (which is `{:#?}` full debug and includes `retired`) is the only artifact
  from which retirement status can be read. Evidence templates must use the
  before-dump for retirement questions.

### 1c. DEALLOC — the plan's potential-runtime classification is correct, and is now sharpened

The plan's §1.2 finding (dead `shahin_init_memory`) is re-verified and upheld.
The audit adds precision on what *would* be observable if the tracker were
activated — this matters for a future falsifiable experiment (review item 3):

**Finding F-2 (coverage correction, measured).** The runtime's free-side
surface is larger than `shahin_free`, and most of it is **untracked**:

| free-side call site | tracked? | measured at |
|---|---|---|
| `shahin_free` → `untrack_allocation` + `free` | yes | `runtime.c:1126-1131` |
| `shahin_array_free`: `untrack_allocation(arr->data)` then `free(arr->data)` **and `free(arr)`** | data tracked; the `ShahinArray` header itself **untracked** | `runtime.c:1595-1603` |
| `shahin_array_free_with_drop` → `shahin_array_free` | as above | `runtime.c:1605-1618` |
| `shahin_dict_free`: `free(entry->key)`, `free(entry)`, `free(dict)` — **all untracked** | no | `runtime.c:1806-1817` |
| `shahin_array2d_free` → `free(array2d)` (+ `untrack_allocation` of the 2d object at `:1103`) | partial | `runtime.c:1096-1104` |
| region frees (`free(region)`, `free(region->buffer)`) | **no** | `runtime.c:1438,1481,1495` |
| tracker's own node frees (`free(to_free)`) | **no** (by design, self-referential) | `runtime.c:62` |
| allocator-side raw `malloc/free` pairs (`shahin_string_concat` `:194-208`, `shahin_array_new_typed` header `:608-619`) | **no** | measured |

Consequence for the schema: a Dealloc record sourced from the existing
tracker observes **only allocations that went through `track_allocation`** —
principally `shahin_malloc`/`shahin_strdup` payloads and array data buffers.
`total_allocated == total_freed` at exit is balance over that subset only.
This must be stated in every Dealloc record's `limits:` field: *"tracker covers
tracked allocations only; dict/region/array-header/dict-entry frees are
invisible."*

The plan's statement that the tracker node frees "do not pass through
`shahin_free`" is correct and is a special case of this larger fact.

### 1d. Static gate authorities (Drop/Dealloc claims at analysis level)

The DBLFREE state machine (`judge_drop`/`judge_move`,
`ownership_gate.rs:1407-1568`) and the exactly-once fixpoint (`analyze`,
`:1576-...`) are confirmed as **static, CFG-based analyzers over the shipping
MIR** — the plan's classification of their outputs as EXPECTATION-class with
regard to runtime, and OBSERVED-class with regard to the gate report itself,
is valid. One structural fact worth recording for future claims: DBLFREE is
documented as never consulting the runtime lowering (`ownership_gate.rs:3434-
3437`), so a gate "exactly-once" verdict and the codegen null-checked free
pattern are **independent** evidence axes. That independence is an asset for a
falsifiable experiment (item 3) and should be cited, not hidden.

---

## Review item 2 — do S1–S6 separate observed / inferred / unprovable?

**Assessment: the case matrix is sound in intent, with F-1 forcing one
rewording and two smaller corrections.**

| case | verdict after audit |
|---|---|
| S1 (whole-value move) | matrix is correct except the phrase "Move event (OBSERVED ...)" — per F-1 this becomes "OBSERVED (build-time artifact): source-slot nulling present in generated IR". No runtime Move claim. |
| S2 (field move) | correct. One sharpening: under B1a the field-move marking is driven by `Operand::Move` object host (`drop_elaboration.rs:642-663`), so the MIR-level EXPECTATION and the marking are in the same artifact; the OBSERVED part is the dump + gate record. Valid as designed once the evidence-kind split is explicit per row. |
| S3 (field read, no move) | correct, and it is the strongest case in the set: it tests an **absence** claim, which per item 3 rules below can be made falsifiable *only* as a build-artifact absence ("no `Operand::Move` host in the dump", "no nulling of that slot in IR"), never as "no move happened at runtime". |
| S4 (use after move) | correct. The plan already forbids runtime records here. Addition: the OBSERVED fact is the gate report line + exit code 1 of the compiler; the UNRESOLVED part is only whether the *compiled program* would have misbehaved — which is moot because no program is produced. This should be stated as "rejection is the terminal outcome; there is no runtime subject to observe." |
| S5 (double-free risk) | correct, with the F-2 limit attached: any deallocation-count comparison is over the tracked subset only. The `dblfree_violation = 0` claim remains a static OBSERVED (gate line), never a runtime absence proof. |
| S6 (unresolvable) | correct and necessary. Two concrete S6 shapes are confirmed by this audit: (a) accepted rows that exit non-zero at the LLVM step (B1a closure §9.4), (b) any null-checked free whose branch is data-dependent — which is **every** drop in this codegen, per `emit_pointer_drop`/`emit_heap_handle_drop`. In fact (b) generalizes: since every drop is runtime-guarded, **no static evidence can establish which branch executed**; S6 is not an edge case but the default runtime posture of every Drop record. This should be promoted from example to rule in the recording template. |

**Additional separation rule the review adds (R-SEP):** for every sample case,
the record must state which of the three evidence kinds *each field* carries —
not just the record as a whole. A single case legitimately contains an
EXPECTATION (the classified expected behavior), an OBSERVED (artifact lines),
and an ANALYTICAL (the conclusion); the current design assigns kinds to
records but the sample table assigns them to cases. The template should have
per-row kinds.

---

## Review item 3 — can a future experiment be falsifiable without "absence of event = absence of behavior"?

**Yes, under the following falsifiability design, which this review approves
as the experiment contract (to be executed only after a separate decision):**

1. **Positive-discrimination tests, not absence tests.** The experiment must
   be designed so the *presence* of a record discriminates hypotheses:
   * Move: the compiled IR for S1 must contain the source-slot nulling
     artifact; its **absence** on a variant that should move is a *positive
     falsifier* of the lowering (it is checkable, because the artifact is
     deterministic given the source).
   * Drop/dealloc: with the tracker activated (separately approved), a run of
     S5 must produce **at least one** `untrack_allocation` hit per tracked
     payload; a *counted mismatch* (tracked allocs freed ≠ tracked allocs
     created, for a program whose exit path is fully exercised) is a positive
     falsifier of exactly-once at runtime.
2. **Absence claims are permitted only where the recording channel is
   provably complete for that population.** Formally: "no Dealloc of payload P"
   is admissible only if P was tracked at allocation (F-2 list). "No Move of L"
   is admissible only as a build-artifact claim (deterministic dump). "No
   double free" is **never** admissible from absence: the runtime null-guard
   converts double-drop into a no-op, so a double-free that is *prevented*
   produces the same trace as a single free — the guard masks the population.
   This is the sharpest non-claim and is now explicit: **the null-guard makes
   the runtime trace blind to would-be double frees; only the static analyzer
   (DBLFREE) can discriminate that hypothesis, and its soundness at runtime is
   exactly what remains unproven.**
3. **Independent axes must be cross-checked, not chained.** The DBLFREE
   verdict (static, `ownership_gate.rs:3434-3437` independent of the runtime
   lowering) and the runtime tracker (F-2 subset) measure different
   populations. A falsifiable experiment reports both and flags divergence
   (e.g. gate exactly-once Satisfied but tracker shows a payload freed twice
   — with F-2's subset limits in mind) rather than treating one as
   confirming the other.
4. **Every experiment run carries a control with a known outcome.** E.g. S5's
   double-drop variant must, when deliberately compiled past the gate (not
   possible today without a gate change — noted as a design constraint, not a
   plan), or alternatively its S1 control must show the expected tracked
   alloc/free balance. If the control fails, the run is discarded as
   evidence — the instrument is broken, not the hypothesis confirmed.

This design satisfies the owner's requirement: no result is ever read as
"absence of a record ⇒ absence of the behavior"; every hypothesis has a
stated positive discriminator or is declared untestable in this phase.

---

## Review item 4 — barriers to any executive proof (documented, not fixed, not bypassed)

Consolidated barrier register (all previously measured; re-confirmed here):

| # | barrier | effect on executive proof | source |
|---|---|---|---|
| B-1 | `shahin_init_memory` has no caller; `atexit(shahin_check_leaks)` never registers | zero runtime dealloc/leak evidence today; activation = a source change requiring separate approval | `runtime.c:1218-1226`, `mir_to_ir.rs:1150`, repo-wide search |
| B-2 | free-side surface largely untracked (dict/region/array-header/entry frees; `shahin_string_concat` raw malloc) | even activated, tracker observes a strict subset; balance ≠ leak-freedom | `runtime.c` sites in F-2 |
| B-3 | every drop compiles to a null-checked free with `store null` | runtime trace cannot distinguish "free executed" from "guard taken"; masks would-be double frees | `mir_to_ir.rs:3049-3139, 2674-2732` |
| B-4 | Move is a plain `store`, not a call | no runtime Move observable at all | `mir_to_ir.rs:3180-3214` |
| B-5 | test-binary sandbox (OS error 5 under `target\`) | probe binaries must run from outside the tree (proven workaround) | B1a closure §9.2 |
| B-6 | accepted rows exit non-zero post-gate (LLVM step) | many valid programs cannot complete compile/link/run today; S6 is structural | B1a closure §9.4 |
| B-7 | `--dump-gate-records` omits the `retired` field | retirement status readable only from the before-optimization dump | `main.rs:2508` vs `ast_to_mir.rs:7281` |
| B-8 | before-dump vs shipping-records can legitimately differ (pipeline retirements) | any record citing drop counts must name its dump source | `ast_to_mir.rs:7271-7292`, `main.rs:2501-2513` |

None is fixed, worked around in source, or bypassed in this review. B-1 and
B-7 are the two for which a *minimal, reversible* instrumentation change is
technically identifiable; both require a separate approval before any
implementation, per the standing restrictions.

---

## Conditions attached to approval

The design/evidence plan is approved as the recording template, subject to:

1. **C-1 (F-1):** all Move-class OBSERVED records are labeled
   `OBSERVED (build-time artifact)`; no record presents a pipeline artifact as
   a runtime move execution event. S1's wording corrected accordingly.
2. **C-2 (F-2):** every Dealloc-class record's `limits:` field states the
   tracked-subset boundary (dict/region/array-header/entry/raw-malloc frees
   invisible).
3. **C-3 (S6 promotion):** the recording template states that *every* Drop
   record's runtime branch is data-dependent (B-3), so runtime branch outcomes
   are UNRESOLVED by default; S6 is the general case, not an exception.
4. **C-4 (R-SEP):** evidence kinds are assigned per row of a case record
   (expected / observed / conclusion), not per case.
5. **C-5 (B-7/B-8):** any drop-count record names the dump artifact it came
   from; retirement questions are answered only from the before-dump until
   B-7 is separately addressed.
6. **C-6 (experiment contract):** any future experiment proposal adopts the
   falsifiability design of review item 3 verbatim, including the
   null-guard blindness non-claim and the control-run requirement.

## Status of this review

Read-only. No source, test, contract, or specification file was changed; no
experiment was run; no Git operation was performed. The next step is a
separate owner decision on whether (and in what minimal form) to authorize the
instrumentation changes that B-1/B-7 make identifiable — until then, the
observer produces build-time-artifact evidence only.

**Stop here. Awaiting the owner's decision on the experiment.**
