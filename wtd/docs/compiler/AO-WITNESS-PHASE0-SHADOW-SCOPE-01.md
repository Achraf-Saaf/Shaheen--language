# AO-WITNESS-PHASE0-SHADOW-SCOPE-01 -- Phase 0 shadow: scope, artifacts,
# non-influence protocol, rollback

**Date:** 2026-10-23.
**Stage:** Phase 0 (shadow) of the approved path
`Contract -> Shadow Implementation -> Evidence Review -> Approval Gate`
(owner ruling of 2026-10-23).
**Contract:** `AO-WITNESS-TCB-CONTRACT-01.md`, decisions D-1..D-6 approved
with the five standing conditions.
**Nature:** measurement only. **No compiler change. No verdict change. No
diagnostic change. No generated-code change.**

---

## 1. What this stage is, and what it deliberately is not

The contract defines a witness as a typed, canonical, checkable artifact. To
adopt it safely we first have to know **what the existing artifacts can
support**. That is the whole job of Phase 0.

Two possible shapes were considered:

| shape | compiler change | non-influence proof | what it can measure |
|---|---|---|---|
| **0a out-of-process (chosen)** | none | by construction: same binary, same inputs | reconstruction coverage, artifact agreement, shadow-vs-reported divergence |
| 0b in-compiler emission | new module + call site | requires an A/B on gate lines, IR hashes and exit codes | everything 0a does, plus per-compilation persistence (D-6) |

Phase 0a is chosen first because the owner's D-4 requires *proven* non-influence
"by comparing the two paths before declaring success". With 0a the proof is
trivial and total: the compiler binary is byte-identical to the pre-existing
build, so there is no path in which the shadow can influence anything. That
buys a clean baseline before any instrumentation exists.

**0a does not satisfy D-6** (persist a witness per successful compilation).
It persists one witness set per *corpus run*, not per compilation. This is
recorded as a gap, not a claim; it is the first item of Phase 0b.

---

## 2. Artifacts consumed (all pre-existing; C-B7 provenance included)

| artifact | produced by | availability | used for |
|---|---|---|---|
| `[GATE-REPORT]`, `[GATE-OBL]`, `[GATE-DIAG]`, `[GATE-INFO]`, `[GATE-STATS]` | `--dump-gate-report` (`src/main.rs:2472-2500`) | every fixture that reaches the gate | reported status and counters, comparison baseline |
| `[GATE-REC-SRC] phase=shipping`, `[GATE-REC]`, `[GATE-BLK]`, `[GATE-REC-DROP]`, `[GATE-REC-MOVE]` | `--dump-gate-records` (`src/main.rs:2501-2523`) | every fixture that reaches the gate | record side (the `retired` field is the C-B7-a rendering) |
| shipping MIR dump (`{:#?}`) | `--dump-after` (`src/main.rs:2531-2536`) | **only when the gate ACCEPTs** (a Reject/Unavailable exits at `src/main.rs:2526-2527`, before the dump) | emitted `Instruction::Drop` side |

The Accept-only limitation is structural, not a tool bug. It is the reason
`OGA-DROP/schedule-emission-1to1` is `NOT_RECONSTRUCTIBLE` on every non-Accept
fixture: the emitted side never reaches an artifact.

Every artifact used here is a build-time artifact. None of them is a runtime
observation, and nothing in this stage observes execution.

---

## 3. Sub-claims reconstructed in Phase 0a

The registry is the D-1 structure. Phase 0a declares a deliberately small
subset and names every gap.

| sub-claim | kind | rule reconstructed | available |
|---|---|---|---|
| `OGA-DROP/record-identity` | W1 | no duplicated `DropId` on the record side | Accept only (the id is not printed by the stderr record line; only the MIR dump carries it) |
| `OGA-DROP/schedule-emission-cardinality` | W1 | `count(non-retired records) == drop_sites_checked` | all verdicts |
| `OGA-DROP/schedule-emission-1to1` | W1 | every emitted `Drop` is served by a record of the same `(id, place)`, and every non-retired record is served by an emitted `Drop`; no identity reuse on either side (the rule stated at `src/ownership_gate.rs:3112-3185`) | Accept only |

Declared, not guessed:

| sub-claim | status | reason code |
|---|---|---|
| `OGA-DBLFREE/exactly-once-per-path` | NOT_RECONSTRUCTIBLE | `NO_CHECKER` -- needs the CFG fixpoint, which is not an artifact |
| `OGA-DROP/classifier-agreement` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs `TypePropertyMap` |
| `OGA-DROP/no-missing-drop` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs the local/init ledger |
| `OGA-MOVE/*` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs the canonical move facts |
| `OGA-BORROW/*` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs the canonical borrow table and the carrier |
| `OGA-PROV/*` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs the source spans |
| `OGA-UAM/*` | NOT_RECONSTRUCTIBLE | `NO_SOURCE` -- needs move end-points and uses |
| `OGA-NLL/*` | NOT_RECONSTRUCTIBLE | `NO_CHECKER` -- the storage-lifetime rule is not an artifact |

The gap list is the deliverable as much as the coverage is: it says exactly
which artifacts Phase 0b must add before the corresponding obligations can ever
require a witness.

---

## 4. Witness candidates and why they are inadmissible

For each function whose 1:1 check ran and closed, the tool emits an
`ao-witness/1` record with:

* `context_digest` = SHA-256 over the canonical claim + payload (program
  binding, per D-3);
* `producer.class = TOOL`, `producer.build` = SHA-256 of the compiler binary;
* `checks[0]` = the tool's own checker, with its implementation digest;
* `oracle.independence = "I1"`, `result = "INSUFFICIENT"`;
* `admissible = false`, `inadmissible_reason = "NO_ORACLE_I3"`.

This is deliberate. The contract's second key requires independence level I3
minimum; a cardinality cross-check over the same artifact family is I1. Marking
it inadmissible is the contract working as designed, and it demonstrates
D-2 in practice: a second view of the same evidence cannot grant anything.

---

## 5. Non-influence protocol (D-4)

Five tests. All are measurement, none require a compiler change.

| id | test | pass condition |
|---|---|---|
| **N1** | gate-line identity: for every fixture, run A (`--dump-gate-report` only) vs run B (`--dump-gate-report --dump-gate-records --dump-after <tmp>`); compare the `[GATE-*]` lines that existed before the shadow (REPORT/OBL/DIAG/INFO/STATS), byte for byte | 100% identical, 0 fixtures with any difference |
| **N2** | exit-code identity: same two runs | identical exit codes for every fixture |
| **N3** | binary immutability: SHA-256 of the compiler binary before and after the full run | unchanged, and equal to the recorded build digest |
| **N4** | determinism (D-5 "explained differences"): two full runs, canonical `shadow0.json` compared | byte-identical |
| **N5** | no repository writes: `git status --porcelain` before/after | the tool adds no entry; the only changes are the pre-existing uncommitted work |

N1 is the decisive test and it is not vacuous: `--dump-gate-records` *does*
append roughly one line per block and per record to stderr, and
`--dump-after` *does* write a file. If any of that leaked into the gate's own
lines or into the verdict, N1 would fail.

What N1/N2 cannot prove is stated honestly: the two runs are the same binary,
so N1 is evidence that *the artifacts* do not interfere, not that a future
in-compiler shadow would not. That is exactly why the in-compiler shape (0b)
needs its own N1..N5 with the shadow compiled in and disabled by a flag.

---

## 6. Finding taxonomy

| code | meaning | severity |
|---|---|---|
| `CARDINALITY_MISMATCH` | live record count != `drop_sites_checked` | high -- the two authorities disagree about how many destruction sites exist |
| `ONE_TO_ONE_GAP` | emitted Drop without a record, record without an emitted Drop, identity reuse, or a location pointing outside its block | high -- INV-D-I-3 did not close |
| `ARTIFACT_DISAGREE` | MIR dump record count != stderr record count | high -- one of the two artifacts is lying |
| `SITE_COUNT_DISAGREE` | MIR dump emitted-site count != `drop_sites_checked` | high |
| `SATISFIED_BUT_SHADOW_FAIL` | `OGA-DROP=Satisfied` while a reconstructed sub-claim fails | highest -- the reported verdict is unsupported by its own artifacts |
| `MIR_PARSE_FAIL` | the tool could not parse the dump | tool defect, must be zero before the run counts |
| `NO_GATE_REPORT` | the fixture never reaches the gate | not a finding (259/667 in the B1a corpus) |

`SATISFIED_BUT_SHADOW_FAIL` is the only code that would constitute counter-
evidence against a *reported* obligation; the others are internal
inconsistencies between artifacts the gate itself produced. None of them
changes a verdict: this stage reports, it does not decide.

---

## 7. Rollback

One file was added: `tools/witness_shadow.py`. Nothing else in the tree was
touched. Rollback is deleting that file and the output directory
(`A:\opencode_tmp\shadow0\`). No compiler change exists to revert, which is
the point of choosing 0a first.

---

## 8. Exit criteria for Phase 0 -> Evidence Review

Phase 0a is complete when, on the full corpus:

1. N1..N5 pass as defined above (N1 and N2 may only be run on the subset that
   reaches the gate; the count is reported);
2. `MIR_PARSE_FAIL = 0` on every fixture whose dump exists;
3. every `FAIL` and every `NOT_RECONSTRUCTIBLE` is listed with a reason code;
4. `SATISFIED_BUT_SHADOW_FAIL` is either zero, or each instance is documented
   as a finding with its fixture and both artifacts;
5. the coverage number is stated as a fraction of sub-claims, not as a
   percentage of obligations (an obligation is not "covered" by one of its
   sub-claims);
6. the D-6 gap (per-compilation persistence) is recorded as open.

Only then does this stage produce the Evidence Review record for the Approval
Gate.

---

## 9. Non-claims

1. No witness emitted here is admissible; every one is marked
   `admissible=false`.
2. Phase 0a does not prove drop correctness, exactly-once destruction, or any
   runtime property.
3. Phase 0a does not change, and cannot change, any verdict or diagnostic.
4. Phase 0a does not satisfy D-6 (per-compilation persistence).
5. The absence of a finding is not evidence of correctness; it is evidence
   that the two artifacts the compiler already produced agree.
6. No AI contribution is involved in producing or checking any witness here.
