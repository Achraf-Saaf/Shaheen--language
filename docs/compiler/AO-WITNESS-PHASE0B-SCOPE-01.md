# AO-WITNESS-PHASE0B-SCOPE-01 -- in-gate emission, persistence, I3 oracle

**Date:** 2026-10-24.
**Stage:** Shadow Implementation, second step of the approved path
`Contract -> Shadow Implementation -> Evidence Review -> Approval Gate`.
**Contract:** `AO-WITNESS-TCB-CONTRACT-01.md` (D-1..D-6 approved).
**Predecessor:** `AO-WITNESS-PHASE0-EVIDENCE-REVIEW-01.md` (Phase 0a measured).

This record fixes, before the measurement, what Phase 0b changes and what it
must not change. The result is a separate document.

---

## 1. What is added

One inline module, `pub mod shadow`, at the end of `src/ownership_gate.rs`,
and one call at the end of `OwnershipForward::evaluate`:

```rust
let report = GateReport { ... };
shadow::emit(&self.input, mir_functions, &report);
report
```

No other production file is touched. `main.rs`, `mir_to_ir.rs`,
`ast_to_mir.rs`, `semantic/*`, `diagnostic.rs`, `error_reporter.rs` and
`drop_elaboration.rs` are unchanged.

| item | change |
|---|---|
| `src/ownership_gate.rs` | + shadow module, + one call after the report is built |
| `src/main.rs` | none |
| any other `src/*` | none |
| `Cargo.toml` / `Cargo.lock` | none (uses the existing `serde_json` and `certification_engine::sha256_hex`) |

## 2. What is emitted

For each compilation, two kinds of artifact under `SHAHIN_WITNESS_DIR`:

```
objects/<sha256>.json        one canonical ao-witness/1 record, content-addressed
index/<compilation-id>.json  manifest for this compilation
failures/<pid>-<seq>.json    only when the shadow itself failed
```

`compilation_id = sha256(canonical manifest body)`. The body contains the
sorted claim list, the verdict, the per-obligation statuses, the shadow counts
and the gate counters. Two compilations of the same program produce the same
file name and the same bytes; a changed program produces a different one.

Witnesses emitted today:

| witness | claim | scope | subject |
|---|---|---|---|
| W1 | `OGA-DROP/record-identity` | PROGRAM | one function |
| W1 | `OGA-DROP/schedule-emission-1to1` | PROGRAM | one function |
| W1 | `OGA-DROP/schedule-emission-cardinality` | PROGRAM | one function |
| W3 | `OGA-MOVE/carrier-served` | PROGRAM | program |
| W3 | `OGA-PROV/record-anchored` | PROGRAM | program |

A function with no active schedule record and no emitted drop emits nothing
(it has nothing to witness) and is counted as `empty_functions`.

The three `OGA-DROP` witnesses are not redundant: identity is record -> site,
1:1 is the full bijection, cardinality is the count equality. Each is checked
by a separate function that re-implements the rule on the payload; none of
them calls the gate's own audit code.

## 3. Isolation rules (enforced by construction)

1. `emit` receives `&OwnershipInput`, `&[MirFunction]` and `&GateReport`. It
   cannot mutate anything the verdict depends on.
2. `emit` runs **after** the `GateReport` value is complete, and no code reads
   anything the shadow produced. The gate header contract ("never consults an
   oracle for the verdict") is unchanged.
3. Disabled unless `SHAHIN_WITNESS_DIR` is set. With the variable unset the
   only work is one environment lookup.
4. The body runs inside `catch_unwind`; the panic hook is replaced by a no-op
   for the duration of the shadow only, so a shadow panic cannot change
   stderr. Any failure is recorded under `failures/` and discarded.
5. Nothing is written to stdout or stderr by the shadow, ever.
6. Witnesses are built from sorted data and serialized by `serde_json`
   (BTreeMap ordering), so the same claim has the same bytes regardless of the
   compiler's nondeterministic function order (F-ORDER-1).

Environment:

| variable | effect |
|---|---|
| `SHAHIN_WITNESS_DIR` | enables the shadow; all output goes under it |
| `SHAHIN_WITNESS_FAULT=panic` | forces a panic inside the guarded body (N6 test only) |

## 4. The I3 oracle (out of process)

`tools/witness_oracle_ir.py` reads one manifest, its objects and the emitted
IR, and for every W1 witness checks the **other representation**:

* the named function exists in the IR;
* the number of `call void @shahin_free(...)` sites inside it, each preceded
  by `icmp eq i8* ..., null` and followed by `store i8* null, i8** ...`, is
  at least the number of scheduled sites in the witness;
* no free is unguarded and no guarded free lacks its null store;
* a function with zero scheduled sites has zero guarded frees.

Result classes: `PASS` (consistent), `VETO` (the IR contradicts the witness),
`UNAVAILABLE` (no IR / unparsable / no name mapping). A VETO is
counter-evidence; an unavailable oracle is not, and never becomes one.

This is a **lowering correspondence** check. It is not execution evidence
(B-3): the null guard means the IR cannot say which branch runs. It also
cannot see a scheduled site that was never lowered into any free -- that is
exactly what `NO_LOWERED_FREE` / `FEWER_FREES_THAN_SITES` catch.

`tools/witness_oracle_mutate.py` is the mandatory seeded-fault harness: eight
known-bad variants (removed free, removed guard, removed null store, removed
function, no-function IR, extra record, zero records, intact) must be
classified exactly as expected.

## 5. What Phase 0b does NOT do

1. It does not make any witness admissible. Admissibility needs the oracle,
   and the oracle runs after codegen; the gate cannot consult it. Every
   emitted witness says `admissible=false`,
   `inadmissible_reason=ORACLE_OUT_OF_PROCESS`, and records the oracle as
   `UNAVAILABLE`.
2. It does not change any verdict, diagnostic, error text or generated code.
3. It does not cover the other six obligations, or the parts of `OGA-DROP` that
   need W2/W4 (need-drop classification) or W5 (runtime events).
4. It does not persist a witness for a function the driver never reaches
   (Reject exits before codegen) -- those remain a measured gap.

## 6. Exit criteria for this scope

| # | criterion |
|---|---|
| 1 | the compiler builds with the shadow present |
| 2 | N1b: shadow on vs off, 667 fixtures, identical stdout, stderr, exit code and every file written to the working directory |
| 3 | N6: shadow forced to panic vs off, identical by the same four measures |
| 4 | N3/N5: compiler binary unchanged by the run; no repository writes |
| 5 | every emitted manifest is content-addressed and reproducible byte for byte |
| 6 | the I3 oracle runs on every compilation that reached codegen; PASS/VETO/UNAVAILABLE counts reported |
| 7 | the mutation harness catches every seeded fault with the expected code |
| 8 | zero `SATISFIED_BUT_SHADOW_FAIL` across the corpus, or every one explained |
| 9 | the admissibility gap is recorded, not papered over |

A failure of any of 2, 3, 5, 7 is a stop condition: the shadow is not
non-influential and must not proceed.

## 7. Non-claims

1. No verdict is produced by a witness.
2. No program is executed; no runtime property is claimed.
3. An oracle PASS does not grant anything (contract 7.2).
4. Coverage of one obligation does not imply coverage of the gate.
