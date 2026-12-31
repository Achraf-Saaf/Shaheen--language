# SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01

**Status:** Bounded inventory with an opt-in diagnostic census; not a completeness or safety claim
**Date:** 2026-11-09
**Scope:** Current `OwnershipForward` evidence surfaces relevant to ownership and indexed array stores
**Related:** [Indexed-store trace](./SRP-01-INDEXED-STORE-TRACE-01.md), [indexed-store evidence contract](./SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md)

## 1. Purpose and limits

This inventory records what the inspected implementation represents, which
`OwnershipForward` evaluators consume those records, and where the inspected
paths have known evidence limits. It is a bounded baseline for the next design
review, not an exhaustive audit of the compiler, runtime, or every ownership
rule.

The central rule is:

> An evaluator can prove properties only about operations and relationships
> represented in evidence it actually consumes. An empty evidence collection
> is not a census of source operations.

The inventory prompted a diagnostic-only MIR census; that tool and its focused
integration test are now implemented. No ownership rule, MIR evidence schema,
or gate decision was changed. The census does not implement or authorize the
indexed-store evidence contract.

## 2. Current verdict vocabulary

The gate's current obligation statuses are `Satisfied`, `Failed`, and
`Unavailable`; `overall_verdict` applies `Failed > Unavailable > Accept`
precedence. The following explanatory terms are used in this inventory:

| Explanatory term | Current gate analogue | Meaning here |
|---|---|---|
| `Proven Safe` | May contribute to `Satisfied` | The inspected evidence channel recorded and evaluated the operation within that channel's stated scope. It is not a whole-program safety claim. |
| `Proven Violation` | `Failed` | The evaluator found a contradiction or violation in evidence it recognizes. |
| `Unavailable` | `Unavailable` | Required authority/evidence was missing, malformed, ambiguous, or outside the implemented model, where the evaluator detects that condition. |
| `Not Applicable` | No dedicated current status | A completeness-aware census proves no applicable operation exists. The current indexed-store evaluator does not provide this state. |

These are not current enum variants beyond the gate's existing statuses. In
particular, `Satisfied` currently has no applicability bit and does not
necessarily mean that the compiler searched for all operations in the
obligation's domain.

## 3. Evidence-channel inventory

| Surface | Evidence produced or scanned | What `OwnershipForward` checks | Bounded result / known blind spot |
|---|---|---|---|
| Source borrows / canonical provenance (`OGA-PROV`, `OGA-07`) | MIR `Rvalue::Borrow`, matching `BorrowData`, and canonical `BorrowFact`/`FactId` anchors. | Scans emitted borrow instructions for matching records; validates each source borrow record's canonical provenance and anchor. | Detects missing/orphan borrow records and invalid provenance for borrow operations represented as `Rvalue::Borrow`/`BorrowData`. It is not a census of writes through runtime element handles. |
| Borrow validity (`OGA-BORROW`) | `BorrowData`, canonical borrow facts, place identity, and provenance. | Authority-grade borrow detector checks binding, identity, and canonical source promise. | Scope is the borrow records that reach this channel. Zero borrow records does not establish that no hidden alias or unrepresented borrow-like handle exists. |
| Move and use-after-move (`OGA-MOVE`, `OGA-UAM`) | MIR move records/operands plus canonical move facts and type/property authority. | Cross-checks recorded moves and classifies move/copy behavior; checks use-after-move and evidence gaps under the implemented move model. | Does not establish that an indexed field write is connected to its array element. Zero move facts means no move was counted, not that every value transition in a program is harmless. |
| Storage liveness (`OGA-NLL`) | MIR `StorageLive`/`StorageDead`, borrow holders, and control-flow/liveness analysis. | Checks storage-lifetime endpoints for emitted borrow variables within the implemented NLL model. | Liveness of a local handle alone does not prove that the handle still points to the same live array element after structural mutation. |
| Drop scheduling (`OGA-DROP`) | `MirDropRecord`, emitted `Instruction::Drop`, and `TypePropertyMap::need_drop`. | Audits record-to-emission correspondence and drop scheduling/type obligations. | Scheduling evidence does not encode the array/index/handle/final-field-write provenance chain required by the indexed-store contract. |
| Exactly-once destruction (`OGA-DBLFREE`) | Shipping MIR drop/move records, type drop properties, and CFG. | Runs a projection-aware destruction-state analysis, with `Unavailable` for recognized ambiguous reinitialization or unregistered dropped types. | Its state-machine scope is the destruction/access model it recognizes; it is not an exhaustive inventory of all runtime element handles or calls that may invalidate them. |
| Store through reference (`OGA-DEREF-STORE`) | `MirDerefStoreFact` with reference place, referent type, mutability/raw-pointer flags, and location. | Counts every fact supplied to this evaluator and rejects shared-reference or raw-pointer stores. | The evaluator does not independently census all source-level dereference assignments; completeness depends on lowering recording the operation. Empty facts yield `Satisfied` in this obligation. |
| Direct indexed replacement (`OGA-ELEMENT-BORROW-CONFLICT`) | `MirElementStoreFact::Set`, including array place, index operand, and block; expected MIR call is `shahin_array_set`. | Checks reachable facts, verifies the supported call/arguments match, checks known constant bounds, and checks overlap against live element borrows using CFG/NLL information. Evidence gaps detected after a fact is present make this obligation `Unavailable`; proven conflicts/bounds violations make it `Failed`. | This is evidence for the inspected indexed-assignment lowering path only. It does not infer a fact from every `shahin_array_set` call or every indexed source operation. |
| Selected structural array operations | `MirElementStoreFact::Structural` for selected `shahin_array_push`, `shahin_array_grow`, and `shahin_array_free` calls. | Confirms the recorded fact matches one of those calls and checks its relation to live element borrows under the evaluator's structural-operation rules. | The writer set is not a complete effect inventory for all operations or external calls that may replace, move, remove, resize, release, or invalidate elements. Do not infer unlisted operations are checked. |
| Element-handle creation and projected field write | Legacy emits `shahin_array_element_box` followed by a projected assignment. Arena now uses the same runtime handle for a direct field of a struct array element, with a typed `Pointer<Struct>` MIR local and `[Deref, Field]` store. | No current indexed-store fact schema/evaluator path links the source array/index to the final field store. | A dedicated `--arena` regression verifies the direct struct-field case outputs `42, 7, 2`; all 10 `p0b_index_lvalue` tests pass, including rejection of unsupported nested projections. The unchanged `banking_core.sha` fixture also passed runtime invariants on both Legacy and Arena; Arena still reports zero indexed stores checked. The semantic fix does not alter the gate: the field write remains outside indexed-store evidence, and zero checked facts is not proof of coverage. |
| Opt-in array-evidence census (`--dump-array-evidence-census`) | Scans shipping MIR for a bounded list of array runtime calls, matches direct `shahin_array_set` and selected structural calls to existing facts, and flags projected field assignments rooted at directly returned element-accessor locals. | Prints candidate and aggregate counts to stderr after `OwnershipForward` evaluation in Legacy and Arena modes; it does not feed its results to the evaluator. | Diagnostic only: a focused test verifies that enabling it leaves the gate verdict unchanged and reports matched, unmatched, and unlinked candidates on both routes. Its whitelist and local-pattern matching are not a completeness, provenance, or alias analysis. |
| Indexed reads | MIR may contain `shahin_array_get` and related operations. | No indexed-store fact is produced solely by observing these calls. Other move/drop checks may apply to their result when represented by those channels. | This inventory does not establish a general read/alias/escape or returned-handle effect analysis. |

## 4. What current `Unavailable` does and does not capture

The gate has a real `Unavailable` verdict and uses it when recognized required
authority is missing or a recognized evaluator reports an evidence gap. Examples
visible in the inspected implementation include:

- missing canonical provenance input to the gate;
- selected UAM/MOVE authority or carrier situations described by those
  evaluators;
- gaps detected while matching an already-present element-store fact to its
  expected block/call/array/index or while resolving applicable liveness
  evidence;
- ambiguity or missing type/drop authority in the implemented destruction
  checks.

This is not a general unknown-operation detector. The element-store evaluator
increments `checked` only while iterating `func.element_store_facts`. If no fact
exists, there is no candidate at which it can report a missing link; it can
return zero checked operations, zero gaps, and `Satisfied`. The Banking Core
trace is the concrete example.

Likewise, `evaluate_deref_store` evaluates every `MirDerefStoreFact` it receives
and classifies mutability/raw-pointer use, but has no independent source-store
census. Its zero-fact `Satisfied` result therefore documents that no recorded
fact failed, not that every possible store through a reference was discovered.

`--force` does not convert an `Unavailable` verdict into `Accept`; it is a
separate pipeline override and preserves the original verdict. This does not
address the empty-candidate coverage problem above.

## 5. Indexed element evidence by compiler route

| Source shape | Legacy AST-to-MIR | Arena-to-MIR | Current gate consumer | Inventory status |
|---|---|---|---|---|
| `array[i] = value` | The inspected direct indexed-assignment path appends `Set` fact and emits `shahin_array_set`. | The inspected direct indexed-assignment path appends `Set` fact and emits `shahin_array_set`. | `evaluate_element_store`. | Represented on both paths for this inspected assignment shape; not a claim that every `shahin_array_set` producer is covered. |
| `مصفوفة_عين(array, index, value)` call | Runtime symbol mapping and ownership signature exist; general call lowering emits the runtime call without appending `Set` fact. | Same runtime call path; no `Set` fact is appended. | No fact for the evaluator to check. | The SRP-01 README records runtime execution on both routes; the dedicated runtime test is ignored by default. Regardless, acceptance/output does not establish that this call's write was checked. |
| Array literal element initialization | Emits `shahin_array_new` followed by one `shahin_array_set` call per element. | Emits the same runtime-call sequence. | No `Set` fact is appended by the inspected literal-lowering loops. | Initialization writes are not represented by the indexed-store evidence on these paths. |
| `مصفوفة_أضف(array, value)` / `shahin_array_push` | The builtin maps to `shahin_array_push`; its ownership signature is `MutBorrow` for the array and `Move` for the value. General call lowering appends a `Structural` fact when argument 0 is an addressable place. | Same recognized symbol and fact; an unaddressable array operand produces `AO-ARENA-ELEMENT-MUTATION-PLACE`. | `evaluate_element_store` matches the structural fact to the call and checks overlap against live element borrows. | Covered for this recognized call shape. Regression tests reject push while an element borrow is live and allow it after last use on both routes; these tests do not establish completeness for other mutators or handle provenance. |
| `مصفوفة_كبر(array, length)` / `shahin_array_grow` | The builtin has a `MutBorrow` array parameter and grows the descriptor to the requested length, zero-initializing added slots without shrinking. | Both lowerers append a `Structural` fact for an addressable argument 0. | The evaluator matches the call and checks it against live element borrows; projected boxed-element handles use the existing growth-stability rule. | Positive runtime and gate evidence now exists on both routes; live-borrow rejection is pinned. This does not establish all array effects or direct backing-buffer handle stability. |
| `مصفوفة_حرر(array)` / `shahin_array_free` | Runtime-name mapping exists and lowering can record a `Structural` fact if reached; the ownership signature table deliberately does not authorize the release call. | Same conditional lowering fact path; the public source call is rejected before an artifact is produced. | If a fact reaches the evaluator, `shahin_array_free` is an accepted structural symbol; the ordinary source route is not established as reaching that check. | Fail-closed at the public route, not a proven gate check for user-written release calls. Existing regression asserts no artifact on both routes but does not pin the diagnostic code. |
| `array[i].field = value` | Resolves the indexed target through `shahin_array_element_box`, then emits an `Assign` to a field-projected place rooted at the returned handle; no element-store fact is appended. | Lowers the indexed object expression through `shahin_array_get` into a destination local, then emits a field-projected `Assign` rooted at that local; no element-store fact is appended. | No final array/index/result/store relation is available to the indexed-store evaluator. | Gap confirmed in both inspected paths; the distinct MIR shapes must not be treated as equivalent provenance. |
| Nested indexed store, `array[i][j] = value` | The resolver obtains an inner-array descriptor through `shahin_array_element_handle`, then emits `shahin_array_set` for the inner index. The resulting `Set` fact names the temporary descriptor place and inner index; it does not retain the outer array/index lineage. | The direct indexed-assignment arm asks `borrow_target_place` for the base; that helper handles identifiers and field projections but not an indexed base, so this shape emits `AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE` rather than a checked store. | Legacy evaluates the fact only against its named descriptor place and inner index; the gate does not reconstruct the outer element origin. Arena refuses this inspected shape before producing the store. | Legacy fact is partial with respect to nested provenance; Arena is unsupported by this lowering arm. Equivalent borrow-safety coverage is not established. |
| Nested field/index path | Legacy resolver handles index-on-element by reading the outer slot with `shahin_array_element_handle`; field-on-element may then materialize an element handle/box. | Indexed reads lower through `shahin_array_get`; field assignments lower their object expression as a value, while indexed assignment requires an addressable base and rejects indexed bases in the inspected arm. | No complete multi-level container/index/handle/field chain is represented in `MirElementStoreFact`. | Shape-specific; do not infer route parity or complete checking from passing Legacy runtime tests. |

This table records only directly inspected lowering branches. It does not assert
the behavior of all syntax variants, pointer/reference roots, calls, generic
instantiations, nested containers, optimizers, or runtime ABIs.

## 6. Array operation and effect census (bounded)

This table separates runtime behavior from language reachability and gate
coverage. Runtime implementation or ABI metadata alone does not establish that
a source operation is supported, recorded as a MIR fact, or checked by
`OwnershipForward`.

| Operation family | Runtime/ABI behavior observed | Legacy / Arena evidence route | Current gate status |
|---|---|---|---|
| Create / length / element size | `shahin_array_new` delegates to typed creation; length and element-size helpers inspect the descriptor. | Creation and reads may appear as runtime calls; no indexed-store fact is implied. | No indexed mutation check; creation is not itself a mutation of an existing array. |
| Read / copy out | `get`, `copy_out`, `element_ptr`, `element_ref`, and `element_handle` expose different forms of values or addresses. `element_ptr`/`element_ref` address backing storage; `element_handle` loads a pointer-sized slot. | No complete read, escape, or returned-alias census established for either lowering route. | Not covered by the indexed-store evaluator merely because a read call exists. |
| Raw pointer-valued slot | The runtime stores one pointer-sized word per slot. Array stores preserve `Pointer` values as raw words, and `مصفوفة_احصل` returns them without string duplication; the container does not own or release the pointed-to allocation. | B21 runtime control stores and retrieves a 2D handle through explicitly typed `مصفوفة<مؤشر>` extern signatures on both routes. The `OGA-DBLFREE` release state now carries tracked aliases through constant-index `shahin_array_set`/`shahin_array_get`; Arena resolves bare `مؤشر` as an array element, while the stdlib's declared 1D signatures remain number-based, so untyped raw access still fails closed. | Narrow typed-extern and constant-index release-alias tracking, not a general 1D pointer-array API or complete ownership proof. Dynamic-index writes clear slot evidence, and structural/external mutation effects are not comprehensively tracked. Keep explicit 2D release; do not infer general indexed provenance coverage. |
| Aggregate element box | `element_box` lazily allocates a box and installs it into a pointer-sized array slot if that slot is empty; it returns the box pointer. This helper may therefore mutate the array slot even though it is not the final projected field store. | The observed Legacy projected-field-store path calls it and then assigns through a projected handle, without an element-store fact. The inspected Arena field-store path instead emits `shahin_array_get` and projects the field from its result local. | Neither path records the relation needed to check the final field store; the lazy slot installation is also not represented as a structural/store fact by the inspected paths. |
| Direct indexed assignment | Runtime `shahin_array_set` writes a slot; `shahin_array_set_owned` replaces an owned pointer and frees the previous value. | Inspected `array[i] = value` lowering in both routes records `Set`; calls to `مصفوفة_عين` and literal-initialization `shahin_array_set` calls do not record `Set` in the inspected paths. | Only recorded facts are checked. The `set_owned` runtime effect is not independently censused by the gate. |
| Copy into existing storage | `copy_in` copies bytes into a destination slot range. | Runtime ABI exists; language-call/lowering fact production and gate matching were not established in this inventory. | Not proven covered. |
| Append / move append | `shahin_array_push` appends a pointer-sized value through `push_copy`, may grow backing storage, and returns the same array descriptor; the source ownership contract marks the element argument as `Move`. The separate typed `push_move` ABI also clears its source. | Public `مصفوفة_أضف` lowers to `shahin_array_push` and records `Structural` in both routes for an addressable first argument. The separate `shahin_array_push_move` ABI has no established public lowering/fact route here. | Partial: the selected push call is checked for live-borrow overlap. The `push_move` ABI and other append routes are not inferred covered. |
| Replace / take / remove-drop | `replace_move` drops the old destination, moves the source, then clears it; `take` moves a slot out and zeroes it; `remove_drop` destroys the slot and shifts later slots down. Runtime ABI declarations exist for these operations. | No complete source reachability, lowering fact, or gate matching was established for either route. | Not proven covered; these can alter element ownership or identity and require explicit evidence. |
| Grow / insert / remove / reorder | Runtime helpers can change length/capacity or move/reorder slots (`grow`, `insert_at`, `remove_at`, `reverse`, `rotate_left`, `sort`). Growth can replace backing storage; insert/remove/reorder can change index-to-element correspondence. | `مصفوفة_كبر` is now registered and emits a matched `Structural` fact on both routes. `مصفوفة_أدرج` and `مصفوفة_أزل` are also accepted, but no matching structural fact writer is established for them. | Growth is checked for live element-borrow overlap; insertion/removal and reorder operations remain outside this gate evidence. Acceptance of an unrecorded mutation is not a coverage claim. |
| Free / drop | `free`, `free_with_drop`, and `drop_elements` release array storage and/or owned elements. | The gate recognizes a selected `shahin_array_free` structural-fact path; coverage of drop variants and every lowering-generated cleanup is not established. | Partial: only the recorded supported free shape is evaluated. |
| 2D array read / set / free | `array2d_get` and dimension queries read the descriptor; `array2d_set` writes a scalar slot; `array2d_free` releases it. The allocation is also reachable by the generic `shahin_free` API. Runtime operations require a live tracked 2D allocation, validate its extent and descriptor before access, and hold the allocator lock through each operation so free/realloc cannot overlap it. | Both routes emit dedicated 2D read/store facts. The gate tracks the allocation token across `shahin_array2d_free` and `shahin_free`, so cross-API releases and later 2D accesses are checked. | Separate B20/B21 coverage includes reallocation aliases, struct-field aliases, interprocedural release/factory return, and branch/loop joins; a Cargo-driven C harness checks allocation-kind and realloc-size handling. Passing a handle to an unsummarized extern reports `unknown-callee` coverage, not a proven ownership effect; indirect calls remain the same documented boundary. Still not part of this 1D indexed-array census. |

`ParamOwnership` and `with_state_mutation` in `runtime_abi.rs` describe ABI
metadata. Their presence does not by itself prove that `OwnershipForward`
consumes that metadata as alias, element-identity, or invalidation evidence.
Likewise, runtime helpers that have no supported source lowering remain runtime
capabilities, not proof of a language-level operation route. The array push
fact is produced by a specific builtin-call lowering branch; the 1D
`مصفوفة_حرر` release name maps to a runtime symbol but lacks an ownership
signature, so that public release call is intentionally not authorized by that
fact writer alone.

Existing focused controls are documented in
[`element_borrow_place.rs`](../../tests/element_borrow_place.rs) and
[`srp01_real_world.rs`](../../tests/srp01_real_world.rs). They establish:

- `مصفوفة_أضف` is rejected while a mutable element borrow is live and accepted
  after that borrow's last use on both lowering routes.
- The set/get fixture passes the gate and has runtime output `42` on Legacy and
  Arena, but its `مصفوفة_عين` call and literal initialization calls do not
  produce `Set` facts in the inspected general-call/literal paths.
- `مصفوفة_حرر` produces no artifact on either route; that regression does not
  assert a specific diagnostic or prove that a `Structural` fact was checked.
- `مصفوفة_كبر` is now registered, emits a matched `Structural` fact on both
  routes, and is checked against live element borrows. `مصفوفة_أدرج` and
  `مصفوفة_أزل` are accepted but still lack a matching structural-fact route;
  their acceptance is not evidence of a checked runtime mutation.

The census also sharpens the meaning of the existing `Set` fact: it is attached
to particular lowering branches, not to the runtime symbol globally. In
particular, seeing `shahin_array_set` in MIR is not sufficient to conclude a
corresponding fact exists. On a nested Legacy store, the fact for the inner
`shahin_array_set` names the descriptor temporary returned by
`shahin_array_element_handle`; the fact does not prove that temporary's origin
in the outer array element. On the inspected Arena nested-store arm, lowering
rejects an indexed base instead of emitting the operation.

## 7. Coverage review summary

The following status applies only to the inspected source forms, route branches,
and referenced regressions; it is not a complete census of every compiler or
runtime entry point.

| Operation / source form | Legacy | Arena | Evidence status and existing control |
|---|---|---|---|
| Direct source assignment `array[i] = value` | `Set` fact and `shahin_array_set` | `Set` fact and `shahin_array_set` | Represented and checked for the inspected shape. Existing element-borrow-place tests cover overlap/bounds cases; this does not generalize to other ways of calling the same runtime symbol. |
| Explicit `مصفوفة_عين(array, i, value)` call | Runtime call, no `Set` fact | Runtime call, no `Set` fact | Unrepresented by the indexed-store evaluator. SRP-01 gate/runtime controls show successful behavior, not ownership coverage. |
| Array-literal element initialization | Repeated runtime `shahin_array_set`, no per-element `Set` fact | Same inspected call sequence, no per-element `Set` fact | Unrepresented by the indexed-store evaluator. |
| Projected field write `array[i].field = value` | `element_box` result then projected `Assign`, no element-store fact | `array_get` destination then projected `Assign`, no element-store fact | Unrepresented as an indexed field write on both inspected paths; tests in `p0b_index_lvalue.rs` are runtime behavior controls, not gate-coverage controls. |
| Nested indexed write `array[i][j] = value` | Inner `Set` fact names descriptor temporary; outer lineage absent | Rejected by the inspected store-place resolver | Legacy is represented but partial; Arena is unsupported on this arm. No parity or complete provenance claim. |
| `مصفوفة_أضف` / `shahin_array_push` | `Structural` fact on addressable argument | Same; diagnostic for unaddressable argument | Represented and checked for the recognized call. Existing tests reject a live element borrow and allow mutation after its last use on both routes. |
| `مصفوفة_حرر` / `shahin_array_free` | Runtime mapping/fact writer exists, public ownership authorization absent | Same public fail-closed boundary | Public route is unavailable before artifact emission. Existing test does not prove a release fact reached the gate or pin a diagnostic code. |
| `مصفوفة_كبر` / `shahin_array_grow` | Matched `Structural` fact and runtime behavior | Matched `Structural` fact and runtime behavior | Live-borrow conflict is rejected; growth behavior is exercised on both paths. Backing-buffer handle stability remains bounded by the existing box-handle rule. |
| `مصفوفة_أدرج` / `مصفوفة_أزل` | Calls accepted; no matching `Structural` fact established | Not established by this SRP probe | Public acceptance is not ownership coverage; runtime and gate evidence remain follow-up work. |
| `دور/عكس/رتب` and other runtime/ABI helpers | Not established | Not established | Not yet assessed as public callable lowering paths; runtime implementation alone is insufficient evidence. |

Across these rows, a successful process run or gate `Accept` is not a substitute
for an evidence-coverage assertion. Specifically, `Satisfied` from an empty
element-fact set remains unable to distinguish a complete no-operation case
from an unrepresented write.

## 8. Review conclusion and diagnostic census result

The reviewed baseline establishes concrete checking for selected recorded
operations (`array[i] = value` and recognized push mutation), explicit
fail-closed boundaries for some unsupported/release calls, and unrepresented
writes through general `مصفوفة_عين`, array-literal initialization, and
projected field stores. The opt-in `--dump-array-evidence-census` experiment
now provides bounded visibility into selected candidate calls, existing
element-store facts, and directly rooted projected field stores. A focused
integration test runs the same fixture with and without the option on Legacy
and Arena and confirms the reported gate verdict is identical. The test passed.

The census output is evidence about its own bounded recognition patterns, not
proof that every source mutation was found. In particular, it does not trace
copied/aliased handles, provenance across calls, control-flow joins, intervening
structural mutations, or all runtime/FFI effects. A zero count therefore cannot
be treated as `Not Applicable`, and an unmatched candidate is not itself a
proven ownership violation.

`OwnershipForward` remains the sole authority: census results do not alter
facts, `Satisfied`/`Accept`, or any acceptance/rejection decision. The separate
indexed-store evidence contract still requires review before any evidence
schema or gate change. Unknown operation families remain `not yet assessed`,
and `Not Applicable` must not be inferred from an empty fact vector.

### Banking Core measurement

The fixture was run with `--stop-after mir --dump-gate-report
--dump-array-evidence-census` in both modes. The observed shipping-MIR output
was:

| Measurement | Legacy | Arena |
|---|---:|---:|
| Recognized candidate calls (`mutating_calls`) | 10 | 4 |
| Existing element-store facts | 0 | 0 |
| Matched facts | 0 | 0 |
| Unmatched recognized calls | 10 | 4 |
| Direct `shahin_array_set` candidates | 4 | 4 |
| `shahin_array_element_box` candidates | 6 | 0 |
| Projected field stores detected by the local pattern | 6 | 6 |
| Gate verdict | `Accept` | `Accept` |
| `OGA-ELEMENT-BORROW-CONFLICT` | `Satisfied`, 0 indexed stores checked | `Satisfied`, 0 indexed stores checked |

The four direct-set candidates on each route are consistent with the two
two-element array literal initializations in the fixture; the census reports
them as unmatched because those initialization calls have no corresponding
`MirElementStoreFact`. Legacy reports six `element_box` calls, while Arena
reports none; the same number of projected field stores is found by the
census's local-result pattern on both routes. This is an observed lowering
difference, not evidence that the route-specific MIR has equivalent handle or
alias semantics.

The lowering difference is now confirmed as a behavior mismatch by a focused
dual-route runtime probe. For a two-element aggregate array, the program writes
`42` to element 0's field and reads back that field, its sibling field, and
element 1's field. Legacy printed `42, 7, 2`; Arena printed `1, 7, 2`. Both
gate reports nevertheless accepted with `0 indexed stores checked`. The
existing [`p0b_index_lvalue.rs`](../../tests/p0b_index_lvalue.rs) runtime
controls use the default compiler route and do not pass `--arena`, so they
cannot catch this mismatch. No lvalue or ownership change is authorized by
this measurement; the Arena lvalue semantics must be specified and separately
approved before adding ownership evidence for that route.

**Current re-measurement (2026-11-14, frozen binary `96e67421…`).** The
paragraph above is historical. The current tree already lowers
`array[i].field = value` on Arena through `shahin_array_element_box`, a typed
element handle, and `Assign[Deref, Field]`; the current
[`p0b_index_lvalue.rs`](../../tests/p0b_index_lvalue.rs) also contains
Arena-specific scalar-store and nested-path rejection cells, and all 10 cells
passed in the final #19 suite. A fresh dual-route execution of the original
scalar witness printed `42, 7, 2` on **both** routes, with `Accept` and
`shahin_array_element_box` present in the Arena MIR. The same witness agreed
on five retained frozen binaries (`postrepair`, `postfix24`, `w2_18_fix`,
`w2_19_ast`, `w2_19_final`); no retained binary reproduced `1, 7, 2`. This is
a disagreement with the historical report, not a bisected fix authored by
#22.

A pre-registered boundary matrix (`.temp/regress/w2_22_verify/`) measured:
scalar store `42,7,2` and inclusive-loop witness `47,35,0,2` agree on both
routes; out-of-bounds stores abort on both routes before any program output.
Write-only text-field and nested-path isolation separated the remaining
refusals from the store semantics: Arena compiles a text-field **write** with
`element_box`, but refuses an owned indexed **read** with
`AO-ARENA-INDEX-OWNED-VALUE-CONTEXT`; nested indexed-field writes refuse with
`AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED`. A consuming store followed by a
read of the moved binding is refused on both routes, but Legacy reports
`E30003` while Arena reports a MIR-validation `used after move` diagnostic.
These are independent capability/diagnostic residuals, not a reproduced
semantic divergence between two executed programs. The gate still reports
`0 indexed stores checked` on every executed row; runtime agreement does not
close the ownership-evidence gap or ratify Arena.

These numbers are bounded to the recognized call whitelist and direct local
pattern. `mutating_calls` includes box materialization candidates, so it is
not a count of final source-level writes. The census does not establish a
one-to-one link between each materialization and projected store, and the
unmatched status does not by itself prove a violation. Most importantly, both
gate reports still accept with zero checked indexed-store facts: the diagnostic
option exposes the existing coverage gap but does not close it.
