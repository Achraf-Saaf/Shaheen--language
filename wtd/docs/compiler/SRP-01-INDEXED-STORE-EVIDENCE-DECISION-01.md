# SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01 — indexed field store: Option A

**Status:** Owner-authorized Option A implemented and verified on 2026-11-10 within its bounded shadow scope. Option B remains a separate, unapproved decision.  
**Workload:** `tests/srp01/probes/indexed_field_store.sha` (new, synthetic banking data)  
**Authorities:** `OwnershipForward` remains the sole ownership gate; the evidence bar is [SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01](./SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md)  
**Diagnosis:** [SRP-01-INDEXED-STORE-TRACE-01](./SRP-01-INDEXED-STORE-TRACE-01.md)

## 1. What was measured (both routes, same binary)

The probe writes a field of an array element twice — once with a constant index
(`حسابات[0].رصيد = 42`) and once inside a loop with the loop variable as the
index (`حسابات[فهرس].رصيد = حسابات[فهرس].رصيد + 5`) — then reads the updated
field, a third element, a sibling field, and a sibling element.

| Observation | Legacy | Arena |
| --- | --- | --- |
| Compile through MIR + gate | rc=0, `[GATE-REPORT] verdict=Accept` | rc=0, `[GATE-REPORT] verdict=Accept` |
| Executed output | `47, 35, 0, 2` | `47, 35, 0, 2` |
| Lowered store shape | `shahin_array_element_box(array, index)` into a temp, then `Assign(temp[Field(1)], value)` | same producer, then `Assign(temp[Deref, Field(1)], value)` |
| `element_store_facts` in MIR | `[]` | `[]` |
| `OGA-ELEMENT-BORROW-CONFLICT` reason | `0 indexed stores checked` | `0 indexed stores checked` |

The three `shahin_array_set` calls that also appear in both dumps belong to the
array-literal initialisation blocks, not to the two source-level field writes;
they likewise produce no recorded fact.

This closes the **semantic-control** stage required by the evidence contract
(§10.3 step 1): the field store is real, survives to runtime, updates only the
intended element field, and both routes agree. It also re-confirms the
**evidence gap** on that binary: two static field-store sites execute four
field writes (one constant-index write plus three inclusive-loop iterations),
while the gate counts zero of those sites as ownership-checked.

## 2. Why this is not a one-line evidence fix

The contract rejects the two cheap shortcuts explicitly:

- Attaching a `MirElementStoreFact::Set` to the element-handle producer is
  wrong: `Set` is validated against a `shahin_array_set` terminator, and the
  handle producer performs no assignment — it may allocate/install a box.
- Incrementing the counter without a validated record would report a "checked"
  store that was never checked, which is exactly the false-completeness the
  contract forbids.

A sound implementation needs a **distinct evidence record** carrying: owning
array place, evaluated index operand, producer location/kind, handle place,
final store location and destination place, ordered field path, and an explicit
unknown/invalidation state. The gate must independently match the record to the
shipping MIR (producer symbol/args/destination, store location, destination
root and projection). Shapes outside a bounded slice — handle copies/escapes,
nested containers, unmodeled calls, structural mutations between producer and
store, control-flow joins, loop-carried handles — must become `Unavailable`,
never silently "absent".

Two consequences matter for authorization:

1. **Shadow stage (no verdict change)** — records are collected and validated,
   a separate report counts candidates / validated / unavailable / orphan
   records, and the authoritative verdict stays byte-for-byte unchanged. This
   is implementable without touching any ownership decision.
2. **Gate consumption (verdict-affecting)** — once the gate consumes recognized
   candidates, every accepted program containing a projected indexed store that
   the bounded analysis cannot prove becomes `Unavailable` (or a rejection when
   a conflict is proven). That changes acceptance outcomes and therefore falls
   under the standing rule: a position that requires changing an ownership
   verdict is stopped and isolated into an independent decision.

## 3. Decision requested (historical proposal; A subsequently authorized)

| Option | Content | Verdict impact | Required evidence before merge |
| --- | --- | --- | --- |
| A (recommended first) | Shadow-evidence track: distinct record kind + independent producer/store reconciliation + counters (candidates, validated, unavailable, orphan) + negative controls that corrupt each link; gate verdict untouched | none | §8 items 1–7 of the contract for the bounded slice; corpus acceptance table stays byte-identical |
| B (after A) | Gate consumes validated records; recognized-but-unproven candidates become `Unavailable`; proven conflicts reject | **changes Accept → Unavailable/Reject on affected programs** | §7 matrix (16 cases) implemented as tests, §8 items, measured corpus deltas for new `Unavailable`/rejections, no weakened expectations |
| C | Defer the evidence track; keep the gap pinned as a visibility cell | none | already in force (§1 cells) |

Recommended bounded slice for A: direct addressable array root, one indexed
element (constant or dynamic index), one struct-field path, no handle copy or
escape, no intervening element-invalidating call. Everything else stays outside
the slice and is reported as unavailable by a later track, not treated as
absent.

**At the proposal stage corpus impact was unmeasured.** The Option A bounded
shipping-MIR census is now measured in §6. The Accept→Unavailable delta under
Option B remains unmeasured: a shadow identity match is not an ownership proof,
and this census must not be used to guess the effect of a future gate policy.

## 4. What the initial measurement step changed

- Added `tests/srp01/probes/indexed_field_store.sha`.
- Added `indexed_field_store_runs_with_the_documented_evidence_gap` (both
  routes; requires Accept **and** keeps `0 indexed stores checked` and
  `element_store_facts: []` visible — a deliberate visibility pin that must be
  **restated, not relaxed**, when option A/B lands).
- Added the ignored runtime cell `indexed_field_store_executes_on_both_routes`
  (exact output `47, 35, 0, 2` on both routes).
- **The initial measurement step made no compiler change.** The subsequently
  authorized Option A adds the schema and shadow reporter described below;
  it does not alter an ownership rule or the gate's authoritative verdict.

## 5. Non-claims

This measurement does not prove a memory-safety defect, does not imply the
write is unsafe, and does not establish that all indexed stores in Shahin share
this lowering shape. It establishes that for this tested shape the gate has no
evidence to examine, and it defines what must be built — and approved — before
the gate may claim otherwise.

## 6. Authorized Option A: implementation and boundaries

Both lowerers now emit a distinct `ProjectedFieldStoreFact`; they do not
mislabel the handle producer as `MirElementStoreFact::Set`. The opt-in CLI flag
`--dump-projected-store-shadow` prints an immutable report after
`OwnershipForward::evaluate`. It is rejected with `--compare`, whose ownership
chain is not run. No shadow result contributes to the ownership verdict.

The reporter independently resolves a unique producer defining the handle and
a unique final `Assign` with the exact handle root and ordered field path
across the entire shipping function. Lowering-time block/statement coordinates
are breadcrumbs only: the first real probe exposed a pass merging the loop's
store from block 11 into block 10. An ambiguous match is `unavailable`, never
selected by proximity. Duplicate records cannot certify the same store twice.

The bounded supported shape is `shahin_array_element_box` from a simple,
addressable, non-element-derived container; an integer constant or simple
copied index; and `[Field]` or `[Deref, Field]`. Dominance and a finite CFG
walk check the producer-to-store interval. Handle/container/index redefinitions,
handle uses/escapes, alias writes, unknown calls, unsupported control flow,
in-window cycles and store repetition without a fresh producer are gaps.
Only the explicitly modeled `shahin_array_get` value read is admitted as an
intervening call; the box-materialization producer is not treated as pure.

The independent bounded inventory starts from box/handle/get result locals and
follows copies, casts, borrows and explicit projected/field/dereference
extractions into simple destination locals to expose unsupported alias-rooted
field stores and nested containers. It is **not** a whole-program alias/call/FFI
census.

| Counter | Exact unit |
| --- | --- |
| `facts` | Lowering records in the shipping function metadata |
| `validated` | Records uniquely reconciled within this bounded identity slice |
| `unavailable` | Records failing a named identity/slice check |
| `derived_sites` | Independently discovered candidate `Assign` sites, including recognized simple aliases |
| `orphan_sites` | Candidate sites with no uniquely resolved record |
| `orphan_facts` | Records without a unique matching store site |

`facts = validated + unavailable`; orphan sites and orphan facts are separate
views and must not be summed as unique source operations. Two records resolving
to the same unique site are both `unavailable` (`duplicate-store-record`), but
that site is not an orphan: orphan counts detect missing site linkage, not every
validation failure. `scope=bounded-identity-only` is printed explicitly. Zero
candidates is not `Not Applicable` for the whole language, and `validated` is
**not** `Proven Safe`: borrow conflict, bounds, layout validity, allocation
provenance, lazy box installation and full alias/interprocedural effects are not
proved by Option A. Contract §7's full safety-outcome matrix belongs to a later,
separately reviewed gate proposal.

### Verification ledger (2026-11-10)

Current compiler SHA-256:
`289f5ce8824be9b97c903634d5a75e27b6fcb041edde8c14f62a5b355327fe49`.
The previous `3da37b6f...` measurements are retained under `pre_review2/`;
they are not attributed to this rebuild.
Raw logs and machine-readable results are under
`.temp/regress/projected_shadow/`; the reproducible census runner is
`.temp/regress/projected_shadow_measure.py`.

| Check | Expected | Observed | Evidence / status |
| --- | --- | --- | --- |
| Probe, constant + dynamic store, both routes | 2 facts and 2 independently derived sites; all uniquely linked | `facts=2 validated=2 unavailable=0 derived_sites=2 orphan_sites=0 orphan_facts=0` | `shadow.148.{legacy,arena}.log`; PASS for bounded identity |
| Banking core, both routes | every recognized projected store linked | 6 facts / 6 validated / 6 derived, zero unavailable/orphans | `shadow.146.{legacy,arena}.log`; PASS |
| Banking v2, both routes | every recognized projected store linked | 4 facts / 4 validated / 4 derived, zero unavailable/orphans | `shadow.147.{legacy,arena}.log`; PASS |
| Authority invariance, 149 programs × 2 routes | no gate/NLL-line drift; flag must not change exit | 298 comparisons, 252 reach gate, 46 stop before it; baseline drift=0, flag drift=0, flag exit drift=0 | `after.json`; PASS within measured reach |
| G2 semantic table | byte-identical to saved table | 137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 UNPARSED | `g2.log`, `baseline.verdict3.tsv`; PASS, not ownership parity |
| G3 paired execution | same 146 rows, no new mismatch | Final binary: 146 unique programs, 13 fresh byte-identical windows, 145 MATCH / 1 MISMATCH | `g3_summary.json`, `g3_final/`; PASS against saved baseline |
| SRP01 normal cells, including adversarial shadow tests | all non-ignored cells pass | 44 passed / 0 failed / 13 ignored | `srp01_review2.log`; PASS |
| SRP01 explicit runtime cells | exact expected outputs on both routes | 13 passed / 0 failed / 44 filtered out (63.87 s) | `srp01_runtime_final.log`; PASS, not a memory-safety proof |
| Full serial Cargo surface | all 262 result groups measured; exact red-identity comparison versus 17-name baseline | 262/262 complete: 4406 passed / 17 failed / 47 ignored; exactly the same 17 complete red identities, no new or removed name. Library 2037/0/7 | `full_suite_summary.json`, `suite/`, `supplement/`; PASS for no-regression comparison, not an all-green suite |

The primary runner covers 256 targets, not the prior baseline's full 262 result
groups. Cargo metadata identifies the remaining five test-enabled binaries
(`check_chars`, `check_sha_chars`, `debug_e16`, `shahin`, `xtask`); doctests form the
sixth group. The supplement ran serially after the primary runner and checked
its completed summary, source fingerprints and compiler hash before combining
results. An independent recount of all 262 raw logs verified every result and
failure identity, the recorded source hashes (36,072 files), the primary-summary
hash and compiler SHA-256. No partial total is reported as a full-suite result.
The 17 baseline failures remain unresolved by this slice; no safety claim is
inferred from their unchanged count.

The authority comparison is exact equality of the collected `[GATE-` / `[NLL-`
lines in order, not equality of all compiler stdout. Its `before` binary
(`acd4638242801c6d047e446a283b133c358c9156d123515aadd9a97981250573`)
already contained partial Option A, before the relocation repair. It must **not**
be described as a pristine pre-A compiler. The separate flag-off/flag-on check
uses the final binary; G2/G3 use the saved pre-slice tables. The 46 pre-gate
rows contribute no ownership evidence and are reported separately.

Each route has 12 facts / 12 validated / 12 derived sites in the three SRP
programs above. Among the 123 canonical corpus programs per route reaching the
gate, the bounded inventory recognizes zero such sites; the other 23 canonical
programs per route stop before the gate. Thus G2/G3 do not exercise the positive
shadow path on this corpus, and cannot substitute for the banking/probe cells.
The one G3 mismatch remains `compiler/combined.sha`: Legacy `CODEGEN-LLC` exit 1,
Arena `CLEAN-RUN` exit 0.

### Adversarial controls and disclosed intermediate failures

`tests/srp01_real_world.rs::shadow_review` contains 20 test functions with
multiple concrete mutations. Positive controls include constant and dynamic
indices, both field path spellings, a modeled value read, relocation of producer
and store, and a loop crossing a fresh producer. Negative controls corrupt the
symbol/container/index/handle/path, remove or duplicate producers/stores/facts,
change producer arity/edges/destination, alias or escape handles, redefine
identities, drop storage, call unknown functions or structural mutators, bypass
the producer at a join, and reuse a handle through cycles. Independent orphan
inventory, deterministic read-only reporting and the empty bounded census are
also pinned. These synthetic fixtures test identity machinery with placeholder
TypeIds; they do not validate type layouts or runtime memory safety.

The first review exposed four false validations in the new shadow checker:
store repetition after a container drop without a fresh producer; an
accessor-derived container with a forged addressable flag; a projected index
whose dependency is reassigned; and a `SwitchInt(Move(handle))` before the store.
All four now produce named `unavailable` results, with dedicated regression
cells and a fresh-producer loop control. They were not authoritative gate
acceptance changes. An initial test expected the late identity-write reason
for a container redefined by `array_get`; the earlier conservative nested-root
check correctly fired instead. Both reasons are now tested separately using an
index overwrite for the late check; the checker was not weakened.

A second read-only review identified two more bounded-identity holes. Both were
reproduced as failing regression tests before repair (`review2_before.log`:
18 passed / 2 failed): an explicit move/drop consumed a dynamic index without a
write marker, and a projected extraction laundered an element-derived container
into a simple local before the inner producer. The reporter now checks index
move/drop consumption and propagates explicit projected/field/dereference
extractions in its conservative inventory. Two additional tests cover these,
including a legal index-copy control and six extraction spellings. The initial
full-suite attempt was stopped, compiler processes verified absent, then source
changed and the final chain restarted; the interrupted logs are archived under
`pre_review2/suite/` and contribute no final-suite total.

The visibility cell is now named
`indexed_field_store_has_shadow_evidence_but_no_new_gate_authority` and retains
both `0 indexed stores checked` and `element_store_facts: []`. It additionally
requires the exact shadow census and identical gate lines with the flag off/on.
Option A does not increment an authoritative checked counter. Option B remains
unapproved and unimplemented.
