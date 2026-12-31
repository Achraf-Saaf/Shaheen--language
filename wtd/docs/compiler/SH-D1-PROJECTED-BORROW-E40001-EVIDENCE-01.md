# SH-D1 — Projected Borrow E40001 Investigation (Evidence)

**Mode:** read-only investigation. No source, test, fixture, diagnostic, or contract modifications. No Git state changes.

## 1. Branch / HEAD / status

- Branch: `milestone/i9.3`
- HEAD: `df1efa2` (plus pre-existing working-tree modifications, untouched)
- Initial status: working tree modified (incl. `wtd/src/main.rs`, `wtd/src/nll.rs` unchanged by this task)

## 2. E40001 source location and predicate

- **Emitter (surface):** `src/ast_to_mir.rs` `emit_diagnostic` hard-codes `ErrorCode::mir(1)` = `E40001` (`src/diagnostic.rs:469`).
- **Predicate (actual cause):** `src/nll.rs`, function `validate_borrows` (called from `validate_nll`), the "drop while borrowed (NLL-aware)" loop:

```rust
if let Instruction::Drop(place, _) = instr {
    let local = place.local();
    for (_, borrow_local, _, borrow_start, borrow_end, _borrow_place) in &all_borrows {
        if *borrow_local == local {
            let still_alive = match borrow_end {
                Some(end) => { location.block < end.block || (location.block == end.block && location.statement <= end.statement) }
                None => true,
            };
            if still_alive { errors.push("...لا يمكن حذف المتغير ... بينما هو مُعار..."); }
        }
    }
}
```

- **Call chain (default path):** `ast_to_mir::generate_mir_from_program` → per-func `nll::insert_automatic_drops` → `drop_elaboration::elaborate_drops` → `nll::validate_nll(func, semantic)` → `validate_borrows` → drop-while-borrowed loop → `emit_diagnostic` (E40001). The arena path does **not** call `nll::validate_nll`, so it never emits this error.

## 3. Fixture intended semantics

Fixture `tests/b23_probe_field_borrow.sha`:

```
هيك ل م { حقل: نص }
دالة foo() {
    متغير ن = م { حقل: "ق" }
    متغير ر = &ن.حقل
}
```

A struct with one `نص` field; `foo` creates `ن`, then creates an unused shared borrow `ر = &ن.حقل`. Neither `ن` nor `ر` is used afterwards; `ن` is dropped at scope end (automatic drop inserted by `insert_automatic_drops`).

No explicit language contract or test was found defining unused-borrow drop behavior for projected borrows (searched `docs/`, `tests/e2_references_nll.rs`, `tests/ownership*`). The NLL module header claims Non-Lexical Lifetimes ("borrows end at last use").

## 4. Why the default path rejects

MIR (default) instructions for `foo`:

```
StorageLive(0)
Assign(1, struct_construct("م", {"حقل": String("ق")}))
Assign(0, use(copy(1)))
StorageLive(2)
Assign(3, borrow(Shared, 0[.f0]))   // ر = &ن.حقل
Assign(2, use(copy(3)))
StorageDead(3)
StorageDead(2)
Drop(1)
StorageDead(1)
Drop(0)                              // drop ن
StorageDead(0)
```

The borrow registered in `mir.borrows` has place `Local{0, [Field(0)]}` (base local `ن`). In `compute_borrow_ends_from_uses`:
- `ref_holder` = local `2` (ر). `last_use.get(2)` = `None` (ر unused).
- Fallback: `last_use.get(0)` = the `Drop(0)` at stmt 6, because the drop instruction counts as a use of `ن` in liveness, and `ن` is not live after it.
- Therefore `borrow_end = Some(Location{block:0, statement:6})`.

In the drop-while-borrowed loop, the `Drop(0)` at stmt 6 is compared: `still_alive = (6 <= 6)` = true → error emitted. This is a **self-conflict**: the borrow is considered live exactly up to its own drop site because the only "use" of the borrowed variable is the drop itself.

A whole-variable borrow `&ن` (tested) triggers the identical self-conflict, confirming the cause is the unused-holder fallback, not projection-specific logic.

## 5. What the Arena path does differently

- Arena lowering also registers a borrow with place `0[.f0]` and `fact = None` (projected borrows have no golden `BorrowFact`).
- Arena path does **not** run `nll::validate_nll`, so no E40001.
- Arena reaches the ownership gate, which rejects with verdict `Reject`: `OGA-PROV` Failed (1 borrow end-point lacks canonical provenance) and `OGA-BORROW` Unavailable (projected borrow has no `BorrowFact`). Gate verdict `Reject`, exit code 1. It does **not** reach LLVM/backend in the current tree.
- The MIR still carries `StorageLive count (2) differs from StorageDead count (4)` (B-3 fingerprint).
- Observed exit code: 1 (gate reject). Earlier SH-COMP report claimed arena reached LLVM for this fixture; current code (with provenance enforcement) rejects at the gate before IR generation. Reported as observed.

## 6. Commands and exit codes

```
.\target\debug\shahin.exe tests/b23_probe_field_borrow.sha
  → stdout contains: [errorE40001] لا يمكن حذف المتغير '0' بينما هو مُعار (استعارة at Location { block: 0, statement: 3 }, حذف at Location { block: 0, statement: 6 })
  → exit 1

.\target\debug\shahin.exe --arena --dump-gate-report tests/b23_probe_field_borrow.sha
  → stderr contains: [GATE-REPORT] verdict=Reject ; [GATE-OBL] OGA-PROV ... Failed ; OGA-BORROW ... Unavailable ; [OWNERSHIP GATE] REJECT
  → exit 1
```

(TEMP/TMP set to `A:\wtd\test-tmp`; environment otherwise as in SH-COMP report.)

## 7. Proven facts vs hypotheses

**Proven:**
- E40001 is emitted by `nll::validate_borrows` (drop-while-borrowed), surfaced as E40001 via `ast_to_mir::emit_diagnostic`.
- The borrow_end for an unused borrow falls back to the borrowed variable's last use, which is the drop site, causing a self-conflict.
- A whole-variable unused borrow triggers the same conflict.
- Arena never runs `nll::validate_nll`, so cannot emit this E40001; it instead rejects at the gate on provenance (fact=None).

**Hypothesis (supported, not contract-proven):**
- The intended NLL semantics end an unused borrow at its creation point, so the drop should be allowed. No contract/test in the repo explicitly pins unused-borrow drop behavior, but the module claims NLL ("borrows end at last use") and a zero-use borrow's last use is its creation.

**Unavailable:**
- No test exercises an unused borrow followed by drop to pin expected behavior; no contract text explicitly addresses it.

## 8. Classification

**FALSE-POSITIVE ESTABLISHED**

The default-path E40001 is produced by an NLL drop-while-borrowed check whose borrow_end, for an unused borrow, degenerates to the drop site of the borrowed variable (a self-conflict), contradicting the NLL last-use rule the module implements. It is not required by any documented borrowing rule found in the repository. This is an implementation limitation of the fallback path, not a justified rejection; however, no fix is applied here (read-only investigation).
