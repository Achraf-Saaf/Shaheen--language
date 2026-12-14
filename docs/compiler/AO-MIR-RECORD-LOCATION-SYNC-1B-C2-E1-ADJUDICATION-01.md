# AO-MIR-RECORD-LOCATION-SYNC-1B — C2 / E1 Adjudication — Brief Measurement 01

*Stage:* `AO-MIR-RECORD-LOCATION-SYNC-1B` (contract/evidence phase)
*Authorization:* owner-issued **read-only brief measurement** ("تسوية C2/E1 أولًا (قياس موجز)"), issued after `...-CFG-RISK-WITNESS-01.md`.
*Classification:* READ-ONLY measurement evidence. No source, test, MIR, gate, or Git changes.
*Status:* complete. **Adjudicated — RATIFIED (owner, 2026-10-17):** adopt the coupling principle ("the two must land together"); see §6.

---

## 0. Constraints observed

- No edits to `*.rs`, tests, MIR, gate policy, or spec. No `git add/commit/stash/reset/clean`; `HEAD` unchanged.
- New artifacts only: this document and scratch probes under `C:\Users\user\AppData\Local\Temp\opencode\witness\` (outside the repo).
- Existing flags/binaries only (current working-tree exe; baseline `df1efa2` exe for verdict comparison).

---

## 1. Question

Following the witness measurement, two verdict divergences were flagged:

| witness | current | baseline |
|---|---|---|
| C2 | `Reject` | `Accept` |
| E1 | `Reject` | `Unavailable` |

Each is **not** a false `Accept`, but the direction of the divergence needed adjudication:

> Is the current `Reject` for C2 and E1 a **correct reject** (a genuine use-after-move) or a **new false reject** caused by the stale/out-of-range move-record mechanism?

---

## 2. Reference semantics — is `متغير ص = س` a move?

`س` is `نص` (String). A parameter-source probe with the same read shape:

```text
// U3
دالة foo(س: نص) {
    متغير ص = س
    اطبع(س)
}
```
Result: **`Reject`** (current **and** baseline), with compiler warnings
`⚠ … Local N used after move …` (count = 2) and `uam_checked=1`.

⇒ `متغير ص = س` **moves** `س` (String is linear / non-Copy), and reading `س` afterwards is a **genuine use-after-move**. The same moving semantics apply to a constant-initialised local; only the optimiser may fold the move (see §4).

Non-read controls:
- `T6` `س="مرحبا"; اطبع(س); اطبع(س); رجع س` → **`Accept`** (reads do not consume; the final `رجع` is the single move).
- `V5` `دالة foo(س: نص)->عدد { متغير ص = س ; رجع 1 }` (move a param, discard) → current **`Accept`**, baseline `Unavailable` (`moves_classified=1`).

So reads ≠ moves; `ص=س` is the move; a read of the moved var is a UAM.

---

## 3. C2 — `if / else` with a read-after-move in the taken branch

```text
// C2
دالة foo(ب: عدد) -> نص {
    متغير س = "مرحبا"
    إذا (ب > 0) {
        متغير ص = س
        اطبع(س)          // read of the moved value  ⇒ genuine UAM
        رجع ص
    } وإلا {
        رجع "ب"
    }
}
```
Evidence (current):
- verifier: `⚠ تحذير بعد canonicalize: w_foo: Local 1 used after move in b1 terminator` → the compiler's own move analysis reports the UAM.
- `OGA-UAM` = **Satisfied** (`authority-grade UAM: 0 emitted Move end-point(s)`), `uam_checked=0`.
- `OGA-MOVE` = **Failed** — `OGA-MOVE-FALSE-MOVE` for records `block 1 stmt 18446744073709551615` (`ORPHAN_SENTINEL`) and `block 4 stmt 0` (**`4 >= n=3`**, out of range).
- blocks: `n=3` (ids 0,1,2); the `block 1` terminator is `Call(target=4)` → an **out-of-range edge target** (dropped by `build_cfg`).

**Adjudication:** C2 contains a **genuine use-after-move** (verifier warning + reference semantics §2). Therefore current **`Reject` is CORRECT**; baseline `Accept` was a **false accept**. The reject is, however, carried by a **spurious `FALSE-MOVE`** on out-of-range/sentinel record coordinates — **sound verdict, unsound evidence** — and the UAM obligation did **not** actually run (`uam_checked=0`).

---

## 4. E1 — constant-initialised move, read after a folded branch

```text
// E1
متغير س = "مرحبا"
متغير ص = س
إذا (1 > 0) { اطبع_عدد(1) } وإلا { اطبع_عدد(0) }
اطبع(س)                       // read of the moved value
```
MIR after `licm`:
```text
id 0: ["StorageLive(0)", "Assign(0, use(String(\"مرحبا\")))",
       "StorageLive(1)", "Assign(1, use(String(\"مرحبا\")))"]   terminator Goto(1)
id 1: []                                                        Call(w_print, [1], target=3)
id 3: []                                                        Call(print, [copy(0)], target=4)
id 4: ["StorageDead(3)","StorageDead(2)","Drop(1)","StorageDead(1)","StorageDead(0)"]
```
Evidence (current):
- `OGA-MOVE` = **Failed** — `OGA-MOVE-FALSE-MOVE` for record `block 0 stmt 3` (in range, but the instruction there is `Assign(1, …)`, an **Assign**, not a `Move`).
- `OGA-UAM` = **Satisfied** (`0 emitted Move end-point(s)`), `uam_checked=0`.
- The source move `ص=س` was **constant-folded** into `Assign(1, "مرحبا")` (local0 never moved in MIR); no `used after move` warning is emitted.

**Adjudication:** under the source semantics of §2, `ص=س` moves `س`, so `اطبع(س)` is a **genuine use-after-move** ⇒ current **`Reject` is CORRECT**; baseline `Unavailable` was an incomplete verification. The reject is driven entirely by a **stale `MirMoveRecord`** whose serving `Move` was optimised away — **sound verdict, unsound evidence**; `OGA-UAM` did not run.

Cross-checks (all confirm the constant-move shape, not the gap, is what the record mechanism reacts to):
- `U1` (`س="مرحبا"; ص=س; اطبع(س)`, **no** gap) → Reject (both). `rec=0/2`.
- `U2` (same, inside a function) → Reject (both). `rec=0/2`.
- `V3`/`V4` (constant move, no read) → Reject (both) — a **pre-existing** constant-move/drop interaction, unchanged by the divergence.

---

## 5. Direction and the fail-open dependency

Neither C2 nor E1 is a **false reject**; both are **correct** rejects. But the correctness is **accidental**:

| witness | genuine UAM? | UAM obligation result | sole failing obligation | if the stale `FALSE-MOVE` is removed |
|---|---|---|---|---|
| U2 | yes | `Satisfied` (`uam_checked=0`) | `OGA-MOVE` | → **`Accept` (false accept)** |
| C2 | yes | `Satisfied` (`uam_checked=0`) | `OGA-MOVE` | → **`Accept` (false accept)** |
| E1 | yes | `Satisfied` (`uam_checked=0`) | `OGA-MOVE` | → **`Accept` (false accept)** |

For all three, `OGA-MOVE` (the stale `FALSE-MOVE`) is the **only** failing obligation, and the responsible `OGA-UAM` obligation reports **Satisfied** because it never evaluates the (folded-away) move. The genuine UAM is currently caught **only** by the stale-record accident.

> **Fail-open dependency (decisive):** the Rev 02 record migration / orphan retirement **removes the stale `FALSE-MOVE` signal**. Unless the same change also makes the UAM obligation evaluate these moves on canonical coordinates (and the folded move is preserved in MIR), U2/C2/E1 lose their only rejecting signal and flip to `Accept` — i.e. **the C1 fix, in isolation, converts a currently-correct (if accidental) `Reject` into a fail-open false `Accept`.**

This refines the earlier witness conclusion: the C1 defect is currently **fail-closed (Reject)**, but its **fix is fail-open** unless the UAM obligation is fixed with it. The two must land together.

> **RATIFIED (owner, 2026-10-17).** This coupling is adopted as a hard precondition — see §6.

---

## 6. Verdict

- **C2: correct reject. Not a false reject.** Genuine use-after-move; baseline `Accept` was a **false accept**. Reached via spurious `FALSE-MOVE` on out-of-range/sentinel coordinates.
- **E1: correct reject. Not a false reject.** Genuine use-after-move; baseline `Unavailable` was an incomplete verification. Reached via a stale record left by constant-folding.
- **No false reject and no new false accept** were found in this sample; both divergences are **soundness improvements** (baseline was unsound/incomplete).
- **But both rejects are evidenced unsoundly:** `OGA-UAM` did not run (`uam_checked=0`); the verdict rests on the stale `FALSE-MOVE` mechanism that Rev 02 will remove.
- **Actionable:** C1 (record migration) **must** ship together with (i) canonical-coordinate UAM evaluation and (ii) preservation of the move across the constant-folding path; otherwise the fix is fail-open. Add U2/C2/E1 as regression witnesses to the 1B evidence.

**Owner ruling — RATIFIED (2026-10-17).** The coupling principle is adopted as a hard
precondition. Any change that migrates/retires record coordinates (Rev 02 / C2) **must
land in the same change** as (i) UAM evaluation on canonical coordinates and
(ii) preservation of the move across the constant-folding path. A record-repair change
shipped without either is **fail-open** (it converts a correct, if accidental, `Reject`
into a false `Accept`) and is therefore **not authorized**. `U2`, `C2` and `E1` are
adopted as regression witnesses for the 1B evidence set.

---

## 7. Probes (verbatim)

```text
// U3 — reference semantics: ص=س moves س (warn "used after move")
دالة foo(س: نص) {
    متغير ص = س
    اطبع(س)
}
```
```text
// U2 — constant move + read, no gap (current Reject / baseline Reject)
دالة foo() {
    متغير س = "مرحبا"
    متغير ص = س
    اطبع(س)
}
```
```text
// V5 — move a param, discard (current Accept / baseline Unavailable)
دالة foo(س: نص) -> عدد {
    متغير ص = س
    رجع 1
}
```
Full probe set retained at `C:\Users\user\AppData\Local\Temp\opencode\witness\` (scratch, outside the repo).

*This document is measurement evidence only; it does not authorize implementation and makes no changes to source, tests, MIR, gate policy, or Git.*
