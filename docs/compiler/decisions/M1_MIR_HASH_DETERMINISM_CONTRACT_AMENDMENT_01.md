# M1 MIR Hash Determinism Contract — Amendment 01

**Status:** PROPOSED — awaiting ratification
**Revision:** 01.1 — see §11. The first draft diagnosed only one of **two**
independent sources of nondeterminism. The correction is material and is
recorded here rather than silently folded in.
**Raised by:** ORDER M1-B1-CLOSURE-02, clause B1-F4, requirement 7
**Applies to:** the `mir_hash` / `mir_opt_hash` fields of `DeterminismReport`
**Ratified artefacts affected:** none
**Status of B.1:** OPEN

---

## 1. Purpose and boundary

B1-F4 established that the MIR evidence used by B.1 is not reproducible for all
programs. This document proposes the replacement hash representation, states
exactly what it does and does not change, and sets the acceptance criteria that
any implementation must satisfy.

This amendment **changes a contract**. It is presented separately, and before
implementation, so that the change to certification semantics is explicit and
reviewable rather than silent.

This amendment does **not** touch:

* the certification gate (`src/certification.rs`, `src/certification_tests.rs`);
* the golden suites (`src/golden_programs.rs`) or any golden baseline;
* `M1-R2.patch` or any other ratified artefact;
* the semantics of any lowering path, including the M1-B1-FIX-01 return-type
  derivation.

---

## 2. The current contract, as implemented

`DeterminismReport.mir_hash` and `.mir_opt_hash` are defined by a
structural `Debug` rendering:

```rust
// src/determinism.rs:77
let mir_hash = hash_str(&format!("{:?}", mir_functions));

// src/determinism.rs:100   (over the optimised clone)
hash_str(&format!("{:?}", opt_funcs))
```

`MirFunction` carries `#[derive(Debug, Clone)]` (`src/mir.rs:507`). The contract
is therefore, in substance:

> `mir_hash` is the hash of the derived `Debug` text of `Vec<MirFunction>`.

This was never stated as an intentional contract. It is an *incidental*
serialization, and it carries no rule for collections whose iteration order is
not defined by the type.

---

## 3. Root cause

### 3.1 Static census

Walking the field-type graph transitively from `MirFunction` across all
213 source files in `src/` (script: `b1/f4_census.py`) yields:

| Quantity | Value |
|---|---|
| Local types reachable from `MirFunction` | 26 |
| Unordered collections among them | **1** |
| Ordered collections among them | 0 |

The single offender:

| Owner | Field | Type | Location |
|---|---|---|---|
| `MirFunction` | `method_origins` | `HashMap<BlockId, MethodOrigin>` | `src/mir.rs:553` (M1/FIX tree); `src/mir.rs:541` (HEAD) |

`BlockId` is `pub type BlockId = usize;` (`src/mir.rs:14`).

`std::collections::HashMap` uses `RandomState`, seeded per process. Its
`Debug` rendering therefore emits entries in an order that varies between
executions of the same binary on the same input.

`MoveData::place_map` (`src/mir.rs:838`) is also a `HashMap`, but `MoveData` is
**not** reachable from `MirFunction` and cannot influence the hash. The
liveness-analysis `HashSet`s likewise are not struct fields of any reachable
type. The census is deliberately an over-approximation of the reachable set so
that under-reach cannot conceal an offender.

### 3.2 This is a functional defect, not only an evidence defect

`method_origins` is not merely hashed; it is **iterated to produce output**:

```rust
// src/arena_to_mir.rs:1739
let origins: Vec<(BlockId, MethodOrigin)> = mir_fn.method_origins.iter()
    .map(|(k, v)| (*k, v.clone()))
    .collect();

// ... inside the loop over `origins`:
functions.push(concrete_fn);            // src/arena_to_mir.rs:1789
errors.push(...);                        // src/arena_to_mir.rs:1791
```

Each iteration resolves independently from its own `block_id`, so the
**set** of emitted functions is deterministic. The **order** in which they are
pushed into `functions` is not. The result is a `Vec<MirFunction>` whose
element order varies between processes, which propagates to the `Debug` text
and onward to the emitted LLVM IR function order.

Observed consequence, over the 174-program B.1 corpus:

| Program | Unstable stages |
|---|---|
| `G-063` | `mir`, `mir_opt`, `llvm_ir` |
| `G-096` | `mir`, `mir_opt`, `llvm_ir` |

2 / 174. Front-end stages (`input`, `ast`, `normast`, `semantic`) are stable for
all 174. The instability is present on **HEAD, M1 and FIX-01 alike** — it
predates M1 and was not introduced by it.

One consumer is order-independent by construction and needs no change:
`src/mir_to_ir.rs:154` uses `.values().all(..)`, which is commutative.

---

## 4. Why the existing determinism test does not catch this

```rust
// src/determinism.rs:155-167
#[test]
fn test_determinism_identical_runs() {
    let runs: usize = std::env::var("DETERMINISM_ITERATIONS")
        .ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    let first = run_determinism_pipeline(TEST_PROGRAM);
    for _i in 1..runs {
        let next = run_determinism_pipeline(TEST_PROGRAM);
        assert_reports_equal(&first, &next);
    }
}
```

Two independent reasons it is blind:

1. `TEST_PROGRAM` (`src/determinism.rs:138`) is not generic, so it produces no
   `MethodOrigin::TraitBound` entries and `method_origins` never reaches two
   entries. With 0 or 1 entries there is no order to vary.
2. All 20 iterations run **inside one process**. `RandomState` is seeded per
   process, so a defect that varies only *between* processes is out of its
   reach by construction.

The same in-process limitation applies to `assert_reports_equal`
(`src/determinism.rs:124`), `src/main.rs:155` and `src/bin/xtask.rs:1354`.

`src/arena_to_mir.rs:5500-5501` documents the invariant from the other side —
`assert!(f.method_origins.is_empty(), "No method_origins expected for
non-generic code")` — which is the same blind spot seen from the arena side.

---

## 5. Proposed contract

**Change one field's collection type so that the canonical order is a property
of the type rather than a property of a serializer.**

```rust
// src/mir.rs
- pub method_origins: HashMap<BlockId, MethodOrigin>,
+ pub method_origins: BTreeMap<BlockId, MethodOrigin>,
```

and the three construction sites (`src/arena_to_mir.rs:2437`, `:3818`;
`src/mir.rs:636`, plus `src/alias_analysis.rs:137,182`,
`src/mir_canonicalize.rs:596`, `src/mir_cfg.rs:374`) to
`BTreeMap::new()` / equivalent.

The amended contract becomes:

> `mir_hash` is the hash of the derived `Debug` text of `Vec<MirFunction>`,
> in which every map is ordered by its key. Block identity is the canonical
> order, because basic-block order is already semantically meaningful in MIR
> (`blocks`, `entry`, `return_block`).

`BTreeMap`'s `Debug` rendering has the same shape as `HashMap`'s
(`{k: v, k2: v2}`), which yields the invariance property in §6.

### Why this representation, and not a canonical serializer

The alternative considered was a hand-written canonical serializer
(`fn canonical_repr(&self) -> String`) that sorts maps, hashed in place of the
`Debug` text. It is rejected because:

* It fixes only the *hash*. `patch_trait_bound_calls` would still emit
  materialized functions in arbitrary order — the functional half of §3.2
  would remain.
* It creates a second representation of MIR that must be kept in step with the
  first. That is precisely the failure mode that let a `HashMap` reach a hash
  unnoticed.
* It leaves every future consumer of `Debug` exposed.

Making the field ordered fixes the hash, the emitted function order, the
emitted IR order, and any future consumer, by one change, with no second
authority and no parallel serializer.

---

## 6. Invariance and non-weakening

**Content is preserved in full.** No entry is dropped, summarised, or
defaulted. `method_origins` remains a complete `BlockId -> MethodOrigin`
mapping. Requirement: do not weaken the hash by omitting content — satisfied.

**Every previously-deterministic program keeps its exact hash.** For a map of
0 or 1 entries the `Debug` text is byte-identical between `HashMap` and
`BTreeMap`, and ordering cannot vary. Since the 172 hash-reproducible programs
of the corpus were stable precisely because their maps were small, their
`mir_hash` values are unchanged by this amendment.

**Only the 2 programs that had no stable value gain one.** `G-063` and `G-096`
have no prior value to preserve; under this contract they acquire a stable one.
No previously-meaningful evidence is invalidated.

---

## 7. Blast radius

Consumers of the exact hash values:

| Consumer | Location | Effect |
|---|---|---|
| `build_fingerprint.rs` | `:20-21`, `:49-50` | build identity changes; becomes reproducible (improvement) |
| `certification_center/mod.rs` | `:43-44`, `:121-122`, `:176-177` | display only, truncated to 8 chars |
| `bin/xtask.rs` | `:1344-1345`, `:1354` | display + in-process compare; compare becomes meaningful |
| `main.rs` | `:155` | in-process compare; unchanged semantics |
| `determinism.rs` | `:124-132` | equality assertion; unchanged semantics |

**No golden baseline depends on these values.** Verified mechanically
(`b1/f4_blast.py`):

* Files under `tests/golden/` embedding a `mir`/`mir_opt`/`ir` hash value: **0**.
* The `mir` golden layer asserts `expected.mir.json`, which is produced by
  `to_json()`, not by `Debug`. `to_json()` does not serialise
  `method_origins`, so that layer is unaffected.
* The `llvm` layer compares `expected.ll`; `expected.ll` is present for **0 of
  15** cases, so that layer currently compares nothing.

Consequently this amendment requires **no golden regeneration**, and none is
authorised by it.

---

## 8. Acceptance criteria

An implementation of this amendment is acceptable only if all hold:

1. `cargo test` on the golden and certification suites passes with **no
   baseline regenerated and no baseline file modified**.
2. Repeated independent executions of the same candidate over the full
   174-program corpus produce identical `mir`, `mir_opt` and `llvm_ir` hashes —
   5 passes, 0 unstable programs.
3. `G-063` and `G-096` are stable under the same repetition, on HEAD, on the M1
   candidate, and on the amended candidate.
4. The set of `method_origins` entries per `MirFunction` is unchanged before
   and after; only the order differs.
5. No golden baseline file, gate file, or ratified artefact is modified.
6. A regression test exists whose failure would detect reintroduction of an
   unordered collection into the hashed value. It must use a program that
   produces **at least two** `method_origins` entries, so that it does not
   repeat the blindness of §4.

---

## 9. Out of scope

* The certification gate's structural blindness (B1-F3) — not touched here.
* The fact that `src/determinism.rs:103` hands `mir_to_ir` a **fresh, empty**
  `SemanticArena::new()` while `src/main.rs:904` passes the real `sema`, so
  certification generates `llvm_ir` against an arena that never saw the
  program's types. This is reported as a separate finding and is deliberately
  **not** fixed by this amendment; fixing it would alter what `llvm_ir_hash`
  means, which is a further contract question.
* `lower_struct_method`, which M1 already populates and which the M1-B1-FIX-01
  patch mirrors byte-for-byte, but which no available program exercises.

---

## 10. Implementation boundary

Only the following may change:

* `src/mir.rs` — the `method_origins` field type and its `new()`;
* the construction sites listed in §5;
* `src/ast_to_mir.rs` — the emission loop at `:551-556` and the snapshot at
  `:439-443`, per §11.4;
* any addition required by acceptance criterion 6.

No other production file may be modified. In particular `src/determinism.rs`
keeps hashing `format!("{:?}", ..)`; the contract is made canonical by the
type and by the emission order, not by the hashing site.

---

## 11. Correction (revision 01.1) — a second, independent source

### 11.1 What the first draft got wrong

§3.1 anchored the census on `MirFunction` as a *type* and enumerated the
collections reachable through its fields. That is sound for what it measured,
but it is the wrong anchor for the contract, because the hashed value is
`Vec<MirFunction>` — a **sequence**. A sequence has two order axes:

| Axis | Question | Covered by §3.1? |
|---|---|---|
| within one function | does the field order vary? | yes |
| across functions | does the emission order vary? | **no** |

The first draft answered only the first. Implementation of §5 alone was then
measured and **did not achieve reproducibility**, which is how the second
source was found. Recording this because the error is a general one: a census
of a type's fields cannot speak to how a collection of those types is ordered.

### 11.2 The second source

```rust
// src/ast_to_mir.rs:71
pub required_instantiations: HashMap<String, HashSet<Vec<ShahinType>>>,
```

This is two levels of unordered collection, and it is consumed in iteration
order to decide the order in which monomorphized functions are emitted:

```rust
// src/ast_to_mir.rs:551-556
let req_inst = self.required_instantiations.clone();
for (func_name, inst_set) in req_inst {        // HashMap order: nondeterministic
    for concrete_types in inst_set {           // HashSet order: nondeterministic
        ...
        functions.push(mir_func);               // :556 (function), :566 (method)
    }
}
```

A pre-computed snapshot of the same structure is materialised in iteration
order at `src/ast_to_mir.rs:439-443` and reused for name pre-computation.

`ShahinType` itself is `Hash + Eq` but map-free
(`src/semantic/mod.rs:108-139`), so a `HashSet<Vec<ShahinType>>` is
well-defined — it is only its *iteration* that is unstable.

### 11.3 Measured effect

`G-096` is a generic identity function instantiated at two types:

```
دالة هوية<T>(قيمة: T) -> T { ارجع قيمة }
مت变量 أ = هوية(42)
مت变量 ب = هوية("مرحبا")
```

Its `inst_set` has exactly two elements, `[Number]` and `[Str]`. Across 5
independent processes, on **both** the un-amended FIX tree and the §5-only
canonical tree, it alternates between exactly two values:

```
mir=5c695ad9e8 miropt=c84fb75660 llvmir=c06db97e68
mir=7f8ba1c1bc miropt=35fcf2437a llvmir=217df18f8b
```

The two triples are **identical between the two trees**. The §5 change
therefore neither fixed nor perturbed `G-096`: it is a pure permutation of the
same two specializations, produced by the second source alone. `G-063`, by
contrast, became stable under §5, which attributes it to the first source.

### 11.4 Amendment to §5 — second required change

Make the emission order canonical at the consumption site. The data structure
is left alone, because `BTreeSet<Vec<ShahinType>>` is not available
(`ShahinType` does not implement `Ord`).

```rust
// src/ast_to_mir.rs:551  (FOURTH PASS)
let mut req_inst: Vec<(String, Vec<Vec<ShahinType>>)> = self.required_instantiations
    .iter()
    .map(|(name, set)| (name.clone(), set.iter().cloned().collect()))
    .collect();
req_inst.sort_by(|a, b| a.0.cmp(&b.0));            // by function name
for (func_name, mut inst_sets) in req_inst {
    inst_sets.sort_by_key(|v| format!("{:?}", v)); // by type-argument vector
    for concrete_types in inst_sets { ... }
}
```

The sort key is itself deterministic: a census of the types reachable from
`ShahinType` (`b1/f4_sortkey.py`) finds 4 local types — `ShahinType`,
`ConstExpr`, `ConstValue`, `EnumVariantInfo` — and **0** unordered
collections among them. The key therefore does not inherit the defect.

### 11.5 Invariance of the second change

The same non-disruption argument as §6, and for the same reason:

* an outer map with 0 or 1 entry has no order to vary, and the sort is a no-op;
* an inner set with 0 or 1 element likewise;
* a map with ≥2 entries iterated in `RandomState` order was **already**
  unstable in every process, so it has no prior value to preserve.

Any program the second change reorders was, by construction, one whose
`mir_hash` was never reproducible. No stable evidence is moved.

### 11.6 Amended acceptance criteria

Criterion 2 of §8 is restated as: across 5 independent processes over the full
174-program corpus, **0** programs are unstable on any stage. Under the §5-only
change the measured result was 1 unstable program (`G-096`), which failed this
criterion and triggered this revision.


---

## 12. Revision 01.2 — post-measurement corrections

Recorded after the measurement, not folded into the body above, for the same
reason §11 was appended rather than edited: three statements made earlier in this
order did not survive contact with the instrument. Two of them were mine.

### 12.1 §11.6 restated: 30 passes, not 5

Criterion 2 as amended above specified 5 independent processes. That is
statistically too weak to be decisive. For a 2-element permutation — exactly the
shape of `G-096`, and of every map or set that triggers this defect — the
probability of a false pass by chance is (1/2)^5, about 1 in 32 per program. Over
the two affected programs that is a ~10% false-pass rate.

The measurement was therefore re-run at **30 independent processes per tree**, on
all four trees (un-amended `fix`, `canon`, `m1_canon`, `head_canon`), using a
matched probe and driver. §11.6 is amended to read 30. The result is unchanged in
direction and far stronger in force: 0 of 174 unstable in `canon`, 2 of 174 in the
falsification control.

### 12.2 §11.4 cites an unvalidated census tool

§11.4 justified the sort key with `b1/f4_sortkey.py` and reported "0 unordered
collections" reachable from `ShahinType`. That claim was **not supported by
evidence at the time it was written** and the tool that produced it was never
shown to be capable of returning a non-zero answer. The first version of the
census in fact failed its own positive control: it searched the payload *type*
string for the *field* name, so `method_origins` could never be found, and it was
pointed at a tree where `method_origins` had already been changed to `BTreeMap`,
making 0 the correct answer for a reason that proved nothing.

Replaced by `b1/f4_sortkey_proof.py`, which is validated in both directions by a
parameterised positive control `(tree, root, expected_count)`:

| control | tree | root | expected | found | result |
|---|---|---|---|---|---|
| A | un-amended `fix` | `MirFunction` | 1 | 1 — `MirFunction . method_origins : HashMap<BlockId, MethodOrigin>` | PASS |
| B | `canon` (BTreeMap applied) | `MirFunction` | 0 | 0 | PASS |
| subject | `canon` | `ShahinType` | 0 | 0 | PASS |

The subject case additionally enumerates the **full payload inventory** of the 4
reachable types — 27 payload slots, every one a primitive, `String`, `Option`,
`Box<ShahinType>` or `Vec<...>`. The claim is therefore an enumeration of what the
`Debug` key actually contains, not a count of things not found. The §11.4
conclusion stands; its stated basis did not, and is replaced.

### 12.3 Withdrawn: the two empty lookup maps are inert

This order also reasoned from the source that the certification gate's two empty
`HashMap`s must distort IR generation, because `function_return_types` has a
single consumer (`mir_to_ir.rs:5703`) whose `None` branch is `false`, so an empty
map makes every non-builtin void-returning function look non-void.

Measured over the 41 corpus programs for which the gate produces IR at all, that
changes **nothing**: `A' == B` on 41/41. The maps are inert. The whole measured
effect comes from the empty **arena** (`B == C` on 31/41), which distorts 10
programs. The code-reading hypothesis named the wrong variable.

The sort-key census of §12.2 is unaffected: it concerns `ShahinType`'s payloads,
not these maps. But the claim "the gate's IR is weakened by the empty maps" is
withdrawn and replaced by the arena result. Full decomposition in
`B1_CLOSURE_02_REPORT.md` §5.3.

### 12.4 Withdrawn: CTRL-13 as proof of pre-existence

An earlier statement in this order held that CTRL-13, exercising the trait path
that FIX-01 never touches and aborting identically, proved the struct-return
codegen abort to be pre-existing rather than introduced by this order's fix.

CTRL-13 fails semantic analysis. It is not valid evidence of that or anything
else, and the proof is withdrawn.

Pre-existence is instead established by a stronger argument, available in
`B1_CLOSURE_02_REPORT.md` §5.2: the production path (`main.rs:1827`, `main.rs:2345`)
passes the program's own populated arena, and **with that arena supplied the
struct-returning control generates IR successfully** where the gate panics. The
abort is a property of the evidence callers, not of codegen, and cannot have been
introduced by any change to a data structure or to emission order.

### 12.5 A methodological warning, added for whoever reads this next

Three separate defects in this order's own evidence surfaced only because a
detector was given a positive control, a provenance record, or an independent
second implementation:

1. a census that could not return a non-zero answer (§12.2);
2. 15 complete-looking manifests that all predated the binaries claiming to have
   produced them, one of which predated the source edit it was supposed to
   contain;
3. a verifier whose headline claim was an intersection with the empty set, and
   which therefore could only ever report "the fix fixed nothing".

A measurement that cannot fail is not evidence. Every detector added to this
order afterwards carries a positive control, and every manifest carries a
provenance sidecar naming the exact binary that produced it.
