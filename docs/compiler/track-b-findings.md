# Track B — Independent Findings (from E16 Investigation)

**Status:** FINDINGS RECORD — independent of the E16 gates. Discovered during the Track B
Investigation (probes on committed API at HEAD `77de974`), these are logged and referred to
their owning phases. **NOT repaired within E16** — none is part of the E16 Core contract, and
none may be fixed just to make tests green. Verified empirically by two committed-API-only
probes (deleted afterwards); source references in `src/arena_to_mir.rs`.

Each finding: **evidence** (observable behavior) + **cause** (source anchor) + **owner** (phase
to whom this is referred) + **disposition** (DEFER / as-designed / needs decision).

---

## F1 — `add_dependency` is effectively dead (dep-edges ≠ real edges)

- **Evidence:** `dep_graph_nodes == dep_graph_edges == number of distinct instances` for every
  program probed (independent instances report edges==nodes). No true dependency edge is ever
  registered.
- **Cause:** `contains_key(callee)` compares the **mangled MIR name** (`fn__enc`) against
  **cache keys** (format `fn|id:Number,id:Str`) at `src/arena_to_mir.rs:1046–1048`. The formats
  never match, so the guard is always false and `add_dependency` (79–86) never fires. Every
  enqueue inserts BOTH `edges` and `reverse_edges` entries (927–928), so both `.len()` equal the
  node count after `finalize_stats()` (1131–1133).
- **Owner:** monomorphization / I8.x work-list (dependency discovery).
- **Disposition:** DEFER. E16 Core asserts instance counts only (`dep_graph_nodes`), never edge
  semantics. Any future "real edges" feature must be its own contract.

## F2 — No `[M-2]` ceiling (`MAX_PROCESSED_INSTANTIATIONS` never existed)

- **Evidence:** grep over all `src/` finds no `MAX_PROCESSED_INSTANTIATIONS`, no `[M-2]`, no
  4096 bound.
- **Cause:** the instantiation work-list (`required_instantiations` + `instantiation_cache`) has
  no processed-count ceiling; only transient `max_queue_depth` config exists.
- **Owner:** robustness / denial-of-service policy.
- **Disposition:** DEFER (real feature gap, treated like E10). e16_10 deleted from the gate.

## F3 — Untyped-parameter inference is not implemented (E17 core)

- **Evidence:** `جمع(س، ص) { ارجع س + ص }` called `جمع(10، 20)` emits plain `جمع` only — no
  `جمع__ad`, zero cache entries, zero errors. `مضاعف`, `اقترن`, `الهوية` behave the same.
- **Cause:** untyped functions take the legacy plain-name emission path; nothing solves their
  parameters per call site.
- **Owner:** inference phase (constraint-from-untyped / per-call-site solve).
- **Disposition:** DEFER; E17 stays closed. E16 pins only the *absence* of phantom instances.

## F4 — `جمع(10، "نص")` compiles with NO diagnostic (silent conflict)

- **Evidence:** mixed-argument call to an untyped function produces zero parser/gen/sema errors.
- **Cause:** same as F3 — conflict detection lives on the inference path, which never runs.
- **Owner:** inference diagnostics.
- **Disposition:** DEFER. Note: e17_04's "would-be" تعارض diagnostic is absent today.

## F5 — Trait obligations on operator solutions absent (`اضرب("أ","ب")` no `[E20001]`)

- **Evidence:** `اضرب(س، ص) { س * ص }` with string args emits no `[E20001]`/`قابل_للجمع` and no
  instance — silently.
- **Cause:** trait check happens on the solved/inference path (not present); see F3.
- **Owner:** trait-aware solver integration.
- **Disposition:** DEFER. e18_08 deferred.

## F6 — Turbofish type argument leaks a spurious "undefined variable" diagnostic

- **Evidence:** `أ::<عدد>(1)` produces sema diagnostic `متغير غير معرّف: عدد` while generation
  succeeds and the instance is correct.
- **Cause:** the semantic layer resolves the turbofish type-argument name as a variable
  reference (semantic-analysis quirk), before the monomorphization path consumes it.
- **Owner:** semantic analysis (turbofish/type-argument parsing).
- **Disposition:** DEFER / needs a decision; NOT part of E16 (E16 harness collects generation
  errors only). Recorded because any future harness that appends `sema.diagnostics` must expect
  this on explicit `::<نوع>` programs.

## F7 — Void leaks into operator validation on valid programs

- **Evidence:** recursive `قوة` and annotated `عدد`/`نص` result programs emit
  `العملية '*' تتطلب أرقامًا وليس Void` and `تضارب في الأنواع: 'ا' لا يتطابق مع Void` even for
  valid inputs; the good/bad annotation cases produce IDENTICAL errors (no discrimination).
- **Cause:** unknown/unsolved results are placeholder `Void`, which operator- and assignment-type
  validation then reject on.
- **Owner:** inference + partially-evaluated type resolution.
- **Disposition:** DEFER. E18_03 deferred; e18_01 deferred.

## F8 — `unresolved` diagnostic tension (English leak vs Arabic unification)

- **Evidence:** the declared-generic unresolved call produces the ENGLISH
  `Could not resolve concrete types for generic call: <fn>` (933–934) and e16_09 RELIES on it;
  e18_10 would ban any English leak for its three sources (which today trigger none, so the pin
  passes vacuously — it does NOT prove Arabic unification).
- **Cause:** the generation error was authored in English and is the only signal for unresolved
  mappings; no Arabic twin exists.
- **Owner:** diagnostics normalization (Arabic unification policy).
- **Disposition:** DEFER with an explicit conflict note: unifying this message to Arabic must be
  coordinated with re-anchoring e16_09's assertion to the *presence* (not the language) of the
  error.

---

## Referral summary

| Finding | Owner phase | Blocks E-series? |
|---|---|---|
| F1 dead dependency edges | monomorphization / I8.x | no (E16 uses node counts only) |
| F2 missing `[M-2]` ceiling | robustness / DOS policy | no (deferred as E10-class) |
| F3 untyped inference | inference phase | E17 (whole) |
| F4 silent conflict | inference diagnostics | E17_04 |
| F5 trait obligations | trait-aware solver | E18_08 |
| F6 turbofish spurious diag | semantic analysis | no |
| F7 Void leakage | inference + partial resolution | E18_01/03 |
| F8 English unresolved diag | diagnostics normalization | e18_10 intent (vacuous today) |

No finding originates inside the E16 Core contract; none is closed by E16.