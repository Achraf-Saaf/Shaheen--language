# A4 — Causal A/B Report & Contract Proposal

Status: **INVESTIGATION + CAUSAL PROOF COMPLETE → Contract proposal (awaiting GO)**
Baseline: `894e1dd` (clean, reproducible) | Pre-A3 leg: `cb1818a` + official REPRO-001 fix
(2 files, worktree-local, uncommitted — compile constant orth gal:")
Date: 2026-08-31

---

## 1. Method

Byte-identical probe (`a4_probe_scratch.rs`, SHA256 `77B639E1…`) run on **both legs**:

| Leg | Tree | Hardware-clean |
|---|---|---|
| pre-A3 | `cb1818a` + REPRO-001 fix (arena_visitor + ast_arena only) | fresh target `a4_tgt`, builds 0 err |
| post-A3 | `894e1dd` (parent `fce1f01` = A3) | fresh target `repro001_tgt`, builds 0 err |

The REPRO-001 fix touches only `Node::CStyleForStatement` (C-style-for) — **orthogonal** to
array-literal lowering and generic inference; it is a controlled constant across legs.
The probe's `has_e20018` uses `ErrorCode::semantic(18)` (portable) which is *identical* to the
A3 constant `SEM_GENERIC_INFERENCE` (verified: `== E20018` in A3's own test).

## 2. Results

| # | Case | pre-A3 (cb1818a+fix) | post-A3 (894e1dd) |
|---|---|---|---|
| V1 | `-> قائمة { [س] }` (يكبّر) — **original A4 description** | **no ICE**, `يكبّر__ad` spec'd | **same** |
| V2 | `-> مصفوفة<ت> { [س] }` | no ICE, `ضع__ad` | same |
| V3 | generic body `متغير م = [س]` | **ICE E0.3.1** @ `arena_to_mir.rs:1116` | **ICE E0.3.1** @ `arena_to_mir.rs:1134` |
| V4 | non-generic `-> قائمة { [1] }` | ok | ok |
| V5 | non-generic `-> مصفوفة<عدد> { [1] }` | ok | ok |
| V6 | nested `يكبّر(يكبّر(5))` | MIR error "Could not resolve concrete types…"; **leaked `ت=غير_معروف`** inst request | **E20018** (semantic block), no Unknown |

ICE message (identical, both legs):
```
ICE (E0.3.1): 2 unresolved TypeVar(s) survived monomorphization into MIR.
  - ادمج__ad @ local #1 (TypeVar ids: [0])
  - ادمج__ad @ bb2 Use (TypeVar ids: [0])
```
E0.3.1 block source at `arena_to_mir.rs` is **byte-identical** pre/post-A3 (line shift +18 =
A3's added lines only). A3 did not touch array-literal lowering or the E0.3.1 site.

## 3. Causal conclusions

1. **A4's original premise is FALSIFIED.** The reported case `-> قائمة { [س] }` (V1) does
   **not** ICE on the buildable pre-A3 baseline, and A3 did not "fix" it — it never broke.
   There is no V1 "boxed-type coverage gap" to fix, and no A3-caused change here.
2. **A3 works as designed where it is designed to act (V6).** Pre-A3 left `ت=غير_معروف`
   (Unknown) to reach MIR; post-A3 closes it at semantic level with E20018. This is the
   A3 Phase-3 full-coverage gate behaving exactly per contract.
3. **A genuine, independent, still-live gap EXISTS — re-scoped A4 target = V3:**
   `متغير م = [س]` inside a generic function body (element = bound type parameter) ICEs
   E0.3.1 **identically on both legs**. It is *not* caused or fixed by A3, and untouched by
   REPRO-001. The instantiation `ت→عدد` is complete (A3 gate passes), yet the array
   literal's element `TypeVar[0]` is not substituted into the **local binding's** array type
   during monomorphization → the TypeVar "survives" into MIR.

## 4. Root-cause locus (read-only findings)

- `arena_to_mir.rs` array-literal lowering (~L3220): derives `elem_type_id` from the
  **first element** and `intern_array_type`s it. When the element is a bound TypeVar
  (`س: ت`) and the literal feeds a **local binding** (`متغير م = [س]`), the instance
  substitution does not rewrite the local's array element type → TypeVar leaks.
- Contrast V1/V2 (return position): the emitted value type resolves through the
  instantiated **argument** (`س=عدد`), no local array type → no leak.
- No change required to the A3 gate, E20018, or `is_array_base` semantics.

## 5. Contract proposal — A4 (awaiting director GO)

**Scope (acceptance):**
Given `دالة ادمج<ت>(س: ت) { متغير م = [س] }` + call `ادمج(5)`:
- `generate_mir` must NOT panic (no E0.3.1); local `م` = `Array<عدد>` in MIR; the
  instance `ادمج__ad` lowers cleanly.
- V1/V2/V4/V5 must remain passing (no behavior change).
- V6 must **remain E20018** (no Unknown back door).

**Implementation direction (minimal, single-crate):**
Substitute the instance mapping into the array-literal element type at lowering *before*
`intern_array_type` (the site that yields `elem_type_id`); equivalently resolve the local
binding's array element type through the active monomorphization substitution. Exact site
to be confirmed at implementation with the pre-A3/post-A3 zero-diff discipline; any
alternative that leaks a TypeVar or opens an Unknown path is rejected.

**Tests:**
`mfc_a4_array_literal_substitution.rs` (new gate suite):
- V3 regression (no panic; `م` typed `Array<عدد>`).
- nested `[ [س] ]`, `مصفوفة<مصفوفة<عدد>>` shapes.
- array literal in `if`/`while` bodies, shadowed param (`{ متغير س = 1; متغير م = [س] }`).
- two type params (`<ت، ع>`), only one used in element.
- baseline B (V6 E20018) unchanged.
- adversarial: `--test-threads=1`; must keep A1/A2/A3-REPRO-001 suite green (full lib too).

**Out of scope:** no change to `is_array_base`, `قائمة` semantics, A3 gate, E20018, or the
Resolver; no Readme/doc rewrites; single focused commit once approved.

A4 remains **INVESTIGATION/PROVEN-GAP → CONTRACT**; no implementation, no commit made.