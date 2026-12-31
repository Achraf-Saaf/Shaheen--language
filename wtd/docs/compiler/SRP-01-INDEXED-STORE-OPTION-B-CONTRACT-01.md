# SRP-01-INDEXED-STORE-OPTION-B-CONTRACT-01

**Status:** PAPER-ONLY bounded contract. No implementation, no MIR schema change, no
`OwnershipForward` rule change, no gate/acceptance behavior change is authorized here.
**Date:** 2026-11-13
**Task:** #21 (Option B). Unblocked by the closure of #20 (MirCfg) / #23 / #24 on 2026-11-13.
**Depends on (measured baselines, all restored byte-exact from checkpoint `8a1e2de8`):**
- [SRP-01-INDEXED-STORE-TRACE-01](./SRP-01-INDEXED-STORE-TRACE-01.md) — the Banking Core trace.
- [SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01](./SRP-01-INDEXED-STORE-EVIDENCE-CONTRACT-01.md) — the evidence bar (§4 identity chain, §6 gate behavior, §7 16-case matrix, §8 acceptance).
- [SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01](./SRP-01-OWNERSHIP-EVIDENCE-INVENTORY-01.md) — the bounded current-channel baseline (§5 route table, §6 effect census, §7 coverage).
- [SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01](./SRP-01-INDEXED-STORE-EVIDENCE-DECISION-01.md) — Option A authorized/implemented/verified (2026-11-10, shadow scope); Option B recorded as the separate unapproved decision.
- [SH-UNIFICATION-01-ONE-PATH-ENGINE-PLAN](./SH-UNIFICATION-01-ONE-PATH-ENGINE-PLAN.md) §6 — owner decision table (D-8 Option B = bounded contract first, no implementation; the three-form separation; the #22 boundary).

**Authority:** `OwnershipForward` remains the sole ownership authority. This contract creates
no second verdict producer and does not authorize OIE.

---

## 0. ملخص تنفيذي (Arabic executive summary)

هذا **عقد ورقي محدود** لـOption B، لا تنفيذ فيه ولا تغيير مخطط أو بوابة. يفصل **أشكال الكتابة
المفهرسة الثلاثة** التي قرّر المالك عدم دمجها، ويبني على مخطط **Option A القائم**
(`ProjectedFieldStoreFact`، ظلّي بلا سلطة حكم، منفّذ ومُتحقَّق 2026-11-10) ولا يعيد اشتقاقه.

- **الشكل 1 — `array[i]=value`:** تُنتج `Set` وتفحصها البوابة للشكل المدعوم. لكن `array[i][j]`
  (legacy: واصف مؤقت بلا نسب خارجي / arena: ‏`UNNAMEABLE`)، و`مصفوفة_عين`، وتهيئة الحرفية بلا `Set`.
- **الشكل 2 — `array[i].field=value`:** لا سلسلة إثبات مكتملة على المسارين؛ ‏`0 indexed stores
  checked` = ‏`Satisfied` أجوف عند `ownership_gate.rs:5933` (تخطي الدوال بلا وقائع ولا استعارات).
- **الشكل 3 — الطفرات البنيوية:** تغطية جزئية (`push` و`كبر` مفحوصان،
  `free` fail-closed، و`أدرج/أزل` مقبولان دون وقائع بنيوية)؛ صلاحية العلاقة بعد
  النمو/الإدراج/الإزالة وإعادة التخصيص ما زالت محدودة بما يثبته النموذج.

**قاعدة Option B الحاكمة:** عملية مُدرَكة لكن غير مُثبتة ⇒ **`Unavailable`** لا `Satisfied` أجوف؛
و`Not Applicable` لا تُستنتج من مجموعة وقائع فارغة بل من إحصاء عمليات مكتمل. هذا **يغيّر أحكام
القبول**، لذا أثره على المدونة **يُقاس ولا يُخمَّن**.

**حد صريح:** اختلاف سلوك Arena lvalue ‏(`42,7,2` مقابل `1,7,2`) **ليس ضمن Option B** — هو Finding
مستقل #22؛ إصلاح provenance لا يصلح سلوك البرنامج تلقائياً. لا تنفيذ ولا تغيير مخطط/بوابة قبل
تصريح منفصل. #18/#19/#22 تبقى ممنوعة بـ#21.

---

## 1. Purpose and decision boundary

Option A (DECISION-01 §6) already emits a distinct `ProjectedFieldStoreFact` from both lowerers
and reconciles it **independently** in an opt-in shadow reporter (`--dump-projected-store-shadow`)
that contributes **nothing** to the ownership verdict. Option A proved *bounded identity*
(unique producer → unique final store) for a supported shape; it explicitly did **not** prove
borrow-conflict, bounds, layout, allocation provenance, lazy box installation, or full
alias/interprocedural effects, and it did **not** increment an authoritative checked counter.

**Option B is the separate decision to let the gate *consume* evidence and change verdicts.**
Its defining consequence (DECISION-01 §3, CONTRACT-01 §6.3): a recognized-but-unproven
applicable operation becomes `Unavailable` instead of a vacuous `Satisfied`. Because that
converts some current `Accept`s into `Unavailable`/`Reject`, the corpus acceptance delta is
**unmeasured and must not be guessed** (DECISION-01 §3; CONTRACT-01 §9).

This contract:
1. Separates the **three indexed-write forms** the owner mandated must never be merged (§2).
2. States, per form, the measured current evidence state and what Option B consumption requires (§4).
3. Builds on the Option A schema rather than re-deriving it (§3, §5).
4. Defines the fail-closed/census rules that close the hollow-`Satisfied` gap (§4.5).
5. Specifies the adversarial matrix (§6) and the pre-registered corpus-delta measurement (§7).
6. Fixes the explicit #22 boundary (§8) and the acceptance bar for any future implementation (§9).

It does **not** decide the concrete Rust representation, define a new language ownership rule,
approve any behavior change, claim every array write is currently unsafe, or authorize OIE.

---

## 2. The three indexed-write forms (owner-mandated separation)

The owner's decision (plan §6.ب; task #21) requires three distinct findings. They are separated
here because they have **different lowering shapes, different evidence gaps, and different
closure criteria**; merging them would hide a gap behind a checked neighbor. All baseline facts
below are measured in INVENTORY-01 §5–§7 and TRACE-01; none is re-measured by this paper.

### 2.1 Form 1 — direct whole-element store `array[i] = value`

| Sub-shape | Legacy (measured) | Arena (measured) | Gate consumer today |
|---|---|---|---|
| `array[i] = value` (inspected assignment branch) | appends `MirElementStoreFact::Set`, emits `shahin_array_set` | same | `evaluate_element_store` checks the reachable `Set` fact vs the call, known constant bounds, live element-borrow overlap |
| Nested `array[i][j] = value` | inner `Set` fact names the **descriptor temporary** from `shahin_array_element_handle` + inner index; **outer array/index lineage absent** | inspected direct-store arm cannot name an indexed base ⇒ `AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE` (no store emitted) | Legacy fact is **partial** (no outer provenance); Arena unsupported on this arm |
| Explicit `مصفوفة_عين(array,i,value)` call | runtime `shahin_array_set`, **no `Set` fact** | same | no candidate fact ⇒ not checked |
| Array-literal element initialization | `shahin_array_new` + one `shahin_array_set` per element, **no per-element `Set` fact** | same | not represented |

**Key distinction (INVENTORY-01 §6, TRACE-01):** the `Set` fact is attached to a *lowering
branch*, not to the runtime symbol globally. Seeing `shahin_array_set` in MIR does **not** imply
a fact exists. "0 indexed stores checked" on `banking_core.sha` was measured because all its
writes are the *projected* shape (Form 2), **not** a general claim that `array[i]=value` is
unchecked.

### 2.2 Form 2 — projected field store `array[i].field = value`

| Route | Lowering shape (measured) | Evidence |
|---|---|---|
| Legacy | `shahin_array_element_box` → handle local, then `Assign` to `[Field]`/`[Deref,Field]` rooted at the handle | **no** `MirElementStoreFact` linking array/index → handle → final store |
| Arena | `shahin_array_get` → destination local, then field-projected `Assign` rooted at that local | **no** element-store fact; distinct MIR shape, **not** equivalent provenance |

The gate's element-store evaluator iterates `func.element_store_facts` only. The current
hollow-`Satisfied` anchor is **`src/ownership_gate.rs:5933`**:

```rust
for func in mir_functions {
    if func.element_store_facts.is_empty() && func.borrows.is_empty() {
        continue;            // a Form-2-only function is skipped entirely
    }
    ...
}
```

A function whose only indexed writes are Form 2 produces neither element-store facts nor
borrows, so it is skipped ⇒ `checked = 0`, `gaps = 0` ⇒ `OGA-ELEMENT-BORROW-CONFLICT` reports
`Satisfied` (TRACE-01 reproduced `verdict=Accept`, `0 indexed stores checked`,
`element_store_facts: []`). **This is a vacuous result, not ownership validation.** Option A's
shadow reporter already recognizes and reconciles this shape *without* verdict authority;
Option B is what would give the gate consumption authority over it.

### 2.3 Form 3 — structural mutation

| Operation | Measured evidence state (INVENTORY-01 §6/§7) |
|---|---|
| `مصفوفة_أضف` / `shahin_array_push` | `Structural` fact on addressable arg0 (both routes); evaluator recognizes the symbol and checks live element-borrow overlap; positive/negative NLL controls exist. `shahin_array_push_move` ABI has **no** established public fact route. Unaddressable Arena operand ⇒ `AO-ARENA-ELEMENT-MUTATION-PLACE`. |
| `مصفوفة_حرر` / `shahin_array_free` | runtime mapping + conditional `Structural` writer exist, but the builtin ownership signature is **deliberately absent** ⇒ public call **fail-closed before artifact** on both routes. Existing regression asserts no artifact but does **not** pin the diagnostic or prove a release fact reached the evaluator. |
| `مصفوفة_كبر` / `shahin_array_grow` | Registered on both routes with a matched `Structural` fact; the gate checks live element-borrow overlap. Runtime evidence covers preservation, zeroed slots, and no shrink. This does not prove direct backing-buffer handle stability. |
| `مصفوفة_أدرج` / `مصفوفة_أزل` | Public lowering/runtime calls are accepted, but no matching `Structural` fact/gate route is established; not proven covered. |
| `دور/عكس/رتب` (rotate/reverse/sort), `copy_in`, `replace_move`, `take`, `remove_drop` | Runtime/ABI may exist; no complete public lowering/fact/gate route is established ⇒ not proven covered. |
| 2D `array2d_get/set/free` | Separate `element2d_*` facts and release-token checks are covered by B20/B21 on both routes; these operations are not part of the 1D indexed-store census. |

**The Form-3 gap is relational, not just per-call:** even where a call is checked (push), the
**validity of an existing element/handle relationship after growth/insert/remove/realloc is not
represented**. Growth can replace backing storage; insert/remove/reorder can change
index-to-element correspondence (INVENTORY-01 §6). A checked push does not prove a previously
created handle still denotes the same live element afterward.

---

## 3. What Option A already provides (build on it, do not re-derive)

Option B consumption MUST reuse the Option A machinery (DECISION-01 §6) rather than invent a
parallel schema:

- **Record:** `ProjectedFieldStoreFact` emitted by both lowerers (not a mislabeled
  `MirElementStoreFact::Set` on the handle producer).
- **Independent reconciliation:** the reporter resolves a *unique* producer defining the handle
  and a *unique* final `Assign` with the exact handle root and ordered field path across the
  whole shipping function. Lowering block/statement coordinates are **breadcrumbs only** (a
  pass was measured merging a loop store across blocks); an ambiguous match is `unavailable`,
  never selected by proximity; duplicate records cannot certify the same store twice.
- **Bounded supported shape:** `shahin_array_element_box` from a simple, addressable,
  non-element-derived container; an integer constant or simple copied index; `[Field]` or
  `[Deref, Field]`. Dominance + a finite CFG walk check the producer→store interval.
- **Named gaps → `unavailable`:** handle/container/index redefinition, handle uses/escapes,
  alias writes, unknown calls, unsupported control flow, in-window cycles, store repetition
  without a fresh producer. Only the explicitly modeled `shahin_array_get` value read is admitted
  as an intervening call; the box-materialization producer is **not** treated as pure.
- **Counters (exact units):** `facts = validated + unavailable`; `derived_sites`, `orphan_sites`,
  `orphan_facts` are separate views, never summed as unique source operations.
  `scope=bounded-identity-only` is printed explicitly. **`validated` ≠ `Proven Safe`.**

Option B's job is to turn this *shadow identity* result into a *gate-consumed evidence* result
with the additional safety obligations of CONTRACT-01 §4–§5 (borrow conflict, bounds, temporal
validity, effects), and to fail closed where identity or safety cannot be proved.

---

## 4. Option B gate-consumption contract (per form)

### 4.1 Normative outcomes (CONTRACT-01 §2, unchanged)

`Proven Safe` / `Proven Violation` / `Unavailable` / `Not Applicable` keep their CONTRACT-01 §2
meanings. `Not Applicable` is an applicability result from a **completeness-aware census**, never
a synonym for `Proven Safe` and never inferred from an empty fact vector. The display label
`Satisfied` produced only because zero facts were found is **insufficient** and is the defect
Option B closes.

### 4.2 Form 1 consumption

- The established `array[i]=value` `Set` route **remains correctly tied to its actual
  `shahin_array_set`** (CONTRACT-01 §7 case 16). Option B applies **no** projected-field inference
  to it.
- A nested `array[i][j]` whose inner `Set` fact names only a descriptor temporary is **not**
  `Proven Safe` for the outer element: the outer `(container,index)` lineage is an unproved link
  ⇒ `Unavailable` (CONTRACT-01 §5.2). The Arena `UNNAMEABLE` arm is a documented unsupported
  lowering diagnostic, **not** a checked store and **not** a silent cross-route borrow.
- `مصفوفة_عين` and literal-initialization `shahin_array_set` calls that record no `Set` fact are
  **applicable candidates with no evidence** ⇒ `Unavailable` under Option B (today they are
  invisible). Whether they are instead brought into the `Set` fact route is an implementation
  choice for the separately authorized proposal, not decided here.

### 4.3 Form 2 consumption

- The gate consumes the Option A `ProjectedFieldStoreFact` reconciliation. A Form-2 write is
  `Proven Safe` only if the **full CONTRACT-01 §4 identity chain** (operation, container, index,
  element, handle+provenance, ordered field path, final write, temporal validity) is validated
  **and** the §5 borrow/bounds/effect obligations hold.
- Any missing/malformed/ambiguous/unconsumed link, or any unmodeled intervening effect, ⇒
  `Unavailable` (never an assumed pass). A proven live-borrow conflict or proven invalid handle
  ⇒ `Proven Violation` (Reject).
- The two routes' distinct MIR shapes (`element_box` vs `array_get`) are **not** equivalent
  provenance; each route must independently satisfy the contract or report its limitation
  (CONTRACT-01 §6.8). No cross-route evidence borrowing.

### 4.4 Form 3 consumption

- Each structural operation that can replace/move/remove/resize/free/reorder an element or
  invalidate a handle needs an **explicit effect model** (CONTRACT-01 §5.2; §8.4). Recognized
  push/free keep their current checks; Option B does not weaken them.
- An intervening structural mutation between handle creation and a Form-2 store invalidates the
  provenance **unless stability is proved**; an invalidated handle is `Proven Violation` when
  proven, otherwise `Unavailable` (CONTRACT-01 §7 case 9).
- Growth is a registered, checked structural call; its current proof does not cover every
  handle form across backing-buffer relocation. Insertion/removal are accepted but have no
  matching structural-fact writer, so they remain **unproven**, not `Proven Safe`. Rotate,
  reverse, sort, `push_move`, and the 2D family still have no established complete public
  route; an unsupported-call rejection is not evidence of a checked mutation.
- The **relational validity** of a handle/element across growth/insert/remove/realloc is a
  first-class obligation: a per-call check alone does not discharge it.

### 4.5 Fail-closed and census rules (closing the hollow `Satisfied`)

1. **Discover and reconcile** a completeness-aware census of relevant MIR operations against the
   evidence the evaluator consumes (CONTRACT-01 §6.1). Every applicable candidate has exactly the
   required evidence or an explicit unsupported/unavailable reason.
2. **Fail closed:** an applicable operation with missing/malformed/unconsumed evidence is
   `Unavailable`, not `Satisfied` (CONTRACT-01 §6.3). Concretely, the `ownership_gate.rs:5933`
   empty-skip must not silently discharge a function that a census shows contains applicable
   Form-1/2/3 operations.
3. **No safety from empty collections:** `Not Applicable` only if the census is complete for the
   relevant compiled program and its supported lowering paths; otherwise `Unavailable`
   (CONTRACT-01 §6.4).
4. **Honest counters:** distinguish candidates discovered, records validated, operations proven
   safe, violations, unavailable operations, orphan evidence. No counter is named "checked"
   unless its documented unit was actually evaluated (CONTRACT-01 §6.5). The current
   `indexed stores checked` unit (reachable recorded facts) must not be presented as a count of
   all source indexed writes.
5. **One authority, one outcome:** only `OwnershipForward` combines evidence and decides;
   supporting analyses (incl. the Option A reporter and the array-evidence census) contribute
   evidence, never an independent acceptance (CONTRACT-01 §6.6).
6. **Stable diagnostics:** report obligation, evidence state, candidate location, the
   missing/contradictory link, and whether the gate rejected or could not decide. `Unavailable`
   is **not** described as proof the program is unsafe (CONTRACT-01 §6.7).
7. **No silent compatibility fallback:** each route produces contract evidence or reports
   `Unavailable`/a documented unsupported diagnostic (CONTRACT-01 §6.8).

---

## 5. Evidence schema linkage (extends Option A, no new authority)

A future implementation proposal must supply a concrete schema that **extends** the Option A
`ProjectedFieldStoreFact` with the CONTRACT-01 §4 chain and §5 temporal/effect states, including:
stable operation IDs; producer and consumer anchors; container/index/handle identity; ordered
field path; temporal validity; explicit unknown/effect states; and a per-level identity edge for
nested containers (CONTRACT-01 §5.2). **Schema presence alone is not proof** — the authority must
independently validate consistency (CONTRACT-01 §8.2). This contract does not fix the Rust
representation; it fixes the *links that must exist and be independently validated*.

For Form 3, the schema must additionally carry an **effect/lifetime model** for every runtime
call/intrinsic that may mutate, invalidate, retain, or release a container or element handle
(CONTRACT-01 §8.4), and a **relationship-validity** state across structural mutation.

---

## 6. Adversarial / negative validation matrix (per form)

These are **specification cases, not tests added or run by this contract**. They extend
CONTRACT-01 §7 (16 cases) with the three-form separation. Every test must assert evidence
completeness and the reported outcome, not only process exit status; a deliberately
broken/missing record must fail its expected outcome even if runtime output happens to be correct.

| # | Form | Case | Required challenge | Expected outcome |
|---|---|---|---|---|
| B1 | 1 | Direct `Set` control | established `array[i]=value` route | stays tied to its actual `shahin_array_set`; no projected-field inference applied |
| B2 | 1 | Nested `array[i][j]`, Legacy | inner `Set` names descriptor temporary; outer lineage removed | `Unavailable` (outer provenance unproved), never `Proven Safe` |
| B3 | 1 | Nested `array[i][j]`, Arena | indexed base unnameable | documented unsupported lowering diagnostic; not a checked store; no cross-route borrow |
| B4 | 1 | `مصفوفة_عين` / literal init | runtime `shahin_array_set` with no `Set` fact | applicable candidate, no evidence ⇒ `Unavailable` (not invisible, not `Proven Safe`) |
| B5 | 2 | Live borrow, same element | borrow identity+liveness overlap the projected write | `Proven Violation`; Reject |
| B6 | 2 | Live borrow, different element | distinct statically known indices, no aliasing structural effect | `Proven Safe` only if disjointness+handle provenance proved; else `Unavailable` |
| B7 | 2 | Borrow ends before write | NLL proves final borrow use precedes write on every path | `Proven Safe` if rest of chain complete |
| B8 | 2 | Constant vs dynamic index | identity preserved; proven-equal / proven-disjoint / unknown relations | safe/violation only for proved relations; unknown ⇒ conservative conflict or `Unavailable` per rule |
| B9 | 2 | Multiple field projections | nested ordered path; truncated/mismatched path | safe/violation only on complete ordered match; else `Unavailable` |
| B10 | 2 | Handle copy/move/call/escape | alias/transfer/param-return mapping/effects | safe only with modeled lineage/effects; unsupported escape/call ⇒ `Unavailable`; proven invalid use ⇒ violation |
| B11 | 2 | Multiple writes through one handle | each write unique location, shared verified provenance | every write independently checked; an omitted write ⇒ coverage `Unavailable` |
| B12 | 2 | Missing/malformed/forged/orphan provenance | remove/alter each link; wrong array/index/handle; duplicate/orphan fact | `Unavailable` or proven contradiction; never `Proven Safe` |
| B13 | 2 | Control-flow join | same/different element, or omit/mutate handle on one arm | safe only for all-path equivalent provenance; disagreement/missing arm ⇒ `Unavailable` (or violation if proven) |
| B14 | 2 | Loop-carried handle/index | reassigned across iterations; zero/one/repeated | safe only with sound fixed-point proof; else `Unavailable` |
| B15 | 2/3 | Structural mutation before write | insert/remove/replace/grow/free/unknown mutating call between handle and store | safe only if stability proved; invalidated handle ⇒ `Proven Violation` when proven, else `Unavailable` |
| B16 | 3 | Push while element borrow live / after last use | recognized `Structural` push | Reject while live; Accept after last use (both routes) — current behavior preserved, not weakened |
| B17 | 3 | Public `مصفوفة_حرر` | release call, no ownership signature | fail-closed before artifact; diagnostic pinned; not a proven gate check |
| B18 | 3 | `كبر` and live element borrow | registered growth call with a live element borrow | Reject when the structural fact reaches the gate; Arena may refuse earlier in semantic analysis |
| B19 | 3 | Relationship validity across growth/realloc | handle created, container grown, then Form-2 store | Boxed-element handle stability is modeled; direct backing-buffer handles remain outside that proof |
| B20 | all | Legacy/Arena parity | equivalent semantic cases through both routes | each route independently satisfies the contract or reports its limitation; no silent cross-route assumption |
| B21 | all | No applicable operation | complete census shows no relevant operation | `Not Applicable`, not a vacuous `Proven Safe` |
| B22 | all | Hollow-skip closure | function with only Form-2 writes (no facts, no borrows) | census detects applicable candidates ⇒ not silently `Satisfied`; `Unavailable`/violation per evidence |

Positive and negative controls are both required. The Option A adversarial set
(DECISION-01 "Adversarial controls", `tests/srp01_real_world.rs::shadow_review`, 20 functions)
is the identity-machinery baseline; Option B adds the **safety-outcome** and **verdict-change**
controls above, which Option A explicitly did not prove.

---

## 7. Corpus acceptance-delta measurement plan (pre-registered, no guessing)

Because Option B changes verdicts, its corpus impact MUST be measured before any activation
(CONTRACT-01 §8.7; DECISION-01 §3). The plan is pre-registered here; **no number below is
measured yet**.

1. **Freeze** the hypothesis and thresholds before measuring (project pre-registration
   discipline). Baseline = the current frozen chain: G2 137/9/0 (ownership RUN), G3 145/1,
   Observable 16/107/23, suite 258 targets / 4415 passed / 17 red baseline.
2. **Shadow-first:** run the Option B consumption logic in a **non-authoritative** mode over the
   146-program corpus × both routes, recording per-program: candidates discovered, validated,
   proven-safe, violations, unavailable, orphans — **without** changing the gate verdict.
3. **Classify every verdict delta** (`Accept→Unavailable`, `Accept→Reject`, etc.) by form
   (1/2/3) and by named reason. A new rejection of a previously accepted program must be
   classified (borrow/bounds/provenance/effect) and **presented to the owner before activation**
   (D-8 M3 discipline; CONTRACT-01 §9).
4. **No weakened expected outcomes, no suppressed diagnostics.** The 17-name suite red baseline
   and G2/G3 byte-identity are tripwires; any drift stops the slice.
5. **Report** candidate count, matched evidence, validated operations, proven-safe operations,
   violations, unavailable cases, orphan records — separately, never summed as unique source
   operations (CONTRACT-01 §8.6).
6. **Reach caveat:** among the 123 canonical corpus programs per route reaching the gate, the
   bounded inventory recognizes **zero** Form-2 sites (DECISION-01 §6); the other 23 stop before
   the gate. So G2/G3 do **not** exercise the positive Form-2 path on this corpus and cannot
   substitute for the banking/probe cells. The corpus delta may be small or zero on the canonical
   146; that is a measured result, not evidence of language-wide coverage.

---

## 8. Explicit boundary: #22 Arena lvalue semantics is NOT Option B

The owner split the Arena lvalue behavior difference into a **separate finding #22** (plan §6;
task #22). Measured (INVENTORY-01 §8 "Banking Core measurement"): for a two-element aggregate
array, writing `42` to element 0's field and reading back that field, its sibling, and element 1's
field, **Legacy printed `42, 7, 2`; Arena printed `1, 7, 2`** — both gate reports `Accept` with
`0 indexed stores checked`. The existing `p0b_index_lvalue.rs` controls use the default route and
do not pass `--arena`, so they cannot catch this mismatch.

This is a **semantic-parity / correctness** problem (Arena lvalue lowering), **not** an
evidence-coverage gap. **A provenance fix (Option B) does not fix program behavior.** Option B
must not be used to paper over #22, and #22 must not be merged into Option B. The Arena lvalue
semantics must be specified and separately approved before adding ownership evidence for that
route (INVENTORY-01 §8). #22 remains blocked by #21 and is closed by its own criteria.

---

## 9. Acceptance criteria for a future implementation proposal (separate authorization)

An implementation proposal may be reviewed only after it supplies (CONTRACT-01 §8, extended):

1. The operation census and coverage inventory (CONTRACT-01 §3), with source→MIR correspondence
   for Legacy and Arena, **per form** (§2).
2. A concrete MIR evidence schema extending Option A `ProjectedFieldStoreFact` with the §4 chain
   and §5 temporal/effect states; independent authority validation, not a lowering-supplied label.
3. A specified, terminating algorithm for reaching definitions, alias propagation, control-flow
   joins, and loops, conservative when a result cannot be established (the #24 entry-IN join
   repair is the precedent for sound entry/backedge handling).
4. An explicit effect/lifetime model for all runtime calls/intrinsics that may mutate, invalidate,
   retain, or release a container or element handle (Form 3), including relationship validity
   across growth/insert/remove/realloc.
5. Tests for every applicable row in §6 and CONTRACT-01 §7, including malformed evidence,
   unmatched candidates, and the zero-operation `Not Applicable` control.
6. A report distinguishing candidate count, matched evidence, validated operations, proven-safe
   operations, violations, unavailable cases, orphan records.
7. Corpus measurements for acceptance changes, new rejections, and unavailable verdicts (§7),
   with no weakened expected outcomes or suppressed diagnostics.
8. No claim of memory safety, overall compiler safety, or production readiness based solely on
   these tests.

**No implementation, schema change, or gate change occurs before this proposal is separately
authorized.** This contract is the bounded paper deliverable of #21; it is not that authorization.

---

## 10. Non-goals and claim limits (binding)

- This contract changes **no** compiler, MIR schema, gate, ownership rule, runtime, or test.
- It does **not** claim every array write is currently unsafe; it claims the *evidence coverage*
  is incomplete for the named forms, which is a different statement (owner correction:
  "zero ownership errors" ≠ "completeness of ownership coverage").
- `Unavailable` is **not** proof a program is unsafe; it is proof the gate could not decide.
- G2 137/9/0 is ownership **RUN** (semantic axis); it does not prove ownership parity.
  Zero observed contract drift ≠ coverage completeness (no census). 23 NOT-OBSERVED = evidence
  not obtained (pre-gate failure), not agreement.
- The Option A `validated` counter is bounded identity, **not** `Proven Safe`; Option B's
  `Proven Safe` requires the full §4/§5 chain plus safety obligations.
- SRP-01 is not a safety certificate. The green suite is a no-regression comparison; the 17
  baseline reds are unresolved by this slice.
- #18 (W2 dblfree split), #19 (ast.sha lowering completeness), #22 (Arena lvalue parity) remain
  **independent** findings blocked by #21; none is merged into Option B.