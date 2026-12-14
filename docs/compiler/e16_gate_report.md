# E1.6 Gate Report — Monomorphization Authority/Correctness

**Status:** PASSED
**Date:** 2026-08-24
**Suite:** `tests/e16_monomorphization_authority.rs` — 12 gates
**Full regression:** 1889 passed / 0 failed
(lib 1664 · architecture 35 · certification_test 10 · E1.1 24 · E1.2 31 · E1.3 26 · E1.4 27 · E1.5 15 · **E1.6 12** · arena_e2e 45)

---

## THE ONE QUESTION

> هل أصبح لدينا الآن مسار واحد موثوق من generic identity → instantiation → specialized MIR، أم ما زالت هناك قناة legacy مخفية؟

**Answer: نعم — مسار واحد في الإنتاج، مثبت ببوابة دائمة.**

### Channel inventory (audited this phase)

| Channel | Components | Reachable from production binary? | Status |
|---|---|---|---|
| **A (authoritative)** | `SemanticArena` → `ArenaToMir::generate_mir` (Phases 1–5) | **YES — exclusive** (`src/main.rs:720`, "Use arena-generated MIR" at :741) | Enforced by gate `e16_11` |
| B (legacy) | `semantic::SemanticAnalyzer` + `ast_to_mir::AstToMir` with its own `required_instantiations` map | **NO** | Test/tooling-only: lib.rs `#[cfg(test)] mod tests` (boundary at lib.rs:340), `certification.rs`, `determinism.rs`, `fuzzer.rs`, `regression_harness.rs` |

Gate `e16_11_production_entry_uses_authoritative_path_only` reads `src/main.rs` at test time and
fails if it ever references `generate_mir_from_program`, constructs `AstToMir`, or stops calling
`ArenaToMir::generate_mir`. The single-path property is now **mechanically enforced**, not asserted.

Residual risk (documented, not blocking): channel B still contains a full parallel
monomorphizer (`ast_to_mir.rs:71` `required_instantiations`) exercised by ~40 legacy test files.
It cannot ship in the binary, but it can silently drift. Retirement plan belongs to the
ast_to_mir deletion milestone, not E1.6.

---

## What E1.6 Found (the value of the audit)

E1.6 was scoped as *verification*. It found three real defects:

### F1. Dependency-graph edges were structurally dead (FIXED)
The I8.6 edge scanner compared MIR callee names (**mangled**, e.g. `ب__ad`) against cache keys
(**`fn|typevar:type`** format, e.g. `ب|1:Number`). They never match → every program produced
`(nodes, edges) = (N, 0)`. Nodes existed; edges were fiction. Unit tests passed because they
only asserted `nodes >= 1`.

**Fix** (arena_to_mir.rs):
- New `instance_names: HashMap<mangled_name, cache_key>` populated at both enqueue sites
  (semantic drain + call-site discovery).
- Edge scan resolves callees through this table; skips self-edges; dedups repeated edges.

### F2. False cycle error rejected valid programs (REMOVED)
Once F1 was fixed, mutual recursion between generic instances
(`أ<ت> ⇄ ب<ت>`, same concrete type) triggered I8.6's hard error
`سلسلة مرجعية دائرية في الاستنساخ العام`. That conflates two different things:

- **Cycle between a finite instance set** = legitimate mutual recursion; both bodies are
  finite; termination is a runtime property. VALID.
- **Runaway instantiation** (infinitely many distinct instances) = the real danger.

Runaway is already impossible structurally: the instance cache enqueues each cache_key at most
once (termination proof), and [M-2] bounds total processed instances. The cycle→error check had
never fired before F1's fix precisely because edges never formed — its first live execution was
a false positive on a correct program.

**Decision:** removed the hard error (comment block documents the authority decision).
`topological_sort`/`has_cycle` remain as primitives under `#[allow(dead_code)]` with unit tests,
for future growth-detection work. Gate `e16_07` locks the new semantics: mutual recursion must
compile cleanly with graph `(nodes=2, edges=2)`.

### F3. `finalize_stats` miscounted edges (FIXED)
`stats.dep_graph_edges` was set to `reverse_edges.len()` — the number of nodes *having
dependents*, not edges. Now the true out-degree sum.

---

## Gate ↔ Mandate Mapping

| # | Mandate item | Gate(s) | Result |
|---|---|---|---|
| 1 | instance identity | `e16_01`, `e16_02`, `e16_12` | same mapping ⇒ same mangled name + same cache key |
| 2 | deterministic mangling | `e16_01`, `e16_12` | explicit `<عدد>` ≡ inferred `عدد`; sorted by TypeVar ID [INV-M-4] |
| 3 | deduplication | `e16_02`, `e16_03` | 3 calls/1 type ⇒ 1 instance; 5 calls/2 types ⇒ exactly 2 |
| 4 | nested generic dependencies | `e16_05` | chain أ→ب→ج ⇒ exactly 3 nodes, 2 edges |
| 5 | recursive/dependency graphs | `e16_06`, `e16_07` | self-recursion (1,0); mutual (2,2); both terminate |
| 6 | no double specialization | `e16_04` | عدد/نص distinct instances, zero cross-edges |
| 7 | no Unknown/TypeVar leakage | `e16_08`, `e16_09` | no `__unk` in any valid program; unresolvable call ⇒ diagnostic, 0 instances |
| 8 | the 4096 ceiling | `e16_10` | generated 4160-link chain ⇒ `[M-2]` diagnostic, bounded work |
| 9 | explicit vs inferred equivalence | `e16_01`, `e16_12` | identical MIR sets + identical cache keys |
| — | production single-path | `e16_11` | main.rs pinned to ArenaToMir |

---

## Answers to the predicted report questions

```
explicit <عدد>      → __ad   ✓ (e16_01/e16_12: identical identity)
inferred عدد        → __ad   ✓
three calls         → 1 instance        ✓ (e16_02/e16_03)
nested dependency   → exactly required instances  ✓ (e16_05: 3 nodes, 2 edges)
different types     → distinct instances          ✓ (e16_04)
recursive generic   → terminates                  ✓ (e16_06/e16_07)
runaway expansion   → [M-2] ceiling               ✓ (e16_10)
single trusted path → yes, mechanically enforced  ✓ (e16_11)
```

---

## Invariants

- **[INV-E16-1] Instance identity is canonical.** For any generic function `f` and resolved
  mapping `M`, the tuple (mangled name, cache key) is a pure function of (normalized `f`, sorted
  `M`). Explicit and inferred supply routes MUST produce identical tuples.
  Enforced by: `e16_01`, `e16_02`, `e16_12`.
- **[INV-E16-2] Termination without cycle rejection.** Monomorphization terminates because each
  cache_key is enqueued at most once, plus the [M-2] ceiling. A cycle among finitely many
  instances is legitimate mutual recursion and MUST NOT be an error. Runaway requires infinitely
  many DISTINCT keys, which the cache makes impossible within the bound.
  Enforced by: `e16_06`, `e16_07`, `e16_10`.
- **[INV-E16-3] Production path exclusivity.** `src/main.rs` lowers through `ArenaToMir` only.
  Enforced by: `e16_11`.
- **[M-2]** unchanged: `ArenaToMir::MAX_PROCESSED_INSTANTIATIONS = 4096`
  (now a pub associated const so gates assert the exact documented bound).

## API surface added (read-only, for authority auditing)

- `ArenaToMir::instantiation_cache_keys() -> Vec<String>` — sorted snapshot
- `ArenaToMir::dependency_graph_size() -> (nodes, edges)`
- `ArenaToMir::MAX_PROCESSED_INSTANTIATIONS` — pub associated const

---

## Deferred to later phases

1. **Legacy channel retirement** — delete `ast_to_mir.rs` + legacy `semantic/mod.rs` once its
   ~40 consumer test files migrate to the arena pipeline. Prevents silent drift of the parallel
   monomorphizer. (Candidate milestone alongside or after E1.7.)
2. **Growth-cycle detection** — when generic *struct* instantiation through calls lands
   (`قائمة<قائمة<عدد>>` style type growth), revisit whether a growth-aware guard beyond [M-2]
   is warranted. Primitives retained.
3. **English diagnostic text** — `"Could not resolve concrete types for generic call: X"` is
   the one non-Arabic message on the unresolved-mapping route. Cosmetic; batch with the next
   diagnostics polish pass.
4. **Edge discovery via full instruction scan** — edges currently derive from terminator calls
   only. Non-terminator call instructions (if any appear in future lowerings) would need the
   scan widened; current corpus shows terminators cover all real cases.

## Next

**E1.7 Type Inference** — the hardest phase: make `س + ص` without annotations yield enough
information (`س: T`, `ص: T`, return `T`) and bind it into the ONE existing path
(GenericParam / InferenceVar / unification / trait obligations / substitution /
monomorphization) without creating a second inference channel.
