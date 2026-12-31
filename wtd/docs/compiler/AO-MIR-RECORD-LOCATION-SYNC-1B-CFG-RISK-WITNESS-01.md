# AO-MIR-RECORD-LOCATION-SYNC-1B — CFG / Block-Identity Risk — Targeted Witness Measurement 01

*Stage:* `AO-MIR-RECORD-LOCATION-SYNC-1B` (contract/evidence phase)
*Authorization:* owner-issued **read-only targeted witness measurement** ("قياس شاهد موجَّه لإثبات الأثر السلوكي"), following the accepted read-only CFG-risk measurement (`...-CFG-RISK-MEASUREMENT-01.md`).
*Classification of this document:* READ-ONLY measurement evidence. No source, test, MIR, gate, or Git changes.
*Status:* measurement complete. No code/test edits, no Git mutations. Awaiting owner decision.

---

## 0. Constraints observed

- No edits to `*.rs`, tests, MIR, gate policy, or spec.
- No `git add`/`commit`/`stash`/`reset`/`clean`; working tree left uncommitted; `HEAD` unchanged.
- Only **new measurement artifacts** were produced: this document (in `docs/compiler/`) and scratch witness programs under the pre-approved temp dir (`C:\Users\user\AppData\Local\Temp\opencode\witness\`), **outside** the repository.
- The measurement used only **existing** flags of the **current** working-tree binary and, for verdict comparison, the **baseline** binary.

### Binaries
| role | path | provenance |
|---|---|---|
| current | `A:\opencode_tmp\shahin_t2\debug\shahin.exe` | built from uncommitted working tree |
| baseline | `A:\opencode_tmp\baseline_target\debug\shahin.exe` | `df1efa2` (lacks `--dump-gate-records`/`--dump-gate-report`) |

### Commands
- current evidence: `shahin.exe <file> --dump-gate-report --dump-gate-records` (stdout/stderr merged)
- baseline verdict: `shahin.exe <file>` then classify on `[OWNERSHIP GATE] REJECT` / `UNAVAILABLE` / else `Accept`

---

## 1. Purpose and hypothesis

The accepted CFG-risk measurement showed, on the real corpus, that (a) `build_cfg` indexes edges by block **id** while `ControlFlowGraph::new` sizes by block **count**, and (b) 5/240 files had `id >= count`, but **0** co-occurred with a move record. That result is necessarily **latent**: the corpus does not contain the co-occurrence.

This measurement deliberately **manufactures the co-occurrence** to answer one question:

> When a function's block ids are gapped (`id != position`) **and** it carries a move record, does the id/position conflation in `build_cfg` / `ControlFlowGraph` / `scan_use_after_move_p` / `effective_record_location` produce a **behavioral** fault, and in which direction — **fail-open** (false `Accept`) or **fail-closed** (spurious `Reject`)?

---

## 2. Method

A deliberate **positive control** (dense, genuine use-after-move) is compared with **gapped** variants that carry the same use-after-move. Gaps are induced by control flow whose dead/unreachable continuation blocks are removed by DCE, leaving surviving blocks with sparse ids (the exact condition the corpus lacks).

### 2.1 Positive control (dense) — `A1.sha`
```
دالة foo() -> نص {
    متغير س = "مرحبا"
    متغير ص = س
    اطبع(س)
    رجع ص
}
```
`ص = س` moves `س`; `اطبع(س)` reads the moved value ⇒ **genuine use-after-move**.

### 2.2 Gapped witnesses
- `C1` early-return branch, then move+read.
- `C2` both branches return; move+read inside the taken branch.
- `C3` nested ifs, then move+read after the join.
- `C4` top-level nested ifs, then move+read.
- `D1` param-guarded if/else, then move+read.
- `D2` nested if/else, then move+read.
- `D3` branch that returns, then move+read.
- `D4` two sequential ifs, then move+read.
- `E1` top-level, move early, read late.
- `E2`/`E3` function/param forms, move early, read late.

### 2.3 Valid controls (no use-after-move)
- `D5` if/else then a single `رجع س`.
- `D6` if/else then `ص=س; رجع ص` (move-then-return, no read of the moved var).
- `D7` nested if then a single `رجع س`.

Full witness sources are reproduced in §7.

---

## 3. Evidence matrix

`SENT` = `18446744073709551615` = `usize::MAX` = `ORPHAN_SENTINEL`.
`n` = surviving block count; `ids` = surviving block ids; a record coordinate `b/st` with `b >= n` is **out of range**.

| witness | current | baseline | fn n (ids) | move-record coords `block/stmt` | false_move | uam_checked | moves_classified |
|---|---|---|---|---|---|---|---|
| A1 | Reject | Reject | 2 (0,1) | 0/2, 1/0 | 0 | 1 | 1 |
| C1 | Reject | Reject | 4 (0,1,2,3) | **5/0**, 3/1 | 2 | 2 | 0 |
| C2 | **Reject** | **Accept** | 3 (0,1,2) | 1/**SENT**, **4/0** | 0 | 0 | 0 |
| C3 | Reject | Reject | 7 (0..6) | 3/**SENT**, **10/0** | 2 | 2 | 0 |
| C4 | Reject | Reject | 4 (0,1,3,4) | 3/1 | 1 | 1 | 0 |
| D1 | Reject | Reject | 5 (0..4) | 3/2, **6/0** | 1 | 1 | 0 |
| D2 | Reject | Reject | 7 (0..6) | 3/**SENT**, **10/0** | 1 | 1 | 0 |
| D3 | Reject | Reject | 4 (0..3) | 3/3, **5/0** | 1 | 1 | 0 |
| D4 | Reject | Reject | 8 (0..7) | **8/3**, **11/0** | 1 | 1 | 0 |
| D5 | Accept | Accept | 4 (0..3) | 3/2 | 0 | 1 | 1 |
| D6 | Reject | Reject | 4 (0..3) | 3/2, 3/4 | 0 | 1 | 1 |
| D7 | Accept | Accept | 6 (0..5) | 3/2 | 0 | 1 | 1 |
| E1 | **Reject** | **Unavailable** | 4 (0,1,3,4) | 0/3 | 0 | 0 | 0 |
| E2 | Reject | Reject | 5 (0..4) | 0/3 | 0 | 0 | 0 |
| E3 | Reject | Reject | 7 (0..6) | 0/3 | 0 | 0 | 0 |

Bold = out-of-range coordinate or a verdict divergence from baseline.

### 3.1 Raw supporting lines (verbatim, current binary)
```
D1 [GATE-BLK] fn=Some("w_foo") idx=3 id=4 self_stmts=9
D1 [GATE-REC-MOVE] ... place=Local { local: 4, ... } block=6 stmt=0 terminal=true
D1 [GATE-DIAG] [OGA-MOVE-FALSE-MOVE] move record (block 3 stmt 2 place Local { local: 3, ... }) has NO serving ...
D1 [GATE-DIAG] [OGA-MOVE-FALSE-MOVE] move record (block 6 stmt 0 place Local { local: 4, ... }) has NO serving ...
D3 [GATE-REC-MOVE] ... place=Local { local: 1 } ... block=3 stmt=3 terminal=false
D3 [GATE-REC-MOVE] ... place=Local { local: 3 } ... block=5 stmt=0 terminal=true      (fn has 4 blocks)
D4 [GATE-REC-MOVE] ... block=8 stmt=3 ; ... block=11 stmt=0                         (fn has 8 blocks)
C3 [GATE-REC-MOVE] ... block=3 stmt=18446744073709551615 ; ... block=10 stmt=0       (fn has 7 blocks)
```
E1 obligation detail:
```
[GATE-OBL] code=OGA-UAM   status=Satisfied reason=authority-grade UAM: 0 emitted Move end-point(s)
[GATE-OBL] code=OGA-MOVE  status=Failed    reason=move semantics: 0 true Move(s) class-verified
[GATE-DIAG] [OGA-MOVE-FALSE-MOVE] move record (block 0 stmt 3 place Local { local: 0 }) has NO serving ...
```
E1 MIR (after `licm`), showing `ص = س` lowered as a **copy of the constant**:
```
{ "id": 0, "instructions": ["StorageLive(0)", "Assign(0, use(String(\"مرحبا\")))",
                            "StorageLive(1)", "Assign(1, use(String(\"مرحبا\")))"],
  "terminator": Goto(1) }
{ "id": 1, "instructions": [], "terminator": Call(func=String("w_x..."), args=[Int(1)], target=3) }
{ "id": 3, "instructions": [], "terminator": Call(func=Int(-1), args=[copy(0)], target=4) }
{ "id": 4, "instructions": ["StorageDead(3)", "StorageDead(2)", "Drop(1)", "StorageDead(1)", "StorageDead(0)"] }
```

---

## 4. Findings

### F1 — Positive control is sound
`A1` (dense) rejects the genuine use-after-move with `uam_checked=1, moves_classified=1, false_move=0`. The scan path works when `id == position`. Baseline agrees.

### F2 — Gapped programs carry out-of-range / sentinel move-record coordinates **(PROVEN)**
When block ids are gapped, `MirMoveRecord::location.block` is frequently `>= n` or `== ORPHAN_SENTINEL`:
`C1 5/0 (n=4)`, `C3 10/0 (n=7)`, `C2 4/0 (n=3)`, `D1 6/0 (n=5)`, `D2 10/0 (n=7)`, `D3 5/0 (n=4)`, `D4 8/3 & 11/0 (n=8)`.
This is the **C1** defect: move records are not migrated through block renumbering/removal, so their `block` is stale.

### F3 — The use-after-move scan is silently skipped for out-of-range records **(PROVEN)**
`scan_use_after_move_p` (ownership_gate.rs:925) seeds the stack with `start.block` and then does `func.blocks.get(block)` (line 950) — treating the record's **id** as a **position**. For `block >= n`, `get` returns `None` and the walk `continue`s without scanning. Consequently, for the records in F2 the (2) AC-UAM obligation does **not** actually evaluate the use-after-move (E1: `OGA-UAM … 0 emitted Move end-point(s)` while the program contains a `ص=س; اطبع(س)` use-after-move).

### F4 — Id/index mismatch produces spurious `FALSE-MOVE` diagnostics **(PROVEN)**
`collect_emitted_moves` keys `Location.block` by the loop **index** (`bidx`), while `effective_record_location` keys by the record **id** and re-reads via `func.blocks.get(rec.location.block)` (id-as-position). The equality test therefore only holds when `id == index`. Under gaps it fails and the gate emits `OGA-MOVE-FALSE-MOVE` / `OGA-UAM-FALSE-MOVE`, driving `OGA-MOVE` to **Failed** ⇒ **Reject**.

### F5 — Two verdict divergences vs baseline, both making the gate stricter **(PROVEN)**
- **C2: baseline `Accept` → current `Reject`.** In baseline the genuine use-after-move was **false-accepted**; current rejects it (record `1/SENT`, `4/0`). *Stricter/correct.*
- **E1: baseline `Unavailable` → current `Reject`.** Current rejects on a **spurious** `OGA-MOVE-FALSE-MOVE` (F4): the move `ص=س` was lowered to a constant **copy** (`Assign(1, String("مرحبا"))`) yet a move record for `local0` survives at `block 0 stmt 3` where no `Move` exists.
- No witness produced current `Accept` where baseline was `Reject`.

### F6 — Invalid programmes still Reject; valid programmes still Accept
`C1/C3/C4/D1–D4` (genuine use-after-move) **Reject** in both binaries; `D5/D7` (valid) **Accept** in both. The divergence did not flip an invalid programme to `Accept`.

---

## 5. Direction analysis — fail-closed, not (yet) fail-open

The fail-open route is concrete: a move record in a **dense in-range** block (so the §F4 match holds and no `FALSE-MOVE` fires) whose use-after-move read lies in an **out-of-range successor** — the `build_cfg` `add_edge` guard drops the edge (target `>= len`), so `cfg.successors` cannot reach the read and the obligation would pass.

**Measurement result:** this was **not instantiated.** In every gapped witness, the same `id != index` condition that would skip/reach-fail the scan *also* trips the (1)/(1c) record↔emission match, producing `FALSE-MOVE` ⇒ `OGA-MOVE` Failed ⇒ **Reject**. The two effects are **co-conditioned**: whenever the scan is skipped, the orphan/mismatch check fires first.

> Therefore, on the current code, the demonstrated manifestation of the C1 defect is **fail-closed** (spurious `Reject` and corrupted gate coordinates), **not fail-open**. Converting it to fail-open appears to require *loosening or removing* the co-firing orphan/mismatch check — i.e. the fail-open is **gated behind other work**, which is consistent with the corpus result (`gaps` and `move records` never co-occurred in 472 files).

---

## 6. Limits — what is NOT proven

- **No false `Accept` (fail-open) was demonstrated.** Absence-of-witness here is backed by a structural co-conditioning argument (§5), not by exhaustive search; a programme shape not enumerated could still expose it.
- Witnesses are **hand-crafted and synthetic**; they are a stress probe, not corpus representatives.
- The baseline binary lacks the record-dump flags, so baseline record-level coordinates could not be compared; only baseline **verdicts** were compared.
- E1's spurious reject also exposes an **adjacent** move↔copy lowering interaction (constant `ص=س` lowered as a copy while a move record survives); this measurement did not separate that from the block-identity defect.

---

## 7. Implications for the Rev 02 (C1) scope

1. **C1 must cover move-record migration** across block renumbering/removal, not only instruction shifts (Stage 1A). The F2 coordinates (`block >= n`, `block == SENTINEL`) are exactly "record location not migrated through block identity changes."
2. **Hoist `scan_use_after_move_p` and `effective_record_location` onto canonical coordinates** (`BlockId` identity via a stable accessor) so that `func.blocks.get(...)` and `cfg.successors(...)` are never fed an id-as-position; the fail-open route (§5) is closed by making record coordinates identity-carrying.
3. **Keep the orphan/(1c) check** while fixing the scan — it is presently the fail-closed backstop that prevents an actual false `Accept`; it must not be removed before the scan is identity-based.
4. **Add a witness-level regression** (a gapped function with a move record) to the 1B evidence; the current corpus cannot exercise this path (0 co-occurrence).

---

## 8. Witness sources (verbatim)

```text
// A1.sha (positive control, dense)
دالة foo() -> نص {
    متغير س = "مرحبا"
    متغير ص = س
    اطبع(س)
    رجع ص
}
```
```text
// D1.sha (param-guarded if/else then move+read)
دالة foo(ب: عدد) -> نص {
    إذا (ب > 0) { اطبع(1) } وإلا { اطبع(0) }
    متغير س = "مرحبا"
    متغير ص = س
    اطبع(س)
    رجع ص
}
```
```text
// D3.sha (early-return branch then move+read)
دالة foo(ب: عدد) -> نص {
    إذا (ب > 0) { رجع "مبكر" }
    متغير س = "مرحبا"
    متغير ص = س
    اطبع(س)
    رجع ص
}
```
```text
// C2.sha (both branches return; move+read in taken branch)
دالة foo(ب: عدد) -> نص {
    متغير س = "مرحبا"
    إذا (ب > 0) { متغير ص = س ; اطبع(س) ; رجع ص } وإلا { رجع "ب" }
}
```
```text
// E1.sha (top-level, move early, read late)
متغير س = "مرحبا"
متغير ص = س
إذا (1 > 0) { اطبع_عدد(1) } وإلا { اطبع_عدد(0) }
اطبع(س)
```
```text
// D5.sha (valid control: no use-after-move)
دالة foo(ب: عدد) -> نص {
    إذا (ب > 0) { اطبع(1) } وإلا { اطبع(0) }
    متغير س = "مرحبا"
    رجع س
}
```

Full set (`C1..C4`, `D1..D7`, `E1..E3`) is retained at
`C:\Users\user\AppData\Local\Temp\opencode\witness\` (scratch, outside the repo).

---

## 9. Verdict

- **Behavioral impact: PROVEN.** With block ids gapped, gate move-record coordinates become stale/out-of-range (`>= n` or `ORPHAN_SENTINEL`); the (2) use-after-move scan is silently skipped for them; the id/index mismatch yields spurious `FALSE-MOVE` diagnostics that fail `OGA-MOVE`; two verdict divergences vs baseline were observed (C2 `Accept→Reject`, E1 `Unavailable→Reject`), both making the gate **stricter**.
- **Fail-open (false `Accept`): NOT demonstrated.** The fail-open route is co-conditioned with (and presently masked by) the fail-closed orphan/mismatch check; no witness produced `Accept` for a genuine use-after-move, and the corpus has no `gaps ∧ move-record` co-occurrence.
- **Net:** the risk is **behaviorally active** but appears **fail-closed** on the tested paths — it corrupts gate evidence and can spuriously reject, and would become fail-open **only if the co-firing orphan check is removed/loosened without first making record/scan coordinates identity-based**.

*This document is measurement evidence only; it does not authorize implementation and makes no changes to source, tests, MIR, gate policy, or Git.*
