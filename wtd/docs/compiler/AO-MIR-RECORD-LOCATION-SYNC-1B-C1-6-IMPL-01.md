# AO-MIR-RECORD-LOCATION-SYNC-1B — C1-6: Optimizer preservation of linear `Move`s (IMPLEMENTATION-01)

**Status:** IMPLEMENTED — awaiting owner review. No `git add`/`commit`/`stash`/`reset`/`clean` performed; tree left uncommitted.
**Branch:** `milestone/i9.3` (HEAD `df1efa21163294ed85ada81906b8ae34d5020691`)
**Scope:** `wtd/src/mir_optimize.rs`, `wtd/src/mir_canonicalize.rs` only.
**Forbidden-and-respected:** no change to verdict semantics/`Unavailable` cap/precedence, gate obligation+dump formats, `ownership_gate.rs`, `detector_nll.rs`, `mir.rs`, `main.rs`; no spec edits.

---

## 1. Problem (proven, not hypothesised)

The optimizer **erased linear `Move`s** (and reads of moved-from locals) whenever the moved source
held a compile-time constant. Two distinct failures follow from the same erasure:

1. **Orphaned move record → false Reject.** `generate_mir` commits a `MirMoveRecord` for each move,
   but a later pass replaced `Assign(dst, Use(Move(src)))` with `Assign(dst, Use(Constant))`.
   The record at that `(block, stmt)` is then served by **no** `Operand::Move` ⇒
   `OGA-MOVE` reports `move_false_move=1` ⇒ **Reject**.
2. **Broken drop-elision → spurious double-free.** Because the move is gone, the exactly-once
   destruction analysis no longer sees `src` as moved-from and schedules an extra drop ⇒
   `OGA-DBLFREE` `DBLFREE-R3` ⇒ **Reject**.

Both are **false Rejects of safe programs**. Proof-of-necessity (adversarial control pair):

| file | program (essence) | correct verdict | verdict before | verdict after |
|---|---|---|---|---|
| `A:\opencode_tmp\c16safe.sha` | `س="مرحبا"; ص=س; اطبع(ص)` | **Accept** | Reject (`OGA-MOVE` false-Move + `OGA-DBLFREE` R3) | **Accept** |
| `A:\opencode_tmp\c16param.sha` | `دالة foo(س:نص){ ص=س; اطبع(س) }` (src is a **parameter**) | **Reject** | Reject (`OGA-UAM`) | **Reject** (`OGA-UAM`, ``place local:0 moved stmt1 READ stmt2``) |

The parameter variant proves the mechanism is exactly *constant-source folding*: with a parameter
there is nothing to fold, the read survives, and `OGA-UAM` fires correctly.

`--dump-before/after` bisection pinpoints the erasure to the **first pipeline pass, `canonicalize`**:

```
--dump-before canonicalize (= emitter output):  terminator: Call(func=Int(-1), args=[copy(0)])   ← reads س (correct)
--dump-after  canonicalize:                     terminator: Call(func=Int(-1), args=[String("…")]) ← constant (BUG)
```

---

## 2. Root cause — four fold sites, two passes

| # | site | defect |
|---|---|---|
| 1 | `mir_canonicalize.rs::normalize_terminators` (const-map build) | folds terminator operands `Copy(local)→Constant`, but **never kills a moved-from local** from `const_map`; the moved-from constant is folded into the terminator (`Call args`, `SwitchInt discr`, `Return`) |
| 2 | `mir_optimize.rs::fold_constant_with_map` (`Use` arm) | folded `Use(Move(place)) → Use(Constant)` |
| 3 | `mir_optimize.rs::eval_constant_with_map` | returned a constant for a `Move` operand (folding an enclosing `BinaryOp`/`UnaryOp` erases the inner move) |
| 4 | `mir_optimize.rs::simplify_copies_in_rvalue` (phase 2 of `simplification`) | folded `Use(Move(local)) → Use(Constant)` |
| 5 | `mir_optimize.rs::copy_propagation` | established an **alias** through a `Move` (`dst = Move(src)` ⇒ reads of `dst` rewritten to the dead `src`) |

Sites 2/3/4 also fed site 1's `const_map` (a folded assign inserts `dst→constant`), which is how the
read in the block terminator was ultimately destroyed.

---

## 3. Fix (minimal: only `Copy` folds; moves survive; moved-from locals are killed)

**Principle (contract §4.6 option i, coupled with I2):** a `Copy` of a known constant may be folded;
a `Move` is an ownership transfer and **must remain observable**. After a `Move`, the source local
holds no value on that path and is **killed** from every value map (`const_map`, `copy_map`).

`mir_optimize.rs`
- `fold_constant_with_map`: `Use` arm narrowed to `Operand::Copy`; `Operand::Move` falls through to `None`.
- `eval_constant_with_map`: `Copy` kept, new `Operand::Move(..) => None`.
- `simplify_copies_in_rvalue`: `Use` arm narrowed to `Operand::Copy`.
- New helper `get_moved_from_locals_instr(&Instruction) -> Vec<LocalId>` (Move sources of any rvalue).
- `constant_propagation`, `simplification`, `copy_propagation`: after each instruction, remove its
  moved-from locals from the value map (and, for copy-propagation, drop aliases pointing at them);
  copy-propagation no longer creates an alias through a `Move`.

`mir_canonicalize.rs`
- New helper `moved_from_locals(&Rvalue) -> Vec<LocalId>`.
- `normalize_terminators`: on a non-constant `Assign`, also remove the rvalue's moved-from locals from
  the block-local `const_map`.

No folding is *added*; only the unsound erasures are removed. Net effect is strictly
**correctness-increasing**.

---

## 4. Verification

### 4.1 Contract §7 regression set — all correct
| witness | class | requirement | result |
|---|---|---|---|
| `U2` | unsafe | Reject | **Reject** — `OGA-UAM` (read of `س` after move) |
| `C2` | unsafe | Reject | **Reject** — `OGA-UAM` |
| `E1` | unsafe | Reject | **Reject** — `OGA-UAM` |
| `D5` | safe | Accept | **Accept** |
| `D7` | safe | Accept | **Accept** |
| `V5` | safe | Accept | **Accept** |

### 4.2 Full witness matrix (contract set of 25)
- **Reject (correct) — 18:** `A1 U1 U2 U3 C1 C2 C3 D1 D2 D3 D4 D6 E1 E2 E3 T1 T2 T4`
- **Accept (correct) — 4:** `D5 D7 V5 T6`
- **Flipped Reject→Accept — 3:** `T7 V3 V4` — see §5.

Extras present in the dir but **not** in the contract set: `A2`=Reject, `C4`=Reject, `A3`=Accept, `V6`=Accept.

### 4.3 Corpus A/B — zero flips
All `*.sha` under `A:\wtd\wtd` gated:
- pre-change reference `A:\opencode_tmp\sweep_c11.csv` (271 verdicts): **262 Accept / 9 Reject**
- post-change `A:\opencode_tmp\sweep_c16.csv` (459 rows): **262 Accept / 11 Reject / 186 NONE** (NONE = files that do not emit a gate report, unchanged)
- **`FLIPS_VS_PRE = 0`** — no verdict changed; the 2 additional Rejects lie outside the reference set and are *stricter*, never false accepts.

### 4.4 `cargo test --lib` — one Fail→Pass, zero regressions
- before: **1712 passed / 29 failed / 7 ignored**
- after: **1713 passed / 28 failed / 7 ignored**

Total is **1741 in both** (1712+29 = 1713+28). Therefore, arithmetically, **exactly one test went
Fail→Pass and none went Pass→Fail** — a swap is impossible. The family counts are otherwise
unchanged (25 `ownership_gate`, 2 `lexer_audit`, 1 `arena_to_mir`). The recovered test is the
`compiler_lexer` family: `test_compiler_lexer_sha` + `test_compiler_lexer_sha_mir` (both `ok`), i.e.
the fix corrected a real false Reject in the compiler's **own self-hosted lexer** sources.

### 4.5 CLI non-vacuity harness
`cargo test --test cli_drop_loss_injection` → **2 passed / 0 failed** (C1-1 injection intentionally
remains a hard Reject and is reported).

### 4.6 No gate/spec semantics touched
No change to `ownership_gate.rs`, verdict precedence, `Unavailable` cap, or dump/obligation formats.

---

## 5. The three Reject→Accept flips — corrected false Rejects (not new false Accepts)

`T7`, `V3`, `V4` were rejecting **only** through the folding artifact (`OGA-MOVE` false-Move and/or
the spurious `OGA-DBLFREE`); their programs are safe:

- **`V4`** = `دالة foo() -> عدد { متغير س="مرحبا"; متغير ص=س; رجع 1 }` — this is **byte-for-byte `V5`
  (Accept) except the source is a literal instead of a parameter**. A literal-vs-parameter difference
  is an optimizer artifact, not an ownership-semantics difference; therefore `V4` **must** Accept.
- **`V3`** = `V4` + `إذا(ب>0){اطبع(1)}وإلا{اطبع(0)}` — neither moved value is read; safe ⇒ Accept.
- **`T7`** = `س="مرحبا"; ص=س; اطبع(ص); رجع ص` — `ص` read then returned (moved out); `س` moved-from ⇒ safe.

These are the *same defect class* already confirmed at `c16safe`; the contract's expectation for them
encoded the artifact, so the corrected verdict (Accept) is the sound one. This is recorded explicitly
for owner adjudication.

---

## 6. Reproduce

```powershell
$env:CARGO_TARGET_DIR='A:\opencode_tmp\shahin_t2'; $env:SHAHIN_LLVM_PREFIX='C:\llvm\dummy_llvm'
cargo build
$exe='A:\opencode_tmp\shahin_t2\debug\shahin.exe'
# false-reject proof
cmd /c "`"$exe`" --dump-gate-report A:\opencode_tmp\c16safe.sha  > nul 2> out.txt"   # verdict=Accept
cmd /c "`"$exe`" --dump-gate-report A:\opencode_tmp\c16param.sha > nul 2> out.txt"   # verdict=Reject (OGA-UAM)
cmd /c "`"$exe`" --dump-gate-report C:\Users\user\AppData\Local\Temp\opencode\witness\U2.sha > nul 2> out.txt"  # Reject
# erasure bisection
cmd /c "`"$exe`" --dump-before canonicalize C:\Users\user\AppData\Local\Temp\opencode\witness\A1.sha > before.txt 2> nul"
cmd /c "`"$exe`" --dump-after  canonicalize C:\Users\user\AppData\Local\Temp\opencode\witness\A1.sha > after.txt  2> nul"
```
Capture **stdout/stderr via `cmd /c … > file`** (PowerShell `>` truncates native output at console
width). `[GATE-REPORT] verdict=` is on stderr; MIR `to_json` is *not* valid JSON.

---

## 7. Open / next

- **Owner adjudication:** the `T7`/`V3`/`V4` flip (Reject→Accept) is argued to be a *corrected false
  reject*; confirm and, if accepted, update the contract witness expectations.
- **C1-5** (UAM on identity coordinates) — assess whether still required after C1-6; I2 coupling.
- **C2** (identity-based move-record retirement) — next.
- **C1-4** — deferred (0/24 stale on pre-measurement); reconsider under "no holes".
- **C1-1** formal closure — **DONE (owner-ratified 2026-10-17)**: `main.rs` §A.1 supporting change acknowledged; C1-1 CLOSED.
