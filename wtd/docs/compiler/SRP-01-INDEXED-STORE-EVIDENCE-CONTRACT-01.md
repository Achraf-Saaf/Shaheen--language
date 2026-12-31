# SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01

**Status:** Paper ownership-evidence contract; Arena write-through correction implemented for a bounded lvalue shape
**Date:** 2026-11-09
**Depends on:** [SRP-01-INDEXED-STORE-TRACE-01](./SRP-01-INDEXED-STORE-TRACE-01.md)
**Authority:** `OwnershipForward` remains the sole ownership authority.

**Current bounded baseline:** [SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md). That inventory is not yet a complete operation census.

## 1. Purpose and decision boundary

Define what evidence is required before the existing ownership gate can claim
that a write to a field inside an indexed array element was checked. The
contract addresses paths such as `accounts[i].balance = value`, where lowering
currently obtains an element handle and writes through a projected field place.

The ownership-evidence portion remains a specification only:

- No ownership-evidence schema, `OwnershipForward` rule, gate decision, or
  acceptance behavior is changed.
- A separately authorized Arena lvalue correction and runtime regression test
  implement write-through for direct struct-element field assignments only;
  that correction does not satisfy this evidence contract.
- No Banking Core feature is added.
- No acceptance behavior is approved or implied.
- No OIE implementation or second ownership authority is introduced.

## 2. Normative evidence outcomes

An ownership obligation must distinguish evidence outcomes from mere absence
of a detected violation:

| Outcome | Meaning | Effect on complete ownership acceptance |
|---|---|---|
| `Proven Safe` | The applicable operation was discovered, all required evidence links were validated, the analysis covered its relevant paths and effects, and no violation was found. | May contribute to acceptance for this obligation. |
| `Proven Violation` | Valid evidence identifies a concrete rule violation. | Reject. |
| `Unavailable` | An applicable operation exists, but evidence is absent, malformed, ambiguous, incomplete, or outside the analysis model. | Must not be presented as complete ownership acceptance. |
| `Not Applicable` | A completeness-aware operation census establishes that no operation governed by this obligation exists in the analyzed program. | Does not claim safety and does not block unrelated obligations. |

`Not Applicable` is an applicability result, not a synonym for `Proven Safe`.
An empty fact vector alone cannot establish `Not Applicable`; the census must
cover the relevant source-lowered MIR forms. The existing display label
`Satisfied` is not sufficient to communicate these distinctions when it is
produced only because zero facts were found.

Absence of evidence is not evidence of safety. A whole-program `Accept` must not
be described as a complete ownership acceptance if any applicable obligation
is `Unavailable`.

## 3. Bounded baseline: current evidence model

The [SRP-01 ownership evidence inventory](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md)
records the current inspected channels. It is a bounded source-level baseline,
not a claim that the listed mechanisms are the only ownership analyses in
Shahin or a complete census of applicable operations.

| Operation / evidence surface | Current representation or behavior | Known boundary |
|---|---|---|
| Direct indexed replacement, `array[i] = value` | Legacy and Arena lowering record `MirElementStoreFact::Set` and emit `shahin_array_set`. | The element-store gate checks reachable recorded facts against the corresponding call, checks known constant bounds, and checks overlap with live element borrows. |
| Explicit `مصفوفة_عين(array, index, value)` call | The runtime mapping and ownership signature exist; general call lowering emits `shahin_array_set` without recording a `Set` fact. | The gate has no candidate fact for this call. SRP-01 has a positive gate/runtime test on Legacy and Arena, but acceptance/runtime output does not show that the write was checked. |
| Explicit `مصفوفة_أضف(array, value)` call | Lowers to `shahin_array_push`; the ownership signature is `MutBorrow` + `Move`; both route-specific call lowerers record a `Structural` fact for an addressable array operand. | The evaluator recognizes the push symbol and checks it against live element borrows. Existing negative/positive NLL controls cover a live borrow and a borrow whose last use has passed, on both routes. |
| Explicit `مصفوفة_حرر(array)` call | The runtime-name mapping and conditional `Structural` fact writer exist, but the builtin ownership signature is deliberately absent. | The public call is fail-closed before artifact generation on both routes. The existing regression does not assert which diagnostic fired and does not establish that a user-written release fact reaches the evaluator. |
| Selected structural array operations | Lowering records `MirElementStoreFact::Structural` for selected operations; the evaluator recognizes `shahin_array_push` and `shahin_array_free`. | This is not a census of every runtime operation that can replace, move, remove, resize, free, or otherwise invalidate an element or handle. Each operation and its effects need an explicit inventory. |
| Indexed field write, `array[i].field = value` | Legacy resolves the element through `shahin_array_element_box`. Arena now does so for a direct field of a struct element, storing through a typed handle and `[Deref, Field]` projection. | Neither route appends a `MirElementStoreFact` linking the source array/index to the final field write. Arena support is bounded to direct struct-element field writes; nested projected paths are rejected by lowering. |
| Lazy aggregate-box materialization | The runtime `shahin_array_element_box` may allocate and install a box pointer in an empty element slot before returning it. | It is not the final projected field store, but it can mutate the array slot. The inspected lowering does not record this slot update as an indexed-store or structural fact. |
| Nested indexed store, `array[i][j] = value` | Legacy resolves an inner-array descriptor through `shahin_array_element_handle`, then emits an inner `shahin_array_set` and `Set` fact against the descriptor temporary and inner index. Arena's inspected direct-store arm cannot obtain an addressable MIR base for an indexed base and emits a lowering diagnostic. | Legacy's fact does not prove the temporary descriptor's outer array/index origin; Arena does not emit this store in the inspected route. Therefore the direct-store fact contract is not a complete nested-container provenance chain. |
| Element reads and address/handle creation | MIR can contain `shahin_array_get`, `shahin_array_element_box`, and `shahin_array_element_handle` calls. | The presence of these calls alone is not a store fact and does not prove where a later handle is used. |
| Element-store counter | `indexed stores checked` increments for each reachable `MirElementStoreFact` visited by `evaluate_element_store`, including `Structural` push/free facts as well as `Set` facts. | It does not count all indexed source expressions, element-handle calls, projected stores, or call sites that produced no fact; the label is not a count of all source-level indexed stores. |
| Explicit element-fact gaps | The current evaluator can report gaps for missing array identity, missing block, unsupported/mismatching call shape, and certain borrow-holder or liveness evidence failures. | These gaps concern facts that reached the evaluator. They cannot expose a candidate operation for which lowering emitted no fact. |
| Empty element-fact set | When no facts are recorded, the element-store evaluator can have zero checked operations and zero gaps, yielding `Satisfied`. | This result does not prove that no applicable element operation exists. The Banking Core trace demonstrates the false-completeness risk. |

Other `OwnershipForward` obligations have their own bounded evidence channels
and counters. Zero Move, borrow, dereference-store, or drop facts likewise means
only that no such facts were counted by those channels; it is not a global
source-operation census.

Before any implementation, prepare a versioned coverage inventory that maps
each source/MIR mutation and element-handle operation to:

1. its lowering representation on Legacy and Arena;
2. the evidence record, if any;
3. the exact evaluator and checks that consume it;
4. explicit unsupported, unavailable, or untested cases.

## 4. Required semantic identity chain

For a projected field write to be eligible for `Proven Safe`, evidence must
establish and preserve the following chain:

1. **Operation identity:** a stable identity for this particular projected
   write, distinct from other writes in the same function or block.
2. **Container identity:** the exact owning array place/value at the relevant
   point, including its place projections and allocation/ownership identity
   where needed. A local number alone is insufficient if reassignment or alias
   replacement can change what it denotes.
3. **Index identity:** the evaluated index operand or a proven value identity
   for it. Preserve whether it is constant, dynamic, or otherwise unknown;
   never substitute a guessed integer.
4. **Element identity:** the relation `(container identity, index identity)` that
   names the element at the time the handle is produced.
5. **Handle identity and provenance:** the exact result of the handle-producing
   operation (`shahin_array_element_box` or a separately modeled operation),
   with an explicit edge back to the container and index. The producer is not
   the final projected field write. Its effects must be modeled separately:
   `shahin_array_element_box` may allocate a box and install its pointer into an
   empty array slot.
6. **Field path:** the complete ordered sequence of field projections applied
   to the handle, including the final field. Multiple projections must preserve
   their order and type/layout identity.
7. **Final write identity:** the MIR location and destination place of the
   actual store, and a checked relation showing that its root handle is the
   same handle produced by step 5 (or a proven alias derived from it).
8. **Temporal validity:** proof that the relation still denotes the same live
   element at the store point, after accounting for intervening operations and
   control flow.

The authority must validate the chain, not trust a lowering-supplied label.
Unknown, missing, duplicated, contradictory, or unanchored links make the
operation `Unavailable`, unless independent evidence proves a violation.

## 5. Handle lifecycle, aliases, effects, and control flow

### 5.1 Copies, moves, calls, and multiple uses

- A copied handle must either carry a verified alias edge to the same origin or
  become `Unavailable`; copying an identifier is not enough to prove alias
  semantics.
- A moved handle must have a single valid consuming lineage. A later use after
  move is a violation only when the relevant ownership rule and move evidence
  prove it; otherwise the relation is `Unavailable`.
- Passing a handle or the owning array to a function requires a modeled
  parameter/return/effect summary that preserves identity and mutation effects.
  An unmodeled call that can observe, retain, mutate, free, or reallocate the
  container invalidates the proof conservatively.
- Every write through a handle is a separate operation with its own location
  and complete provenance chain. One producer fact cannot silently certify
  multiple unrelated or unenumerated writes.
- Returning, storing globally, capturing, or otherwise allowing a handle to
  escape its modeled lifetime is `Unavailable` unless the escape and lifetime
  are explicitly modeled.

### 5.2 Structural and element-invalidating operations

The contract must define effects for every operation that may change the
container or the identity/lifetime of an element, including (as applicable)
replacement, move-in, take, removal, insertion, growth, clear, free, and calls
with mutable aliases.

Before a projected field write, an intervening operation is safe only if the
runtime and compiler contracts prove that the exact handle remains valid and
continues to denote the same element. Otherwise the provenance is invalidated
and the write is `Unavailable` or a proven violation, as supported by evidence.
Do not assume that an element-box pointer remains valid merely because the
container's source-level variable is unchanged.

Nested containers require a separate identity edge for every level. For
`array[i][j]`, proving `(inner-array, j)` is insufficient unless the analysis
also proves that `inner-array` is the descriptor held by `(outer-array, i)` at
the relevant point. An inner `Set` fact whose array place is only a temporary
descriptor does not, by itself, establish that outer lineage.

### 5.3 Branches and joins

- Track each reachable predecessor path separately until its provenance is
  reconciled.
- A join is `Proven Safe` only if every reachable incoming path proves the
  same element identity (or a formally equivalent identity), field path, and
  valid lifetime for the write.
- If paths disagree, or one path lacks a producer/effect fact, the joined
  operation is `Unavailable`; do not select one convenient predecessor.
- Loops require a fixed-point or other terminating conservative analysis. If
  convergence, induction, or loop-carried handle identity cannot be proved,
  return `Unavailable`.

### 5.4 Index aliasing and bounds

- Equal constant indices may identify the same element when they refer to the
  same container instance and compatible index semantics.
- Distinct constant indices may be considered disjoint only under those same
  container and indexing assumptions.
- Dynamic indices may be proven equal or disjoint only by explicit, sound
  value/range evidence. Unknown aliasing is treated as overlap for conflict
  checks; unknown bounds are not proof of in-range access.
- Bounds, borrow-overlap, and handle-validity are separate proof obligations.
  Passing one does not imply the others.

## 6. Gate behavior contract

The future gate remains `OwnershipForward`; this contract does not create a
second verdict producer.

1. **Discover and reconcile:** compare a completeness-aware census of relevant
   MIR operations against the evidence records consumed by the evaluator. Every
   applicable candidate must have exactly the required evidence, or an explicit
   reason it is unsupported/unavailable.
2. **Validate provenance:** verify the complete identity chain in §4 and
   validity rules in §5. A producer call alone is not the final projected field
   write, although it may have a separate modeled container mutation effect.
   A projected `Assign` alone does not identify its source array or index.
3. **Fail closed on missing evidence:** an applicable operation with a missing,
   malformed, or unconsumed evidence chain is `Unavailable`, not `Satisfied`.
4. **Do not infer safety from empty collections:** an empty fact list may be
   `Not Applicable` only if the operation census is complete for the relevant
   compiled program and its supported lowering paths. Otherwise it is
   `Unavailable`.
5. **Keep counts honest:** counters distinguish at minimum candidates
   discovered, evidence records validated, operations proven safe, violations,
   unavailable operations, and unmatched/orphan evidence. No counter is named
   “checked” unless its documented unit was actually evaluated.
6. **One authority, one final outcome:** supporting analyses may contribute
   evidence, but only `OwnershipForward` combines evidence and determines the
   gate outcome. AI/OIE may not independently authorize acceptance.
7. **Stable diagnostics:** report the obligation, evidence state, candidate
   location, missing or contradictory link, and whether the gate rejected or
   could not decide. Do not describe `Unavailable` as proof that the program is
   unsafe.
8. **No silent compatibility fallback:** Legacy and Arena must each either
   produce the contract evidence or report `Unavailable`/a documented
   unsupported diagnostic. One path's evidence must not be borrowed for the
   other.

## 7. Required future validation matrix

These are specification cases, not tests added or run by this contract.
“Safe” and “violation” outcomes are conditional on the source actually satisfying
the stated premise; every test must also assert evidence completeness and the
reported outcome, not only process exit status.

| Case | Required evidence challenge | Expected outcome |
|---|---|---|
| 1. Live borrow, same element | Borrow identity and liveness overlap the projected field write. | `Proven Violation`; gate rejects. |
| 2. Live borrow, different element | Same container, distinct statically known indices, no aliasing structural effect. | `Proven Safe` only if disjointness and handle provenance are proved; otherwise `Unavailable`, never an assumed pass. |
| 3. Borrow ends before write | NLL/liveness proves the final borrow use precedes the write on every path. | `Proven Safe` if the rest of the chain is complete. |
| 4. Constant index | Constant index is preserved through handle creation to the final store, with bounds checked when known. | Safe or violation according to bounds/conflict; missing linkage is `Unavailable`. |
| 5. Dynamic index | Index value identity is preserved; tests include proven-equal, proven-disjoint, and unknown relations. | Safe/violation only for proved relations; unknown relation is conservative conflict or `Unavailable` per the specified rule. |
| 6. Multiple field projections | Nested field path and final target are preserved in order. | Safe/violation only when the complete path is matched; truncated or mismatched path is `Unavailable`. |
| 7. Handle copy, move, or function call | Alias, ownership transfer, parameter/return mapping, and effects are exercised. | Safe only with modeled lineage/effects; unsupported escape or call effect is `Unavailable`; proven invalid use is a violation. |
| 8. Multiple writes through one handle | Each write has a unique location and shares only verified provenance. | Every write is independently checked; an omitted write makes coverage `Unavailable`. |
| 9. Structural mutation before write | Insert/remove/replace/grow/free or an unknown mutating call occurs between handle creation and store. | Safe only if stability is proved; invalidated handle is `Proven Violation` when proven, otherwise `Unavailable`. |
| 10. Missing, malformed, forged, or orphan provenance | Remove/alter each link, use the wrong array/index/handle, duplicate or orphan a fact. | `Unavailable` or a proven contradiction; never `Proven Safe`. |
| 11. Control-flow join | Incoming branches use same element, different elements, or omit/mutate a handle on one branch. | Safe only for all-path equivalent provenance; disagreement or missing arm is `Unavailable` (or violation if proven). |
| 12. Loop-carried handle/index | Handle and/or index is reassigned across loop iterations; include zero, one, and repeated iterations. | Safe only with a sound fixed-point proof; otherwise `Unavailable`. |
| 13. Nested arrays and pointer/reference elements | Exercise element-handle nesting and any distinct handle-producing ABI. | Each supported shape has explicit provenance; unsupported or mismatched route is `Unavailable`. |
| 14. Legacy/Arena parity | Run equivalent semantic cases through both lowering routes. | Each route independently satisfies the contract or reports its limitation; no silent cross-route assumption. |
| 15. No applicable operation | Program contains no relevant operation according to a complete census. | `Not Applicable`, not a vacuous `Proven Safe` claim. |
| 16. Direct whole-element store control | Compare the established `array[i] = value` route against projected field stores. | Existing fact route remains correctly tied to its actual `shahin_array_set`; no projected-field inference is applied to it. |

Include both positive and negative controls. A deliberately broken/missing
evidence record must make the test fail its expected outcome, even if the
program's runtime output happens to be correct.

## 8. Acceptance criteria for a future implementation proposal

An implementation proposal may be reviewed only after it supplies:

1. The operation census and coverage inventory described in §3, including
   source-to-MIR correspondence for Legacy and Arena.
2. A concrete MIR evidence schema with stable operation IDs, producer and
   consumer anchors, container/index/handle identity, field path, temporal
   validity, and explicit unknown/effect states. Schema presence alone is not
   proof; the authority must independently validate consistency.
3. A specified, terminating algorithm for reaching definitions, alias
   propagation, control-flow joins, and loops, with conservative behavior when
   a result cannot be established.
4. An explicit effect/lifetime model for all runtime calls and compiler
   intrinsics that may mutate, invalidate, retain, or release a container or
   element handle.
5. Tests for every applicable row in §7, including malformed evidence,
   unmatched candidates, and the zero-operation `Not Applicable` control.
6. A report that distinguishes candidate count, matched evidence, validated
   operations, proven-safe operations, violations, unavailable cases, and
   orphan records.
7. Corpus measurements for acceptance changes, new rejections, and unavailable
   verdicts, with no weakened expected outcomes or suppressed diagnostics.
8. No claim of memory safety, overall compiler safety, or production readiness
   based solely on these tests.

## 9. Risks and explicit non-goals

Potential hazards include confusing a temporary handle with an owning array,
misbinding an index after evaluation/reordering, overlooking writes after a
join, assuming pointer stability through runtime calls, ignoring aliasing
through calls/FFI, applying direct `Set` semantics to field writes, and
disagreeing between Legacy and Arena. A stricter implementation may convert
some current `Accept`s into `Unavailable` or rejection; those changes require
separate review and corpus evidence.

This contract does not decide the concrete Rust representation, define a new
language ownership rule, approve any behavior change, claim every array write
is currently unsafe, or authorize OIE. It establishes the evidence bar that a
future proposal must meet.

## 10. Proposed bounded implementation design

This section proposes sequencing and a logical evidence shape for review. It
does not authorize compiler, MIR, gate, runtime, or test changes. The measured
Legacy/Arena difference is a prerequisite: the routes must not be assigned the
same indexed-field-store evidence meaning until their store semantics are
shown equivalent.

### 10.1 Semantic parity is the first gate

The Banking Core census found six projected field stores in each route, but
different MIR producers: Legacy reports six `shahin_array_element_box` calls;
Arena initially reported none and lowered indexed reads through
`shahin_array_get`. For boxed aggregates, the backend's `shahin_array_get` path
copies the box contents into a by-value destination.

A focused runtime probe then initialized two aggregate elements, wrote `42` to
the first element's `قيمة` field, and read that field, its sibling field, and
the second element's field. Legacy printed `42, 7, 2`; Arena printed `1, 7, 2`.
Both compiler invocations completed, and both gate reports were `Accept` with
`OGA-ELEMENT-BORROW-CONFLICT` reporting `0 indexed stores checked`. This
establishes that the inspected Arena lowering does not make this field
assignment visible in a subsequent read of the array element. It is a measured
semantic mismatch, not just an unproven alias hypothesis.

The targeted Arena correction now lowers the direct shape
`array[index].field = value` through `shahin_array_element_box`, casts its
`i8*` ABI result to the pre-registered `Pointer<Struct>` type, and emits the
projected field write through that handle. The regression
`arena_scalar_field_store_updates_only_the_indexed_element` in
[`p0b_index_lvalue.rs`](../../tests/p0b_index_lvalue.rs) runs with `--arena` and
verifies the exact output `42, 7, 2`; the full indexed-lvalue test target passed
with 10 tests, including a negative test that checks nested indexed-field paths
are rejected with the bounded-lowering diagnostic. This demonstrates parity
for the tested direct struct-field shape only, not for all projected fields or
dynamic-index/control-flow cases.

The existing, unchanged `tests/srp01/banking_core.sha` fixture was then run
through both Legacy and Arena by the same ignored local-runtime regression.
Both produced the expected `70, 80, 150, 30, 30, 1, 2` sequence and retained
gate `Accept`; Arena still reports `0 indexed stores checked`. This is a
runtime parity check for this fixture, not evidence that its indexed writes
were ownership-checked.

Nested field paths rooted at an indexed element are currently rejected with a
lowering diagnostic rather than written through a detached copy. The semantic
fix does not add ownership evidence: both routes still lack a
`MirElementStoreFact` linking source array/index, handle, and final field write,
and the gate's `0 indexed stores checked` result must not be read as proof of
coverage. Do not attach ownership evidence to a projected write until the
evidence contract is implemented and validated.

The lazy `shahin_array_element_box` slot installation is a separate container
mutation from the final field assignment. Any later design must account for
both effects rather than treating the producer call itself as the field store.

### 10.2 Logical evidence record

If route semantics are established after the Arena lvalue mismatch is resolved,
the first record should be a distinct
projected-field-store evidence kind, not an overloaded `MirElementStoreFact::Set`.
It must logically retain:

- the owning array `Place` and the evaluated index `Operand`;
- the element-handle producer `Location` and exact producer kind;
- the returned handle `Place`;
- the final projected-store `Location` and destination `Place`;
- the ordered field-projection path; and
- an explicit supported/unknown state for effects that can invalidate the
  handle between producer and store.

The final gate must independently reconcile each record with the shipping MIR:
the producer symbol, arguments, destination, and result identity must match;
the store location must contain the claimed assignment; and the destination's
root and ordered projection must match the handle and recorded path. A record
without a unique matching producer and store is `Unavailable`, not a checked
write. Materialization and final-store candidates remain separately counted.

The record is not an alias analysis. The initial supported slice should be
limited to a direct, addressable array root and one indexed element followed by
field projections, with no handle copy/escape, nested array lineage,
unmodeled call, or intervening element-invalidating mutation. Candidate shapes
outside that slice must remain explicitly unavailable; they must not be
silently treated as absent.

### 10.3 Staged validation before verdict changes

1. **Semantic control:** add or run read-after-write tests on both routes for
   scalar and aggregate field stores, a sibling field, and a sibling element.
   Record the MIR producer and final destination for each route.
2. **Shadow evidence:** only after semantic behavior is established, collect
   candidate records and independently validate their producer/store links.
   Keep the authoritative verdict byte-for-byte unchanged. Negative controls
   corrupt or omit each link and must report an evidence gap.
3. **Coverage boundary:** build a separate candidate inventory for supported
   and unsupported projected stores. The existing opt-in census is bounded and
   cannot alone establish completeness for aliases, calls, joins, nested paths,
   or external effects.
4. **Gate proposal:** only after shadow results and coverage are reviewed, seek
   separate approval to have `OwnershipForward` consume validated records and
   produce `Unavailable` for recognized but unsupported candidates. Reuse
   existing overlap/bounds reasoning only where its assumptions match the
   projected-store record. Measure new `Unavailable`/rejection outcomes on the
   corpus before considering any broader support.

The first implementation review must stop if either lowering route's
read-after-write behavior is unproven, if a final store cannot be uniquely
linked to its producer, or if a candidate can escape the bounded census. No
second authority, optimistic fallback, or change to `Satisfied` semantics is
part of this proposal.
