# AO-MIR-RECORD-LOCATION-SYNC-1B — C2: Move path-sensitivity + move-preservation hardening (IMPLEMENTATION-01)

**Status:** IMPLEMENTED — awaiting owner review. No `git add`/`commit`/`stash`/`reset`/`clean`
performed; tree left uncommitted.
**Branch:** `milestone/i9.3` (HEAD `df1efa21163294ed85ada81906b8ae34d5020691`)
**Scope:** `wtd/src/ast_to_mir.rs`, `wtd/src/mir_optimize.rs`, `wtd/src/optimizer_contract.rs`.
**Forbidden-and-respected:** no change to verdict semantics / `Unavailable` cap / precedence, gate
obligation + dump formats, `ownership_gate.rs`, `detector_nll.rs`/`nll.rs`, `mir.rs`, `main.rs`; no
spec edits.

---

## 1. Problem (proven, not hypothesised)

The **same defect class as C1-6** (a linear `Move` is erased, desynchronising its carrier
`MirMoveRecord`) occurs in **three** further places, one of which produces a **false Reject of a
legal program**:

| # | site | defect |
|---|---|---|
| A | `ast_to_mir.rs::lower_consuming_expression` | the emitter tracks moved locals in a **path-insensitive** `moved_locals: HashSet<LocalId>`, and its guard `if !self.moved_locals.contains(&place.local())` **downgrades a second move on a mutually-exclusive path into a `Copy`** |
| B | `mir_optimize.rs::gvn_on_function` | GVN may rewrite a redundant `Use(Move(x))` into `Use(Copy(y))`, erasing the move; its `value_table` is **control-flow-insensitive** (no dominance check) |
| C | `optimizer_contract.rs::classify_rvalue_side_effect` | classifies **all** `Rvalue::Use(..)` as `SideEffect::Pure`, so `dead_code_elimination` is *permitted* to delete a `Move` whose destination is dead — a direct contradiction of this very contract's rules ("never change move/copy/drop rules"; "never remove side-effecting instructions whose results are unused") |

### 1.1 Site A — the reachable false Reject (proof)

`A:\opencode_tmp\c2branch.sha`:

```
دالة foo(ب: عدد) -> عدد {
    متغير س = "مرحبا"
    إذا (ب > 0) {
        متغير ص = س      // move س, then return
        اطبع(ص)
        أرجع 1
    }
    متغير ع = س          // move س on the only path that reaches here
    اطبع(ع)
    أرجع 0
}
```

`س` is moved on **exactly one** of the two paths (the `if`-true path returns; the fall-through is
reached only when the condition is false). The program is **legal**. Verified before/after by
toggling only this emitter change and rebuilding:

| file | essence | correct | before | after |
|---|---|---|---|---|
| `A:\opencode_tmp\c2branch.sha` | move in `if`, move on fall-through | **Accept** | **Reject** (`OGA-UAM`: `0 use-after-move; 1 false-Copy`) | **Accept** |
| `A:\opencode_tmp\c2else.sha` | move in `then`, move in `else` | **Accept** | **Reject** (false-Copy) | **Accept** |
| `A:\opencode_tmp\c2nested.sha` | three mutually-exclusive moves (nested) | **Accept** | **Reject** (false-Copy) | **Accept** |
| `A:\opencode_tmp\c2ifuse.sha` | move in `if`, move on fall-through **reachable from both paths** | **Reject** | Reject | **Reject** (`OGA-UAM` `1 use-after-move` + `OGA-DBLFREE`) |
| `A:\opencode_tmp\c2double.sha` | two sequential moves of one source | **Reject** | Reject (`OGA-UAM`) | **Reject** (NLL `E40001`) |

The pre-change false Reject is **not** a UAM: the gate itself reports `0 use-after-move` — the reject
rests **solely** on a `false-Copy` (a carrier record whose emitter-written endpoint was a `Move` but
which now sees a `Copy`). This is exactly the §7-forbidden "FALSE-* as the sole reject reason".

Root cause bisection (`--dump-before canonicalize`, i.e. raw emitter output, with
`SHAHIN_NO_MIR_OPT=1` to exclude the in-lowering optimiser loop):

```
--dump-before canonicalize:  block(if):  Assign(3, use(move(1)))     ← correct
                             block(else/fall-through): Assign(5, use(copy(1)))  ← BUG (should be move(1))
```

So the rewrite is produced by the **emitter**, before any pipeline pass.

### 1.2 Site B — latent (defence in depth)

`gvn_on_function` stores every `Assign` result in a function-wide `value_table` keyed by an
`Rvalue` hash that ignores occurrence and control flow. Two `Use(Move(x))` rvalues hash identically,
so a second one is rewritten to `Use(_, Copy(existing))`. Only reachable once Site A stops masking
it; fixed anyway (same principle: the optimiser must never erase/relocate a move).

### 1.3 Site C — latent (defence in depth)

`classify_rvalue_side_effect(Use(..)) == Pure` permits `dead_code_elimination` to erase a `Move`
(which is side-effecting). Today every `Move` feeds a `Drop`, so the destination is always live and
DCE never actually deletes one — proven: corpus-wide `move_false_move == 0` before this work. The
classification is nevertheless a latent contract violation and is fixed structurally.

---

## 2. Fix

### A. `ast_to_mir.rs::lower_consuming_expression` — emit the canonical move on every fact-carrying use
Removed the `!self.moved_locals.contains(...)` guard around the fact-gated flip: whenever the
materialiser recorded a `MoveFact` for the source span, the read is emitted as `Operand::Move`
**and** its `MirMoveRecord` is committed. Legality of a use-after-move is decided **path-sensitively**
downstream (NLL `nll.rs` and the gate's `scan_use_after_move_p`), not by a path-insensitive set.
`moved_locals` is still updated (idempotently — the local is already a member in the affected case),
so **drop scheduling is unchanged**.

### B. `mir_optimize.rs::gvn_on_function` — GVN never touches a `Move`
Skip `Rvalue::Use(_, Operand::Move(..))` before value-numbering (never hashed, replaced, or inserted
into the table). `Copy`/constant-derived values are still value-numbered.

### C. `optimizer_contract.rs::classify_rvalue_side_effect` — `Move` is not pure
Added `SideEffect::Move`; classify `Rvalue::Use(_, Operand::Move(..))` as `SideEffect::Move`
(non-`Pure`). `Copy` remains `Pure`. Only `dead_code_elimination` (via `matches!(.., Pure)`) and the
optimiser self-cert test consume this classification; both now treat moves as non-removable.

---

## 3. Evidence

Build: `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`, `SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`.
All gate runs use `cd /d A:\wtd\wtd` (import resolution is CWD-dependent; running from `A:\wtd`
yields spurious `E20004` "no gate report" for files that `import "compiler/...";`).

| check | result |
|---|---|
| **Corpus A/B** (270 `.sha`, vs `sweep_c16.csv`) | `FLIPS = 0`; `ACCEPT_LOSSES = 0`; 262 Accept / 11 Reject / 186 NONE — **identical** |
| **Witness matrix** (contract §7 set) | 18 expected-Reject → Reject; 4 expected-Accept → Accept; **0 failures** |
| **C1-6 discriminators** | `c16safe` = Accept; `c16param` = Reject (`OGA-UAM`) |
| **Corpus-wide `false_move`/`move_false_move`** | **0** files |
| **`cargo test --lib`** | `1713 passed / 28 failed / 7 ignored` — **unchanged**; failing set = {`ownership_gate` ×25, `lexer_audit` ×2, `arena_to_mir` ×1} (pre-existing families, no swap) |
| **`cargo test --test cli_drop_loss_injection`** | 2 passed / 0 failed |
| **New probes** | `c2branch` **Reject→Accept**, `c2else` **Reject→Accept**, `c2nested` **Reject→Accept**, `c2ifuse` Reject→Reject, `c2double` Reject→reject(NLL `E40001`) |

The three fixes move **no** existing corpus verdict and no test; they strictly *add* acceptance for
proven-legal path-exclusive-move programs while preserving every genuine reject.

### 3.1 Behavioural note (documented, not a regression)

A **simple sequential double-move** (e.g. `c2double`) is now rejected earlier by the NLL pass
(`[errorE40001] Use of moved value`) instead of reaching the gate. Both are rejections; the program
is illegal either way. The contract §7 witness set (U2/C2/E1) still rejects **at the gate** with
real `OGA-UAM`/`OGA-MOVE` obligations. The path-sensitive cases (`c2ifuse`) still reject at the gate.

---

## 4. Reproduce

```
set CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2
set SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm
cargo build

:: each probe (run from A:\wtd\wtd):
cd /d A:\wtd\wtd
A:\opencode_tmp\shahin_t2\debug\shahin.exe --dump-gate-report A:\opencode_tmp\c2branch.sha 2> err.txt
:: parse first "[GATE-REPORT] verdict=" from err.txt  (exe exits 1 even on Accept)

:: emitter bisection of any file:
..\shahin.exe --dump-before canonicalize <file>     (needs SHAHIN_NO_MIR_OPT=1 to exclude lowering opt)
```

---

## 5. Contract mapping

* **§4.6 (C1-6)** — "preserve the move across constant folding": extended here to the emitter and to
  GVN. A `Move` is now never downgraded to a `Copy` by the emitter (site A), never rewritten by GVN
  (site B), and never classified removable (site C).
* **§4.7 (C2, move-record retirement)** — the enabling condition (a pass erasing a move) is closed
  at its sources. With this change, **no pass removes or relocates a fact-carrying `Move`**, so C2-1
  ("every removed move's record is retired by id") holds **structurally**, not incidentally. A full
  `MirMoveRecord.id` + `retired` retirement mechanism is therefore not yet forced by necessity; see §6.
* **§7 criterion "no `FALSE-MOVE`/`FALSE-COPY` as the sole reject reason"** — now true corpus-wide and
  on all probes.

---

## 6. Residual / next

* **C2 retirement mechanism (`MirMoveRecord.id` + `retired`)** — not implemented: with §§2.A–2.C there
  is no remaining pass that removes/relocates a move (corpus-wide `false_move == 0`, and the
  emitters/optimiser no longer erase moves). If a future pass is added that removes moves, C2-1's
  by-id retirement becomes necessary; flagged for the owner rather than built speculatively
  (standing rule: prove necessity).
* **C1-5 (UAM on identity coordinates)** — `OGA-UAM`/`effective_record_location`/`collect_emitted_moves`
  rely on the Design-C density invariant (`id == index`), enforced by C1-1's `build_cfg` and the
  renumbering pass; `uam_checked > 0` on every move witness. Reassessed as satisfied under Design C.
* **C1-4** — remains deferred (0/24 stale pre-measurement).
