# AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01 — minimal-change contract for B-1 / B-7 (READ-ONLY PROPOSAL)

**Date:** 2026-10-22.
**Status:** CONTRACT PROPOSAL ONLY. No file is changed, no test is added, no
experiment is run, no Git operation is performed. Execution requires a
separate owner decision at the next gate.
**Requested by:** owner ruling of 2026-10-22 (review of
`AO-B1A-NEXT-OBS-ARCH-REVIEW-01.md` adopted; findings F-1/F-2/F-3, barriers
B-7/B-8, conditions C-1..C-6 accepted into the evidence record).
**Prohibitions honored:** no change to `runtime.c`, `mir_to_ir.rs`,
`main.rs`, `ownership_gate.rs` in this phase; no new counters or events; no
executive trial runs; no Git; no expansion of B1a.

---

## 1. Scope definition — the two candidate changes

### 1.1 B-1: activating the runtime deallocation channel

**Current state (measured):** `shahin_init_memory` (`src/qamar/runtime.c:1218`)
has no caller anywhere in the repo; the generated `main`
(`src/mir_to_ir.rs:1150-1283`) never emits a call to it, so
`atexit(shahin_check_leaks)` (`runtime.c:1225`) is never registered and the
leak report never runs.

**Owner question 1 — expand coverage or document limits?**

Ruling proposed for the contract: **document the limits; do NOT expand
coverage in this contract.** Reasons:

* The audit (F-2) proved the tracker observes a strict subset of the free
  surface even when active: dict (`:1806-1817`), region (`:1438,1481,1495`),
  array headers (`:1602`), dict entries/keys, tracker nodes (`:62`), and
  raw `malloc/free` pairs (`:194-208`, `:608-619`) are all outside the
  channel. Expanding coverage means instrumenting each of those sites — a
  multi-point change to `runtime.c` with a real risk of double-counting
  (e.g. `shahin_array_free` frees both `arr->data` (tracked) and `arr`
  (untracked); a naive hook would corrupt the balance semantics).
* Nothing in the approved evidence phase **requires** runtime dealloc
  evidence: the falsifiability contract of the arch-review explicitly says
  absence claims are admissible only where the channel is provably complete,
  and the tracker never is. Runtime dealloc evidence therefore cannot support
  any claim the static evidence cannot already support better.
* The B1a closure non-claims stand: no-leak and no-double-free are not
  proven by any tracker state, active or not.

**Consequence:** if the owner later approves the minimal change set, B-1's
implementation is limited to **activation only** (making the existing channel
run), never coverage expansion, and every record sourced from it carries the
C-2 `limits:` statement verbatim. Activation without the limits statement is
a contract violation.

### 1.2 B-7: making retirement status and dump provenance readable

**Current state (measured):**

* `--dump-gate-records` prints per record
  `place/ty/block/stmt/terminal/fact` but **not** `retired` (`main.rs:2508`);
  a retired site is indistinguishable from an active one in that artifact.
* The before-optimization dump (`SHAHIN_DUMP_MIR_BEFORE`,
  `ast_to_mir.rs:7271-7292`) prints the full `{:#?}` debug including
  `retired`, but is pre-pipeline (B-8: it can legitimately differ from the
  shipping MIR after retirements).
* Nothing in either artifact names which one it is beyond the before-dump's
  header comment (`"; Shahin MIR dump -- as lowered, before optimize_mir"`);
  the gate-records artifact has no such self-identification.

**Minimal change set (proposed, for approval — NOT applied):**

| id | file:location | change | reversibility |
|---|---|---|---|
| C-B7-a | `src/main.rs:2508` | add `retired={:?}` to the `[GATE-REC-DROP]` format string (one format argument) | revert one line |
| C-B7-b | `src/main.rs:2503` | add a dump-provenance header line `[GATE-REC-SRC] phase=shipping` before the per-function loop (one `eprintln!`) | revert one line |
| C-B7-c | `src/ast_to_mir.rs:7278` | extend the existing header comment to include the phase tag `phase=pre-optimize` (string literal only) | revert one token |

No new flags, no new files, no data structures, no behavior change; the
records themselves are untouched. The two phases remain **separate artifacts**
(C-5/B-8): the contract requires any drop-count citation to name its phase,
and retirement questions are answerable from the shipping artifact only after
C-B7-a is applied; until then (or if the change is not approved) they remain
before-dump-only per C-5.

**Total change surface if approved:** `main.rs` two lines, `ast_to_mir.rs`
one string literal. Nothing else. `runtime.c` and `ownership_gate.rs`
untouched. No test changes: verification is by diff review + one corpus A/B
byte-level `[GATE-*]` sweep (existing tooling, `A:\opencode_tmp\b1a_corpus.py`
pattern) showing zero non-artifact delta.

---

## 2. Experiment contract (item 3 of the owner directive)

Adopted verbatim from arch-review item 3, with the sample bound to it:

1. **Positive discriminators only.** Each sample case states the artifact
   whose presence discriminates the hypothesis:
   * S1: source-slot nulling lines present in generated IR for `a` after the
     move host.
   * S2: `Operand::Move` object host in the MIR dump + field marked moved in
     gate records; whole-local drop accounting consistent.
   * S3: the **absence of the Move host** in the dump + **presence of**
     `shahin_strdup`/deep-copy lines in the IR — the absence is admissible
     because the dump is deterministic for a given source (build-artifact
     population, provably complete).
   * S4: gate report line + compiler exit code 1; no runtime subject exists.
   * S5: per-path drop sites each null-guarded in IR; if the tracker channel
     is separately activated, tracked-payload free count ≥ 1 per payload on
     the exercised exit path (counted mismatch = positive falsifier of
     exactly-once at runtime, over the tracked subset only).
   * S6: expected UNRESOLVED; per C-3 the runtime branch of **every** Drop is
     data-dependent, so this is the default posture, not an edge case.
2. **Control per run.** Every experiment run includes S1 as the instrument
   control (its artifact outcome is fully determined). A failed control
   discards the run as evidence — the instrument is broken, not the
   hypothesis confirmed.
3. **Independent axes, cross-checked not chained.** The static DBLFREE
   verdict and the (if activated) tracker balance are reported side by side;
   divergence is flagged, never resolved by one axis "confirming" the other.
   The DBLFREE/lowering independence (`ownership_gate.rs:3434-3437`) is cited
   in the report.
4. **Absence-claim gate.** Any record making an absence claim must cite the
   completeness basis for its population: build-artifact determinism (S3-type)
   or tracked-channel coverage (S5-type, only with the F-2/C-2 limits
   statement). "No double free" from runtime absence is **never** admissible
   (B-3 blindness).

---

## 3. Claim boundaries (item 4)

Standing non-claims, restated as contract clauses:

* N-1: build-artifact evidence is evidence about the compiler pipeline, not
  about any executed program (F-1/C-1).
* N-2: tracker balance is not leak-freedom, and covers only tracked
  allocations even when active (F-2/C-2).
* N-3: runtime traces cannot distinguish a taken free from a taken null-guard
  (B-3); would-be double frees are invisible to any runtime channel. Only the
  static DBLFREE analyzer discriminates that hypothesis; its runtime
  soundness remains unproven (F-3/C-3).
* N-4: no absence claim without a named, provably-complete population (item 4
  of the directive).
* N-5: MIR drop-site counts are scheduled sites, neither executed drops nor
  deallocations (carried from the B1a closure).

If the owner chooses the alternative gate outcome — *"the observer stays a
build-artifact/static-analysis observer"* — then N-1..N-5 become the
observer's permanent contract, B-1 is closed as **WONTFIX (documented
limit)** rather than deferred, and only C-B7-a/b/c remain candidates.

---

## 4. Acceptance criteria — C-1..C-6 bound to inspectable evidence (item 5)

| condition | required evidence | attainable today? |
|---|---|---|
| C-1 (Move labeling) | every Move-class record's `evidence_kind` line contains `OBSERVED (build-time artifact)`; spot-audit of the record log | YES |
| C-2 (Dealloc limits) | every Dealloc record's `limits:` field contains the tracked-subset sentence; if no runtime channel is active, the record is classed UNOBSERVABLE instead | YES (as UNOBSERVABLE) |
| C-3 (S6 default) | every Drop record's runtime-branch row says UNRESOLVED unless a positive branch record exists (none can today) | YES (as UNRESOLVED) |
| C-4 (per-row kinds) | case records show kind per row (expected/observed/conclusion), not one kind per case | YES |
| C-5 (dump provenance) | every drop-count citation names `phase=pre-optimize` or `phase=shipping`; retirement answers cite the before-dump unless C-B7-a is applied | YES |
| C-6 (experiment contract) | the experiment proposal text matches §2 verbatim (diff-checkable against this document) | YES |
| — | runtime branch discrimination (which guard branch executed) | **IMPOSSIBLE in the current state** (B-3); would require a runtime event channel, out of contract |
| — | leak-freedom proof | **IMPOSSIBLE in any tracker state** (B-2); analytically bounded at best |
| — | executed-Move evidence | **IMPOSSIBLE in the current state** (B-4); would require a call-based move channel |

The three IMPOSSIBLE rows are the honest ceiling of this contract; they are
what the next owner decision allocates or explicitly defers.

---

## 5. Rollback and change-surface plan (item 6)

* Change surface if approved: exactly the three one-line edits in §1.2
  (C-B7-a/b/c). Optionally, and **separately**, B-1 activation (§1.1) if the
  owner chooses runtime-channel activation rather than the documented-limit
  outcome; that change is one emitted call line in the generated `main`
  prologue (a `call void @shahin_init_memory()` after `entry:`,
  `mir_to_ir.rs` near `:1152`, plus the matching `declare`) — identified,
  minimal, reversible by reverting two lines.
* Both candidate edits are gated behind: (i) explicit owner approval of this
  contract, (ii) an A/B corpus sweep showing zero verdict delta, (iii) a
  before/after diff review showing no change outside the named lines.
* Rollback: revert the named lines; no data migration, no artifact
  incompatibility (new fields are additive in diagnostic text only).
* Explicitly excluded from any approved scope: coverage expansion of the
  tracker (multi-point `runtime.c` change), gate changes, B1a re-scope, any
  test modification.

---

## 6. Decision gate

This contract stops here. The next owner ruling selects exactly one:

1. **Approve C-B7-a/b/c only** → observer gains honest shipping-phase
   retirement visibility; B-1 stays a documented limit (C-2 as UNOBSERVABLE).
2. **Approve C-B7-a/b/c + B-1 activation** → runtime deallocation channel
   becomes observable over the tracked subset, with C-2 limits mandatory on
   every record.
3. **Approve nothing** → observer stays build-artifact/static only; C-2 and
   the IMPOSSIBLE rows are recorded as permanent boundaries, and B-1/B-7 are
   closed as documented limits (WONTFIX).

No implementation begins before that ruling.
