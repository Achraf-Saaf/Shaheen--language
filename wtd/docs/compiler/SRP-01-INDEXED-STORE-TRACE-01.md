# SRP-01-INDEXED-STORE-TRACE-01 — Banking Core indexed-field store trace

**Status:** Diagnostic complete; cause accepted for trace closure; no compiler or ownership behavior changed  
**Date:** 2026-11-09  
**Workload:** `tests/srp01/banking_core.sha`  
**Authority:** The existing `OwnershipForward` gate remains the sole ownership authority.

## Finding

The banking fixture's indexed account-field writes are present in MIR as runtime
element-handle calls followed by field-projected assignments. They are **not**
present as `MirElementStoreFact`s. The lowering path records facts for direct
element replacement (`array[index] = value`) and structural array operations,
but not for a field assignment rooted in an indexed element
(`array[index].field = value`).

This is not evidence that the store is unsafe; it is a confirmed gap in the
ownership gate's evidence coverage. For this fixture, `OGA-ELEMENT-BORROW-CONFLICT`
reports `Satisfied` with `0 indexed stores checked`, which is a vacuous result
for these writes and must not be interpreted as ownership validation.

## Trace

| Stage | Evidence | Conclusion |
|---|---|---|
| Source | `banking_core.sha` contains writes such as `حسابات[0].رصيد = ...` and `حسابات[1].رصيد = ...`. | The target is a field inside an indexed array element, not a direct whole-element replacement. |
| AST-to-MIR target resolution | `ast_to_mir.rs`, `resolve_store_target` (`StoreTarget::Element` branch inside `FieldAccess`) emits `shahin_array_element_box` and returns a projected `Place` rooted in the returned temporary. `lower_infix_expression` then takes the `StoreTarget::Place` branch and calls `lower_projected_field_store`; it does not append an element-store fact on this branch. | The original array/index identity is converted to a runtime handle and is no longer carried as a field-store fact. |
| Actual MIR | The captured pre-pass MIR has a reachable `shahin_array_element_box` call with the account array local and constant index `0`, writing the handle to local 18. A later `Assign` writes to local 18 with `projection: [Field(1)]`. The `MirFunction` ends with `element_store_facts: []`. | Operational MIR retains the runtime call and projected write, but the explicit ownership evidence channel does not connect them. |
| Fact schema and writers | `MirElementStoreFact` carries only `array_place`, `MirElementMutation::{Set, Structural}`, and a block. Legacy/Arena lowering append `Set` facts for direct indexed assignments and `Structural` facts for selected container calls. | There is no current fact variant for a projected field write through an element handle. |
| Ownership gate | `OwnershipForward::evaluate_element_store` iterates the recorded facts, increments `checked` for each reachable fact, then validates that `Set` matches a `shahin_array_set` terminator (or that `Structural` matches its supported calls). It does not discover arbitrary `shahin_array_element_box` calls or projected writes. | `indexed stores checked` counts reachable recorded facts examined, not all source or MIR writes that mutate an array element. |
| Verdict | The reproduced report says `verdict=Accept`, `OGA-ELEMENT-BORROW-CONFLICT ... 0 indexed stores checked ... 0 evidence gap(s)`, and `element_store_facts: []`. | With no fact to examine, this obligation has no violation or evidence gap and is reported Satisfied. The report does not establish safety of the projected stores. |

## Reproduction evidence

The CLI was run on the banking fixture with `--stop-after mir`,
`--dump-before <path>`, `--dump-gate-report`, and `--dump-gate-records`.
`--dump-before` confirmed one MIR function. The report for `shahin_main`
confirmed:

```text
[GATE-REPORT] verdict=Accept
[GATE-OBL] code=OGA-ELEMENT-BORROW-CONFLICT ... status=Satisfied reason=0 indexed stores checked, 0 live-borrow conflict(s), 0 out-of-bounds access(es), 0 evidence gap(s)
...
element_store_facts: []
```

The captured MIR also showed a `shahin_array_element_box` call whose arguments
include the account array and index `0`, followed later by an assignment to the
returned handle local projected by `Field(1)`. The same lowering file shows the
separate direct-element path appending a `Set` fact immediately before emitting
`shahin_array_set`.

Relevant source locations:

- [`banking_core.sha`](../../tests/srp01/banking_core.sha)
- [`ast_to_mir.rs`](../../src/ast_to_mir.rs) — `resolve_store_target`, `lower_projected_field_store`, and `lower_infix_expression`
- [`mir.rs`](../../src/mir.rs) — `MirElementMutation`, `MirElementStoreFact`, and `MirFunction::element_store_facts`
- [`ownership_gate.rs`](../../src/ownership_gate.rs) — `evaluate_element_store`
- [`element_borrow_place.rs`](../../tests/element_borrow_place.rs) — existing direct indexed-store conflict and bounds regressions

## Direct answer to the investigation questions

1. **Where does the fact disappear?** It is not dropped by a later MIR pass.
   The AST-to-MIR lowering does not create one for this target shape. During
   resolution, the element target becomes an `shahin_array_element_box` handle;
   the field store is emitted against that handle's projected place. The direct
   `StoreTarget::Element` branch that records a `Set` fact is bypassed.
2. **Why does the gate not inspect it?** The gate consumes
   `MirElementStoreFact`s only. Its `Set` validation expects an array-set
   terminator; the banking field write instead consists of an element-box
   producer and a later field assignment. No generic MIR scan derives a
   relation between those operations.
3. **What does the counter mean?** It is the number of reachable facts in
   `element_store_facts` passed into the element-store evaluator. It does not
   count all indexed source expressions, element-handle calls, or field stores
   through handles.

## Minimum change to obtain coverage, and risks

No fix is authorized or applied in this diagnostic task. A sound follow-up
would need to preserve an explicit link from the owning array and index through
the element-handle-producing call to the final projected store. The gate would
then validate that anchored relation and apply its existing overlap, liveness,
and bounds reasoning to the same element. It should also fail closed when a
recognized element-handle-to-store path lacks valid evidence.

Merely incrementing the current counter or attaching an ordinary `Set` fact to
the `shahin_array_element_box` call would be insufficient: the current evaluator
expects `shahin_array_set` for `Set`, and that call produces a handle rather
than performing the field assignment.

Risks for a future change include mis-associating a handle with the wrong array,
index, or store; missing stores after control-flow joins; unsound handling of
dynamic indices, nested containers, pointer/reference elements, or multiple
field projections; and differences between Legacy and Arena lowering. A
fail-closed implementation may also introduce new rejections or `Unavailable`
verdicts. Before enabling behavior changes, add focused MIR and CLI regressions
for a live conflicting borrow, a disjoint element, an ended borrow, dynamic
indices, and missing/malformed provenance, then measure acceptance changes on
the existing corpus.

## Scope and limitations

- A subsequent bounded source inspection of Arena lowering found a distinct
  shape for `array[i].field = value`: the indexed object is lowered through
  `shahin_array_get` into a destination local, followed by a field-projected
  assignment. This route also does not append an element-store fact linking the
  original array/index to the assignment. For `array[i][j] = value`, the
  inspected Arena direct-store arm instead reports
  `AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE`; the Legacy route can emit an inner
  `Set` fact, but that fact names a descriptor temporary and does not preserve
  its outer array/index origin. These are source-shape observations, not proof
  of Legacy/Arena semantic parity or runtime safety. The updated bounded
  comparison is in
  [SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md).
- No production compiler, MIR schema, gate, ownership rule, or existing test was
  modified.
- No Banking Core feature was added.
- This trace proves a missing gate fact for the observed field-store path; it
  does not prove a runtime memory-safety bug or establish that every indexed
  store in Shahin has the same lowering shape.
- `OGA-ELEMENT-BORROW-CONFLICT` remains the sole authority. This report does not
  create a second ownership engine or approve integrating OIE.
- The paper-only follow-up contract is
  [SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01](./SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md);
  it does not authorize implementation.
- A companion read-only measurement of the same path on 2026-11-10 is in
  [SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01](./SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01.md):
  the probe `tests/srp01/probes/indexed_field_store.sha` reproduces the
  producer+projected-store shape with `element_store_facts: []` and
  `0 indexed stores checked` on **both** routes while executing correctly
  (`47, 35, 0, 2`), and the evidence implementation is isolated as a decision
  because gate consumption would change ownership verdicts.
- The bounded current-channel baseline is in
  [SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md);
  it does not claim an exhaustive operation census.
