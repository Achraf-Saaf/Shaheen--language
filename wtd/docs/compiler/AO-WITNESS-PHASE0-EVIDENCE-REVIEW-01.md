# AO-WITNESS-PHASE0-EVIDENCE-REVIEW-01 -- Phase 0a shadow, measured

**Date:** 2026-10-24 (runs executed in the session that began 2026-10-23).
**Stage:** Evidence Review, third step of the approved path
`Contract -> Shadow Implementation -> Evidence Review -> Approval Gate`.
**Scope record:** `AO-WITNESS-PHASE0-SHADOW-SCOPE-01.md`.
**Contract:** `AO-WITNESS-TCB-CONTRACT-01.md` (D-1..D-6 approved).
**Tool:** `tools/witness_shadow.py`, `witness_shadow@0.1.0`.
**Compiler changed:** **no**. The binary under test is a build of the current
tree with **zero source modifications** relative to the pre-existing state.

Identity of the measurement:

| item | value |
|---|---|
| compiler binary sha256 | `0F66288288B57265C07C5E205191C01E9205C21F1AB6CB9DCE044AE6626C411B` |
| tool source sha256 (`checker_digest`) | `5c7a3ff967a9f191457b14f62403657d18e28ca5f7d13e1122362d14cc3c3797` |
| corpus | 667 fixtures (653 in-repo `.sha`/`.wtd` + 14 probes) -- the B1a baseline set |
| runs | `corpus5` (determinism A), `corpus6` (determinism B), `n1` (non-influence) |

The corpus and the flag set are the same ones the B1a package used, so the
reported verdict distribution is comparable: **388 Accept / 20 Reject / 259
never reach the gate** -- identical to the B1a `B` build. The shadow did not
change a single verdict.

---

## 1. Exit criteria (scope section 8) -- result

| # | criterion | result |
|---|---|---|
| 1 | N1..N5 as defined | **PASS** (section 4) |
| 2 | `MIR_PARSE_FAIL = 0` | **PASS** -- 0 parse failures on 388 dumps |
| 3 | every FAIL and NOT_RECONSTRUCTIBLE carries a reason code | **PASS** (sections 2, 5) |
| 4 | `SATISFIED_BUT_SHADOW_FAIL` zero or documented | **PASS** -- zero |
| 5 | coverage stated per sub-claim, not per obligation | **PASS** (section 2) |
| 6 | D-6 gap recorded as open | **PASS as a record; D-6 itself is OPEN** (section 6) |

**Verdict on Phase 0a: COMPLETE AS A MEASUREMENT.** Not "successful" in the
sense of the witness layer being ready -- it is not, and section 2 shows why.

---

## 2. Coverage (the honest number)

| sub-claim | PASS | PASS but VACUOUS | NOT_RECONSTRUCTIBLE | FAIL |
|---|---|---|---|---|
| `OGA-DROP/record-identity` | 350 | 38 | 20 | 0 |
| `OGA-DROP/schedule-emission-1to1` | 350 | 38 | 20 | 0 |
| `OGA-DROP/schedule-emission-cardinality` | 408 | 0 | 0 | 0 |

Reading these numbers correctly:

* **38 "PASS" are vacuous.** Those fixtures produce a MIR with zero functions
  (module-only sources, mostly `src/stdlib/*`). A universal claim over an empty
  function set holds trivially. Counting them as coverage would inflate the
  result by 10 points; they are counted separately here and in
  `per_fixture.json`.
* **20 NOT_RECONSTRUCTIBLE are all Reject verdicts.** The driver exits at
  `src/main.rs:2526` before `--dump-after` runs, so the emitted-`Drop` side
  never reaches an artifact. This is structural, not a tool defect.
* **Real reconstruction coverage: 3 sub-claims of 1 obligation
  (`OGA-DROP`).** The other six gate-owned obligations
  (`OGA-PROV`, `OGA-UAM`, `OGA-MOVE`, `OGA-BORROW`, `OGA-NLL`, `OGA-DBLFREE`)
  have **zero** reconstructible sub-claims from the current artifacts. Their
  reason codes are in `per_fixture.json` / the scope record: `NO_SOURCE` where
  the canonical facts are not in any artifact, `NO_CHECKER` where the rule is a
  fixpoint rather than a record.

Volumes: 446 shipping functions, 446 witness candidates, 89 live drop records
and 89 emitted sites on the 350 fully-checkable fixtures (two independent
artifacts agreeing on every count), 558 retired records across 46 fixtures.

**No witness is admissible.** Every candidate carries
`admissible=false`, `inadmissible_reason=NO_ORACLE_I3`, because the only
independent view available is a cardinality cross-check over the same artifact
family (I1). This is D-2 working as intended: a second look at the same
evidence cannot grant anything.

---

## 3. Findings

### 3.1 A closed evidence claim was falsified (`E-B7-1` withdrawn)

The first run's most important result is not about the shadow at all.

`E-B7-1` recorded "no live `retired=Some` site observed". It is **wrong**. The
fixture the validation used, `compiler/span.sha`, has in the **shipping**
artifact 14 drop records: **10 `retired=Some(Unreachable)`**, 4 `retired=None`.
The pre-optimization dump of the same fixture has 14 `retired: None`, because
retirement happens in the pass pipeline -- so the validation read the case from
the wrong artifact and recorded a gap that did not exist.

Corpus-wide: 46 fixtures / 558 retired shipping records. C-B7-a is therefore
**PASS on live `Some` data**, and B-7 is 4/4.

Recorded in: `AO-B1A-NEXT-OBS-CB7-CLOSURE-01.md` section 7 (correction) and
`AO-B1A-NEXT-OBS-CB7-VALIDATION-01.md` (appended correction). No code changed.

### 3.2 The shadow's own first version was wrong, and the review caught it

v0.0 reported **28 `ONE_TO_ONE_GAP`** and 28 `SATISFIED_BUT_SHADOW_FAIL`.
Root cause: retired records keep `statement = 18446744073709551615`
(`usize::MAX`) as a sentinel, and their block may no longer exist. The tool
applied its location-sanity rule to retired records. The gate correctly
excludes them (`src/ownership_gate.rs:3098-3109`).

Fixed in v0.1 (skip retired records, skip the sentinel), rerun: **0 gaps on 408
fixtures**. Both numbers are kept here on purpose: a shadow that never reports
a false positive on its first version is usually not checking anything.

### 3.3 `F-ORDER-1`: the compiler is not order-stable across runs

Three consecutive compilations of `tests/features/test_mono_three_types.wtd`
produced three different MIR dumps (sha256 `AB7689B1...`, `77EED31F...`,
`94CDFA1C...`); the monomorphized functions appear in a different order each
time. Direct measurement, not an inference from the tool.

Consequences, all recorded rather than fixed:

1. byte-comparing artifacts across *separate* compilations is unsafe for
   generics-heavy fixtures -- comparisons must be within one build or
   content-sorted;
2. witness persistence (D-6) must be content-addressed by claim digest, which
   the contract already allows;
3. INV-W6 (determinism) must be read at the **claim** level, not at the
   artifact-stream level. The tool was made order-stable by sorting functions
   by name; that is a property of the tool, not of the compiler.

This is a reproducibility defect in the compiler, outside this package's
authorization. Recommended as a ticket, not a fix here.

### 3.4 Ten `Satisfied` obligations have no witness today (Phase 1 preview)

Ten fixtures report `OGA-DROP=Satisfied` while the overall verdict is Reject
caused by another obligation, and they produce no dump, so no witness exists
for them:

```
p8_overwrite_by_move.sha            compiler/combined.sha
compiler/lexer_state.sha            test_method_call_var.wtd
test_method_full.wtd                test_method_working.wtd
test_methods.wtd                    test_methods_simple.wtd
test_question_simple - Copie.wtd    test_question_simple.wtd
```

Under Phase 1 enforcement these ten obligation statuses would move
`Satisfied -> Unavailable` (reason `NO_WITNESS`) with **no verdict change**
(each program is already Reject). This is the D-5 transition set, measured
before enforcement, not after.

### 3.5 Zero artifact disagreements

The two independent artifacts (shipping MIR dump vs `[GATE-REC-*]` stderr)
agreed on every record and every site count on all 350 cross-checked fixtures
(`ARTIFACT_DISAGREE = 0`, `SITE_COUNT_DISAGREE = 0`,
`CARDINALITY_MISMATCH = 0`, `location_mismatch = 0`).

Read precisely: this says the gate's own accounting is internally consistent.
It does **not** say the drops are correct or that they execute.

---

## 4. Non-influence (D-4) -- measured

| test | method | result |
|---|---|---|
| **N1** | 667 fixtures, run A `--dump-gate-report` vs run B `--dump-gate-report --dump-gate-records --dump-after <tmp>`; every pre-existing `[GATE-*]` line compared | **0 line differences**; 408 fixtures produced 9 to 501 gate lines each (median 9) -- not an empty comparison |
| **N2** | exit codes of the same two runs | **0 differences** |
| **N3** | sha256 of the compiler binary before/after the full run | `0F662882...` unchanged; no source file modified |
| **N4** | two full runs, `shadow0.json` compared | **byte-identical**, sha256 `ECEDAFEDADC993E7DAB1DA50470141D967062E6204868D53611333AACFFBBFC1` |
| **N5** | `git status --porcelain` before/after the run | identical set (233 entries); the tool writes only under `--out` |

N1 is the decisive one and it is not vacuous: `--dump-gate-records` appends
about one line per block and per record to stderr, and `--dump-after` writes a
file. None of that reached the gate's lines or the verdict.

**Limit stated honestly:** N1 compares the *same binary* with and without extra
output flags. It proves the artifacts do not interfere; it does not prove a
future in-compiler shadow would not. That shape needs its own N1..N5 with the
shadow compiled in and disabled by a flag.

---

## 5. What this buys the contract

1. **D-2 is not theoretical.** Every candidate was rejected for `NO_ORACLE_I3`
   even though its own checker passed. The asymmetry held with no exception.
2. **The registry must be explicit (D-1 confirmed empirically).** Three
   sub-claims of one obligation were reconstructible; everything else was
   `NO_SOURCE`/`NO_CHECKER`. A single witness per obligation would have
   "covered" `OGA-DROP` while proving one third of it.
3. **`NOT_RECONSTRUCTIBLE` is a usable status.** It named the exact artifact
   that is missing, per obligation, without inventing a verdict.
4. **D-6 needs content addressing.** F-ORDER-1 forces it; the "reference
   storage" allowance in D-6 is the right shape.

---

## 6. Open items (not closed by this record)

| id | item | state |
|---|---|---|
| **D-6** | persist accepted witnesses per successful compilation, with context digest, versions and claim reference | **OPEN** -- Phase 0a persists per run, not per compilation |
| **F-ORDER-1** | nondeterministic monomorphized-function order | measured, ticket recommended, not fixed |
| **COV-1** | 6 of 7 obligations have no reconstructible sub-claim | open by design; needs Phase 0b artifacts |
| **COV-2** | 20 Reject fixtures have no emitted-side artifact | structural (`src/main.rs:2526`); a Phase 0b emission point would fix it |
| **VAC-1** | 38 zero-function fixtures satisfy vacuously | recorded; the contract should decide whether vacuous satisfaction is counted as coverage (recommendation: never) |

---

## 7. Recommendation

**Do not request Phase 1.** The evidence supports exactly one conclusion: the
out-of-process reconstruction is sound, non-influential, deterministic at the
claim level, and sufficient to measure -- and it covers one third of one
obligation.

The next step, if the owner authorizes it, is **Phase 0b**, with this scope:

1. emit W1 and W3 witnesses from inside the gate, after the verdict is
   finalized, guarded so that any shadow error is recorded and never alters the
   verdict (the exact failure mode N1 measures today);
2. persist accepted witnesses per compilation, content-addressed (D-6);
3. add the I3 oracle for W1 (emitted IR as a different representation) and the
   mandatory mutation harness (contract section 7.3);
4. re-run N1..N5 against the instrumented binary, plus a new N6: with the
   shadow forced to panic, the compiler output must be byte-identical to the
   shadow-disabled run.

Phase 0a itself is closed as **MEASURED**. Its one substantive discovery is
that a previously closed evidence claim was false -- which is the strongest
argument for the witness layer that this project has produced so far.

---

## 8. Evidence files

| file | content |
|---|---|
| `evidence/shadow0/summary.json` | aggregate counts, build/checker digests |
| `evidence/shadow0/per_fixture.json` | 408 rows: verdict, obligation status, sub-claim status, vacuous flag, retired count, witness count, findings |
| `evidence/shadow0/witness_sample_kaf.json` | one complete `ao-witness/1` candidate (`OGA-DROP/schedule-emission-1to1`, 2 records / 2 sites) |
| `evidence/shadow0/n1_summary.json` | N1/N2 result |
| `evidence/shadow0/determinism.json` | N4 result and hashes |
| `tools/witness_shadow.py` | the measuring tool (standalone, reversible) |

---

## 9. Non-claims

1. No witness here is admissible; the layer is not in force.
2. No program was executed; no runtime, leak, or double-free claim is made or
   strengthened.
3. Coverage of one third of one obligation is not coverage of the gate.
4. Zero findings is not evidence of correctness; it is evidence that the
   compiler's own artifacts agree with an independent reconstruction of
   themselves.
5. No AI contribution was involved in producing or checking any witness.
6. No Git operation was performed.
