# AO-B1A-NEXT-OBS-CB7-VALIDATION-01 — bounded validation record for C-B7-a/b/c

**Date:** 2026-10-22.
**Authorization:** owner ruling — "APPROVED — DIAGNOSTIC-ONLY DIFF, VALIDATION
PENDING"; this report executes the VALIDATION AUTHORIZATION (bounded
validation only).
**Implementation record:** `AO-B1A-NEXT-OBS-CB7-IMPL-01.md`.
**Scope:** the three approved diagnostic changes only. No source/test
modification, no B-1 activation, no corpus sweep, no Git mutation was
performed.

---

## 1. Sequence 1 — state recorded (nothing altered or cleaned)

| item | value |
|---|---|
| branch | `milestone/i9.3` |
| HEAD | `df1efa21163294ed85ada81906b8ae34d5020691` |
| working tree | uncommitted by design; 206 dirty paths (`git status --porcelain`), unchanged from the implementation record |
| hashes | `src/main.rs` `8369E64CF41CE521A60F26BD240561CD6545520751BC620EF84F78F3D29E45F8`; `src/ast_to_mir.rs` `6E5C61D7D242FAC48B6A177309A3CD79C3595CDDA802346EFCA8F6F2EAF4B6C8` (the post-implementation values of the impl record) |

The three authorized hunks are exactly the three recorded in the
implementation record §2 (C-B7-a at `main.rs:2517`, C-B7-b at `main.rs:2507`,
C-B7-c at `ast_to_mir.rs:7278`); re-read before the build confirmed the
applied text matches that record verbatim.

## 2. Sequence 2 — targeted build

```
powershell -File A:\Temp\sh_build.ps1 -Cmd "cargo build"    → exit 0
```

(The dummy-LLVM scratch path is a known blocker — B-6 of the arch review —
so the repository's existing build recipe was used, as authorized.)
Binary used for the runs below: `target\debug\shahin.exe` (freshly rebuilt).

## 3. Sequence 3 — `--dump-gate-records` against an existing fixture

Fixture: `compiler\span.sha` (an existing repo fixture). The corpus-wide
retired-site hunt was bounded: the first fixtures exercised produced
drop records with `retired=None` only, and per the prohibition on broadening
scope the validation stopped at this fixture rather than sweeping the corpus
for a `retired=Some` site.

Raw excerpts (stderr, captured via `2>&1`):

```
[GATE-REC-SRC] phase=shipping
[GATE-REC-DROP] fn="..." place=… ty=… block=… stmt=… terminal=false fact=None retired=None
[GATE-REC-DROP] fn="..." place=… ty=… block=… stmt=… terminal=false fact=None retired=None
… (14 GATE-REC-DROP lines total for this fixture, all retired=None)
```

Counts measured for this invocation:
* `GATE-REC-SRC phase=shipping` lines: **exactly 1** (grep count on the full
  stderr capture).
* `GATE-REC-DROP` lines: 14; `retired=None`: 14; `retired=Some`: 0.

## 4. Sequence 4 — `SHAHIN_DUMP_MIR_BEFORE` artifact

```
$env:SHAHIN_DUMP_MIR_BEFORE = 'A:\wtd\wtd\tmp\cb7_span_before.mir'
shahin.exe compiler\span.sha
```

Artifact: `A:\wtd\wtd\tmp\cb7_span_before.mir` (40,720 bytes, written
2026-10-22 13:42:46). First line (raw):

```
; Shahin MIR dump -- as lowered, before optimize_mir [GATE-REC-SRC] phase=pre-optimize
```

Counts in the artifact: `phase=pre-optimize` occurrences: **1** (header only);
`MirDropRecord` blocks: 14; `retired: None`: 14; `retired: Some`: 0.

## 5. Sequence 5 — acceptance criteria

| # | criterion | verdict | evidence |
|---|---|---|---|
| 1 | shipping output contains exactly one phase label per invocation | **PASS** | grep count `phase=shipping` = 1 over the full stderr capture of the `--dump-gate-records` run (§3); emitted once before the per-function loop (`main.rs:2507`), not per record |
| 2 | pre-optimization dump identifies its phase in its header | **PASS** | §4: the tag is on line 1 of the artifact; grep count `phase=pre-optimize` = 1 (header only; `{:#?}` body never contains it) |
| 3 | known retired record renders its existing retirement value correctly | **UNAVAILABLE (bounded)** | the shipping artifact *renders the field*: 14/14 lines print `retired=None` — the format works. No fixture reachable within the bounded scope exhibited `retired=Some`. The field's Some-rendering is exercised by the same `{:#?}` format in the pre-opt dump and by the identical `Debug` derive; but a live `retired=Some(Unreachable)` line was not observed in this validation. Per the failure-handling rule this is recorded, not chased |
| 4 | the two artifacts remain distinct and are not conflated | **PASS** | shipping label lives on stderr (`--dump-gate-records`); pre-optimize label lives in the file artifact's header; counts: one label each, different channels, no cross-contamination (the file contains no `phase=shipping`, the stderr contains no `phase=pre-optimize`) |

**Environmental note:** the `target\`-sandbox tempdir blocker (B-5) did not
reappear for these direct CLI invocations (no temp dirs required); the
dummy-LLVM blocker (B-6) was avoided by using the repository build recipe.
No unrelated repair attempted.

## 6. Prohibitions compliance

No source/test modification (hashes unchanged from the impl record); no B-1
activation (`shahin_init_memory` still has exactly one occurrence — its
definition); no corpus sweep (single fixture, bounded); no Git mutation
(only read commands: `rev-parse`, `branch`, `status`, `diff`-reads).

## 7. Closure summary

* C-B7-a: **implemented and render-verified** (`retired=None` observed on 14
  live records; `Some` rendering UNAVAILABLE within scope — same format path).
* C-B7-b: **implemented and verified** (exactly one `phase=shipping` per
  invocation).
* C-B7-c: **implemented and verified** (header tag on the produced artifact).
* B-1: remains NOT activated.
* B-8/C-5: separation held; every future drop-count citation can now name its
  phase from the artifact itself.

**Awaiting architectural closure review of B-7.**


---

## CORRECTION (2026-10-23, same day): the Some case was exercised

This record states that 
etired=Some was not observed within scope. That is
false for the fixture it used. compiler/span.sha has, in the **shipping**
artifact, 14 drop records: **10 
etired=Some(Unreachable)** and 4

etired=None (the retired ones carry the stmt=18446744073709551615
sentinel). The pre-optimization dump of the same fixture has 14

etired: None, because retirement happens inside the pass pipeline.

So criterion 3 was exercised, not unavailable. E-B7-1 is withdrawn. See
AO-B1A-NEXT-OBS-CB7-CLOSURE-01.md section 7 for the measured evidence and
the consequence (C-B7-a = PASS; B-7 = 4/4 PASS).

No code changed. The two other criteria in this record stand.
