# E-Series Migration Map — Investigation/Audit Record

**Status:** AUDIT RECORD (not a closure document). Records the API-drift investigation of
the E10–E19 gate drafts against the committed compiler API. Nothing here implies any target
is closed; closure is decided per-target after Contract → migration → verification.

**Date:** 2026-08-31
**Branch:** milestone/i9.3 (HEAD `77de974` — E14 closed; this commit — E16 closed)

## Purpose

The full `cargo test` is blocked at HEAD by compile errors in the E-series gate files.
The investigation established that these are **not** a chain of independent bugs and **not**
compiler-semantics corruption. They are **API migration drift**: the draft tests were written
against an API that never existed in the committed tree, or reference uncommitted artifacts
being developed in parallel. Per the E3 golden rule: a draft or old API must not be promoted
to architectural fact merely because a test depends on it.

## Per-Target Status

| Target | Status | Basis |
|---|---|---|
| **E11** | **CLOSED / API reconciliation** (commit `b06aee0`) | Untracked-gate fixed test-only: forward mapping via `term_to_shahin_type`, INV-E1-6 rewritten against `ArenaToMir::generate_mir`. 24/24, G1–G9 20/20, lib 1681/0. |
| **E12** | **CLOSED / API migration** (commit `2fb13c5`) | Concrete TypeTerm/ShahinType round-trip contract on committed `shahin_type_to_term`/`term_to_shahin_type`. 26/26; deliberate lossiness (Var kinds, Symbolic array len, enum field names/discriminants) documented as KNOWN LIMITATIONS, not hidden failures. No compiler change. |
| **E13** | **CLOSED / API migration** (commit `4f6439a`) | Classification contract migrated onto committed `compare_facts`/`DiffClassification`/`CanonicalFact`. Draft taxonomy (`classify_fact`/`classify_all`/`FactClassification`/`ClassificationReport`) not re-created; 5 labels are test-side buckets; `promotion_safe` is test-side policy only (no ComparisonReport method); test-side α-collapse (`Var(GenericParam/InferenceVar)` ≡ `alphaN`) pinned against committed `normalize_type_str`; LifetimeVar never collapses (E1.2). 15/15; pilot harness suite DEFERRED (`type_resolution_pilot` untracked); BridgeType round-trip lives in E12. No compiler change. |
| **E14** | **CLOSED / API migration** (commit `b7ecb25`) | Generic-surface contract migrated onto committed `GenericSignature`/`GenericContext`/`build_substitution_from_args`/`instantiate_type`/`ConstraintGenerator`/`shahin::check`. Proves the Director-required chain (signature → context → substitution → nested/compound instantiation) with kind-selective substitution: only `GenericParam` is replaced; `InferenceVar`/`LifetimeVar` with the same numeric id are untouched (identity never conflated). 24/24 at gate; source smoke asserts `shahin::check` Ok on generic function/struct/swap (verified against committed parser). Pilot harness + BridgeType subsets DEFERRED (as noted below). Rebound E1.3 classification check to committed `compare_facts`. No compiler change. |
| **E15** | **builds; runtime evaluation pending** | Compiles on committed API; runtime not yet evaluated (out of scope until Track A/B close). |
| **E16** | **CLOSED / test-only migration** (this commit) | Track B Contract REJECTED the `instantiation_cache_keys()` accessor and the graph-edge reading. E16 Core proved on the committed observable surface only (mangled MIR names, `generate_mir` errors, `finalize_stats().dep_graph_nodes`) with zero library change: identity, explicit≡inferred, dedup, distinct-type isolation, no `__unk`, resolvability diagnostics, single production path, full-program equivalence + legacy-emission regression pins. 14/14 at gate; G1–G9 86/86, E11–E14 89/89, lib 1681/0. Chain/recursion/graph-edge/ceiling claims and untyped inference DEFERRED (real behavior gaps, logged in `docs/compiler/track-b-findings.md`). Independent findings F1–F8 referred to owning phases, NOT fixed here. |
| **E17** | **DEFERRED / real feature gap** | Untyped-parameter inference per call site is NOT implemented (plain-name emission only; silent conflicts; no trait obligations on solutions). Not an API gap — a missing feature (findings F3/F4/F5/F7). Re-enter after an inference phase owns it. |
| **E18** | **DEFERRED / real feature gap** | Recursion/mixed-signature/trait-finalization claims unprovable on committed behavior; only the annotated-param mismatch sema diagnostic and the Arabic pin migrated into E16 Core (e16_p16/e16_p17). Re-enter with its owning feature phase. |
| **E19** | **DEFERRED / qamar artifact dependency** | `src/qamar/**` is 0% tracked (bin-only, uncommitted). `compile_to_exe`/`run_exe` signatures match, but nothing committed to consume. Defers until the qamar artifact lands and is consumable from integration tests. |
| **E10** | **DEFERRED / real feature gap** | `ArenaTypeKind` has only `Array`; `قائمة`/`خريطة` exist as generic/trait names, not kernel kinds. Contract demands `List`/`Map` kernel kinds — a design not implemented. Not a stale test, not a rename; a real gap for a collections phase. |

## Migration Tracks (approved)

- **Track A — TypeTerm / Type Identity / Fact Comparison:** E12 → E13 → E14.
- **Track B — Generic Instantiation / Cache Identity / MIR determinism:** E16 → E17 → E18.
- **Parked (never mixed in):** E10, E19, G4-B (TypeVar-at-MIR policy), F02-5 (byte/char
  coercion), Int64 fidelity.

## Artifacts that are NOT authority and NOT modification targets

The following exist only as uncommitted/untracked drafts. They are neither the basis for a
contract nor eligible for editing in this effort:

```
src/qamar/**                    (0 tracked files; bin-only draft driver)
src/type_inference/type_resolution_pilot.rs   (untracked, unwired)
classify_all / FactClassification / ClassificationReport / classify_fact  (names only in
   the untracked pilot draft's import list; no committed definition)
BridgeType / typeterm_to_bridge / bridge_to_typeterm / bridge_to_shahin_type /
   shahin_type_to_bridge        (never existed in committed src history)
instantiation_cache_keys / dependency_graph_size / MAX_PROCESSED_INSTANTIATIONS
   (introspection API aspartional: cache is private; only CompilerStats is exposed)
```

These are **not promoted to architectural fact**; the compiler's committed API wins.

## Committed API anchors (used by Track A/B migrations)

| Old (draft) | Committed equivalent |
|---|---|
| `BridgeType` | none (`ShahinType` is the boundary type; kind is **not** carried) |
| `typeterm_to_bridge` / `bridge_to_typeterm` | `shahin::type_inference::shahin_type_to_term` + `pipeline_bridge::term_to_shahin_type` (documented-lossy for TypeVar kinds) |
| `classify_fact` / `FactClassification` | `pipeline_bridge::compare_facts` + `DiffClassification` (+ `extract_new_facts`, `normalize_type_str`, `CanonicalFact`, `ComparisonReport`) |
| `classify_all` / `ClassificationReport` (count taxonomy) | `ComparisonReport` `{diffs, same_count, diff_count}` + per-`DiffEntry` classification |
| `run_pilot_from_source` | no committed dual-engine pilot harness (defer) |
| `instantiation_cache_keys()` | **REJECTED by Track B Contract** (this commit) — the mangled MIR name IS the observable identity; no accessor needed. |
| `dependency_graph_size()` | **REJECTED** — `finalize_stats().dep_graph_nodes` counts instances; `dep_graph_edges` is a node-count artifact (dead `add_dependency`, finding F1). |
| `MAX_PROCESSED_INSTANTIATIONS` | none; `max_queue_depth` config exists |
| `ArenaTypeKind::List / Map` | no kernel kinds (only `Array`); defer |

## Phase-1 Contract intent (E12/E13/E14)

Per target: a Contract step (what the test asserts, what is preserved, what is dropped or
re-anchored, and which parts defer) → test-only migration → verification (build, gate run,
G1–G9 regression) → per-target closure. No library semantics changes; no new compiler API
(accessor candidates were REJECTED for Track B — see decision log).

## Decision log

- 2026-08-31: E11 committed as `b06aee0` (test/API reconciliation — not a type-system fix).
- 2026-08-31: E12 committed as `2fb13c5` (test-only TypeTerm/ShahinType boundary round-trip; 26/26 at gate; G1–G9 gates + closure + hardening green; lib 1681/0; no compiler change).
- 2026-08-31: E13 committed as `4f6439a` (test-only classification-on-`compare_facts`; 15/15 at gate; G1–G9 gates + closure + hardening + c-series + audits green; lib 1681/0; no compiler change).
- 2026-08-31: E14 committed as `b7ecb25` (test-only generic-surface contract on committed generics API; 24/24 at gate; G1–G9 gates + e11/e12/e13/e14 green; lib 1681/0; no compiler change). Bridge/pilot subsets DEFERRED.
- 2026-08-31: Track A approved (E12→E13→E14); Track B approved (E16→E17→E18) as Investigation →
  Contract ONLY — no src edits, no pub API, no commits during the investigation.
- 2026-08-31: **Track B Contract concluded**: `instantiation_cache_keys()` and `dependency_graph_size()`
  REJECTED — MIR names + `errors` + `finalize_stats().dep_graph_nodes` suffice (contract doc draft,
  untracked). E16-EXT / E17 / E18 are feature gaps, not API gaps → deferred.
- 2026-08-31: **GO — E16 Core only**; E17/E18 not opened automatically. E16 committed (this commit):
  test-only gate `tests/e16_monomorphization_authority.rs` (14/14; G1–G9 86/86; E11–E14 89/89; lib
  1681/0; zero library change) + independent findings `docs/compiler/track-b-findings.md` (F1–F8,
  referred to owning phases, none fixed inside E16). Contract doc remains untracked pending a
  decision to pin it as an official document.
- 2026-08-31: E19 deferred (qamar untracked); E10 deferred (real feature gap).