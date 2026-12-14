# AO-REF-MUT-PREFIX-SLICE-01 — the `&متحرك ` prefix was sliced by wrong byte-counts, misclassifying mutable references as shared

**Defect ID:** AO-REF-MUT-PREFIX-SLICE-01  
**Filing date:** 2026-11-07  
**Severity:** Correctness (false rejection of legal programs)  
**Status:** ✅ **CLOSED — post-state measured 2026-11-07; pre-state documented, no fresh before/after log persisted** (see §5)  
**Origin:** discovered during CONTRACT-133 execution (reported in `SH-UNIFICATION-01-PHASE5-TECHNICAL-CLOSURE.md` §1.3); this file is the required one-defect-one-record entry.

---

## 1. Problem statement

`&متحرك ` is 12 UTF-8 bytes (`&`=1 + `متحرك`=10 + space=1… precisely: `متحرك` = 5 Arabic letters × 2 bytes = 10, plus the leading `&` and trailing space = 12 total). Two sites sliced that chain with wrong bounds, so the inner type text kept a stray space — or the prefix test never matched at all:

1. **`src/semantic/mod.rs::string_to_type`** used `rest[10..]`, leaving a leading space: `عدد` became ` عدد`, failed the type-table lookup, resolved to `Unknown`, and the reference was classified **shared**. A store through it (`*س = …`) was then falsely refused as a shared-ref write.
2. **`src/ast_to_mir.rs`** (legacy classification) tested `starts_with("&????? ")` — **7 ASCII question-mark bytes**, a historical mojibake residue of the 10-byte Arabic word — against a 12-byte string. The test could never match `&متحرك `; worse, any slice built on it left `تحرك عدد`.

**Effect before repair (as measured during CONTRACT-133 work):** every `&متحرك عدد` store on the affected path was falsely rejected; contract cells a3/a4 of `tests/contract_133_deref_store.rs` were red.

---

## 2. Repair (as it stands in the tree — verified by grep 2026-11-07)

| Site | Current code | Verification |
|------|--------------|--------------|
| `src/semantic/mod.rs:2301` | `rest["متحرك ".len()..]` | slice bound is the real string length |
| `src/semantic/mod.rs:2303` | `rest["متحرك".len()..]` | no-space variant likewise |
| `src/ast_to_mir.rs:2145-2151` | `let mut_ref_prefix = format!("&{} ", "متحرك");` + `starts_with(&mut_ref_prefix)` | constructed from the real word, not a literal guess |
| `src/ast_to_mir.rs:2140` | comment records why the old `"&????? "` literals were removed | intent pinned in-tree |

Residual occurrences of `?????` in `ast_to_mir.rs` (lines 1826, 2129, 10404, 10409) are **comments only** — mojibake leftovers in prose, not in any matching or slicing path.

---

## 3. Post-state proof (fresh, this session)

`cargo test --test contract_133_deref_store` on the current binary (`3a6e76ac17b62c01…`):

```
a3_mutable_reference_store_is_accepted ... ok
a4_mutable_reference_store_agrees_across_routes ... ok
test result: ok. 7 passed; 0 failed
```

These cells are exactly the ones the PHASE5 report names as red pre-repair; they are green in an independent re-run.

---

## 4. Contract invariants added by this repair

1. **No fixed byte-count literals for Arabic tokens.** Every prefix test/slice on Arabic identifiers must use `"كلمة".len()` or a `format!`-built prefix (pattern already present in tree).
2. **Mojibake sentinels are defects.** ASCII `?` sequences inside quoted literals in `src/` are to be treated as historical corruption and removed on sight (comment occurrences are tolerated but flagged).

---

## 5. Evidence honesty note

The **pre-repair red** (a3/a4 failing) is attested by the CONTRACT-133 execution report only; its run log was not preserved as a standalone artifact, and re-measuring it would require reverting `src/` (unacceptable during the G3 sweep window). The **post-repair green** and the **code sites** were both independently re-verified on 2026-11-07. This asymmetry is recorded here so the closure rests on what is actually reproducible.
