# AO-B1A-NEXT-OBS-CB7-CLOSURE-01 -- conditional closure of B-7 within scope

**Date:** 2026-10-23.
**Decision authority:** owner ruling of 2026-10-23 (this record).
**Scope closed:** C-B7-a, C-B7-b, C-B7-c only -- the three diagnostic changes
of `AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01.md` (OPTION 1).
**Evidence base:** `AO-B1A-NEXT-OBS-CB7-IMPL-01.md` (implementation) and
`AO-B1A-NEXT-OBS-CB7-VALIDATION-01.md` (bounded validation).

---

## 1. Decision

**B-7 is CLOSED -- WITHIN SCOPE, WITH ONE DOCUMENTED UNAVAILABLE.**

The three validation criteria that could be exercised passed. The fourth
(`retired=Some` rendering on a live record) is recorded as **UNAVAILABLE**: no
fixture reachable inside the bounded scope exhibited a retired drop site. It is
not chased before closure; it is carried as a separate evidence gap.

This closure does **not** claim that the observability mechanism is complete.
It closes the three authorized diagnostic changes and nothing else. B-1
(runtime deallocation channel) remains not activated; no runtime evidence
exists; no claim of runtime verification is made.

---

## 2. What is actually closed

| id | change | validation result | status |
|---|---|---|---|
| C-B7-a | `retired={:?}` added to `[GATE-REC-DROP]` (`src/main.rs`) | the field renders on 14 live records, all `retired=None`; `Some` rendering not observed | **PASS (render path), UNAVAILABLE (Some case)** |
| C-B7-b | `[GATE-REC-SRC] phase=shipping` emitted once per invocation | exactly 1 occurrence in the full stderr capture | **PASS** |
| C-B7-c | `phase=pre-optimize` tag in the `SHAHIN_DUMP_MIR_BEFORE` header | tag present on line 1 of the produced artifact; exactly 1 occurrence | **PASS** |

Change surface, re-verified at closure time (sha256, measured 2026-10-23):

| file | sha256 | relation to the implementation record |
|---|---|---|
| `src/main.rs` | `8369E64CF41CE521A60F26BD240561CD6545520751BC620EF84F78F3D29E45F8` | identical to the post-implementation value |
| `src/ast_to_mir.rs` | `6E5C61D7D242FAC48B6A177309A3CD79C3595CDDA802346EFCA8F6F2EAF4B6C8` | identical to the post-implementation value |

No drift occurred between validation and closure. No file was modified by this
closure record.

---

## 3. The UNAVAILABLE case, recorded as a separate gap

**Gap id:** `E-B7-1`.
**Statement:** a live shipping-MIR drop record with
`retired = Some(DropRetireReason::Unreachable)` was not observed.

What is established:
* the format path renders the field (`retired=None` on 14 records);
* the field is read from the existing `MirDropRecord.retired`
  (`src/mir.rs`), not computed or synthesized;
* the pre-optimization dump renders the same field via `{:#?}`, with
  `retired: None` on 14 records in the same fixture.

What is **not** established:
* that a `Some` value renders correctly in the shipping artifact;
* that the fixture used (`compiler/span.sha`) is representative;
* that retirement is observable at all for the fixtures the evidence work
  will need.

Why it is not chased now: the owner ruling of 2026-10-23 bounds this closure to
the authorized scope and forbids broadening it to hunt for the case. The gap is
carried, with a defined trigger: the first evidence run that needs a retired
site must either exhibit `E-B7-1` or record it again.

---

## 4. What this closure does not touch

| item | state after closure |
|---|---|
| B-1 (`shahin_init_memory` activation) | **not activated**. `shahin_init_memory` still has exactly one occurrence in the tree -- its definition (`src/qamar/runtime.c:1218`); the generated `main` still emits no call, so `atexit(shahin_check_leaks)` is still not registered. |
| runtime deallocation evidence | **none**. No program was compiled, linked, or run. |
| execution outside the sandbox | **not authorized** by this ruling. The alternative environment, its permissions, and its file scope must be defined first. |
| corpus sweep | **not performed**. The validation was a bounded single-fixture check, as authorized. |
| B1a | unchanged: `CLOSED -- MEASURED, EXECUTION UNVERIFIED`. |
| Git | no operation performed. |

---

## 5. Non-claims

1. This closure is not a statement that the observability layer is complete.
2. `UNAVAILABLE` for `E-B7-1` is not a failure of the change and not a pass:
   it means the property was not exercised.
3. The presence of a phase label does not make either artifact authoritative;
   it only makes provenance machine-checkable.
4. No record produced by the observer is a runtime observation. Every record
   remains `OBSERVED (build-time artifact)` or `EXPECTATION`, per the arch
   review's C-1.
5. No accepted program was executed, so no leak, double-free, or lifetime
   claim is strengthened by this closure.

---

## 6. Next item

Per the owner ruling of 2026-10-23, the planning order is fixed:

1. witness contract + TCB (next deliverable);
2. independent oracle;
3. AI guardian -- only after (1) defines exactly what it may propose and what
   the kernel can prove.

`AO-WITNESS-TCB-CONTRACT-01.md` is that next deliverable.

---

## 7. CORRECTION (2026-10-23, same day): `E-B7-1` is WITHDRAWN

Section 3 above recorded `E-B7-1` as an unexercised property. That record was
wrong, and the error is corrected here rather than edited away.

**Measured fact.** The fixture used by the validation itself,
`compiler/span.sha`, *does* contain live retired records in the **shipping**
artifact:

```
[GATE-REC-DROP] fn=... block=6 stmt=18446744073709551615 terminal=false \
    fact=None retired=Some(Unreachable)      (10 lines)
[GATE-REC-DROP] ... retired=None              (4 lines)
```

14 shipping records: **10 `retired=Some(Unreachable)`, 4 `retired=None`.**

**Why the validation said otherwise.** It read the `Some` case from the
**pre-optimization** dump (`SHAHIN_DUMP_MIR_BEFORE`), where all 14 records are
`retired: None` -- retirement happens inside the pass pipeline, between that
dump and the shipping MIR. The `retired=None` observation was therefore true
of the pre-optimize artifact and false of the shipping artifact that C-B7-a's
formatting applies to. This is exactly the pre-optimize/shipping distinction
that C-B7-c's phase label exists to make visible; the label was added by this
same package but was not used when reading the case.

**Consequences.**

| item | before | after |
|---|---|---|
| C-B7-a `Some` rendering | UNAVAILABLE (bounded) | **PASS** -- observed on 10 live shipping records in `compiler/span.sha` |
| `E-B7-1` | open evidence gap | **withdrawn** -- not a gap; an artifact-selection error |
| B-7 criteria | 3 PASS + 1 UNAVAILABLE | **4 PASS** |

Corpus-wide, independent of this fixture: 46 fixtures carry 558
`retired=Some` shipping records (measured by the Phase 0 shadow run of
`tools/witness_shadow.py`, 667 fixtures, 2026-10-23). The rendering path is
therefore exercised well beyond a single case.

**What this correction does not change.** No code was modified: the
`src/main.rs` and `src/ast_to_mir.rs` digests in section 2 remain current. The
other two criteria (C-B7-b, C-B7-c) stand as validated. B-7 remains closed
within scope.

**Methodological note.** A closed record's evidence claim was falsified by an
independent reconstruction of the same artifacts -- not by a new experiment.
That is the first measured result of the Phase 0 shadow
(`AO-WITNESS-PHASE0-SHADOW-SCOPE-01.md`), and it is the intended failure mode
of the design: cheap to find, impossible to silently absorb.

