# SH-OWNSEC — Scope 6 (AO-SH-OWNSEC-S6) Closure Evidence — 03

Scope: fixed the Arena drop/move pipeline so live drop-eligible values are
destroyed exactly once, moved-out / uninitialized values are never destroyed,
and the bounded heap-corruption reproducer (`0xC0000374`) stops crashing.

- HEAD: `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`
- Branch: `milestone/i9.3`
- No commits made; working tree only.
- Companion raw artifacts: `docs/compiler/SH-OWNSEC-S6-EVIDENCE/` (untracked).

---

## 1. Changed files (Scope-6 edits only)

| File | Site | What changed |
| --- | --- | --- |
| `src/arena_to_mir.rs` | `drop_all_active_locals` (~982) | 1:1 carrier-only `MirDropRecord` appends: `terminal:false`, `statement` = index of the pushed `Instruction::Drop`. Sweep order / instructions byte-unchanged. |
| `src/arena_to_mir.rs` | helpers (~1018, ~1075) | `consuming_transfer` (provenance-driven flip) + `block_already_returned`. |
| `src/arena_to_mir.rs` | transfer hosts | `LetStatement` (~4149), `ConstStatement` (~4519), `ReturnStatement` terminal (~4197), `StructLiteral` field sources + construct push (5146–5214), `lower_assignment` Identifier RHS (~6614), FieldAccess store RHS (~6724). Each emits a `MirMoveRecord` iff `semantic.move_fact_for_node(source_node)` is `Some` — facts are never fabricated; absence is carried as `Operand::Copy`. |
| `src/arena_to_mir.rs` | trailing-return sweep guards | implicit main (~2025), `lower_function` (~3755), `lower_method` (~3941), closure (~6523): skip the scope-exit sweep when the block already terminated in `Return` (its `ReturnStatement` arm already swept it, excluding the returned operand). |
| `src/mir_to_ir.rs` | prologue (~2454–2472) | Entry zero-init of non-param `type_needs_null` locals via `null_owned_value(idx, &base, &shahin_ty, &[0])`, gated on `mir.typed_locals_count > 0` (set only by the Arena carrier) ⇒ legacy codegen byte-identical. |

`main.rs`, `ast_to_mir.rs`, `mir.rs`, `semantic_arena.rs`, `ownership_gate.rs`,
`drop_elaboration.rs` were **not** edited in this scope.

## 2. Invariants — before vs after

| Invariant | Before (pre-existing) | After (S6) | Evidence |
| --- | --- | --- | --- |
| Exactly-once destruction | Duplicate LIFO sweep: the whole `Drop(3)…Drop(0)` sequence emitted **twice** → double-free | Single sweep | v02 MIR: pre-fix sweep ×2 vs post-fix sweep ×1 (log excerpt in §4); runtime exit 0 |
| Moved-out never destroyed | `متغير ص = س` lowered as `Assign(3, use(copy(0)))` — source kept alive, aliased heap later freed twice | `use(move(0))` + `store i8* null` (null-on-move) + null-checked free | v00b/v02/v04 MIR + IR dumps |
| Uninit / branch-uninit never dropped | No entry initialization; sweep could free an unwritten slot | Entry zero-init + `icmp eq … null` guard around every `shahin_free` | v02 IR `%19 = icmp eq i8* %18, null` … `br fdrop_skip_20`; `dblfree_uninitialized_drop_is_r3` **fixed** |
| Reinit restores state | Not covered | `dblfree_reinit_after_consumption_is_initialized_clean` **fixed** | OGA battery |
| Returns not destroyed prematurely | End sweep re-dropped the escaped return value | Duplicate-sweep removal; return-host exclusion preserved | `ac_uam_return_host_is_carrier_lowered_and_suppressed_in_scan` **fixed** |
| Cleanup / unwind preserved | — | DROP batteries resolve Satisfied / Reject as authored | `ac_drop_i_1…i_8` **fixed** |
| Existing valid single-move programs stay valid | — | v00b / v04 exit 0; ownsec 01/06/11… pass | matrix + ownsec |

## 3. OGA record-channels evidence

- `MirMoveRecord` is populated at exactly the golden move-fact hosts (Bind /
  Assign / StructField / Return), `fact: Some(FactId)` — mirrors
  `collect_move_facts_at`; terminal Return-host records are re-anchored via the
  OGA `effective_record_location` mirror rule.
- `MirDropRecord` is populated 1:1 from the real LIFO sweep
  (`terminal:false`); the schedule matches `collect_emitted_drops` exactly.
- Consumers verified by tests that flipped fail→pass (32 total, full list in
  `SH-OWNSEC-S6-EVIDENCE/lib_fixed_by_s6.txt`), including
  `ac_drop_i_1_2…i_8`, `ac_move_clean_string_transfer_is_classified_true_move_satisfied`,
  `ac_prod_carrier_records_align_exactly_with_emitted_moves`,
  `ac_uam_carrier_flips_clean_bind_…`, `dblfree_*`.

## 4. Reproducer — before/after (fixture `v02` = loop with `متغير ص = س`)

Pre-existing (`a2_bounded_arena.log`):

```
"instructions": ["StorageLive(3)", "Assign(3, use(copy(0)))", "Assign(4, binop(Add, copy(1), Int(1)))", "Assign(1, use(copy(4)))"],
"instructions": ["StorageDead(4)", "Drop(3)", "StorageDead(3)", "StorageDead(2)", "StorageDead(1)", "Drop(0)", "StorageDead(0)",
                  "StorageDead(4)", "Drop(3)", "StorageDead(3)", "StorageDead(2)", "StorageDead(1)", "Drop(0)", "StorageDead(0)"],
- تحذير: StorageLive count (3) differs from StorageDead count (10)
❌ خطأ في التشغيل: Executable failed with status: exit code: 0xc0000374
```

After S6 (`SH-OWNSEC-S6-EVIDENCE/s6_v02_bounded.log`):

```
"instructions": ["StorageLive(3)", "Assign(3, use(move(0)))", "Assign(4, binop(Add, copy(1), Int(1)))", "Assign(1, use(copy(4)))"],
"instructions": ["StorageDead(4)", "Drop(3)", "StorageDead(3)", "StorageDead(2)", "StorageDead(1)", "Drop(0)", "StorageDead(0)"],
- تحذير: StorageLive count (3) differs from StorageDead count (5)   (pre-existing, temporaries, non-fatal)
6️⃣ جاري تجميع البرنامج… ✅ … exe exit 0 (direct run: $LASTEXITCODE = 0), no 0xc0000374
```

IR: entry `store i8* null, i8** %5 / %6` before `br label %block_0` (zero-init);
`store i8* null, i8** %12` after the move (null-on-move); two null-guarded
`call void @shahin_free` sites with `br label %fdrop_skip_*`.

## 5. Test results

### 5.1 Lib suite (`cargo test --lib`) — SAME 1694-test inventory both states

| State | Passed | Failed | Ignored | Delta vs pre-existing |
| --- | --- | --- | --- | --- |
| Pre-existing (working tree − S6, reconstructed) | 1626 | 61 | 7 | — |
| **S6 (this implementation)** | **1658** | **29** | **7** | **32 fixed · 0 new regressions** |

Remaining 29 failures are pre-existing and unchanged (borrow/NLL lexer/arena
trait-bound suites; lists in `SH-OWNSEC-S6-EVIDENCE/lib_failures_*.txt`).

### 5.2 Ownsec adversarial (`cargo test --test sh_ownsec_01_adversarial`)

`33 passed; 3 failed` — identical to pre-existing. The 3 (`ownsec_10` loop-move,
`ownsec_15` match-copy, `ownsec_19` struct-copy) are pre-existing harness /
diagnostic issues (ownsec_19 is a **parser** rejection of `هيكل … { … }`), not
Scope-6 regressions.

### 5.3 Soundness (`cargo test --test sh_soundness_audit`)

`3 passed; 0 failed`.

## 6. Fixture matrix (driver `shahin --arena <fixture.sha>`; exe run again directly)

| Fixture | Before S6 | After S6 |
| --- | --- | --- |
| v00a single string | exit 0 | exit 0 — MIR `Drop(0)` once; string freed exactly once |
| v00b single move | exit 0 | exit 0 — `use(move(0))`; `Drop(1)`,`Drop(0)` once each |
| v00c no string | exit 0 | exit 0 |
| v01 no-break (`طالما(1==1)`) | infinite loop | compiles; still runs (infinite by design; no heap marker) |
| **v02 bounded (`طالما(ت<2)` move in loop)** | **exit 0xc0000374 (heap corruption)** | **exit 0, no marker** |
| **v04 bounded + `اكسر` break** | **exit 0xc0000374 (heap corruption)** | **exit 0, no marker** |
| v05 match (`بعض/لا_شيء`) | UAM warning, runs | UAM warning, runs, exit 0 |

## 7. Legacy path byte-unchanged

Legacy (`ast_to_mir`, no `--arena`) compiled with the S6 driver vs the
pre-existing driver:

- v00a / v00b / v04 emitted IR: **byte-identical** (SHA-256 match;
  `legacy_s6_*.ll` == `legacy_prev_*.ll`).
- v02 / v05: both drivers reject identically before codegen (legacy NLL
  "Use of moved value" / match unsupported).
- Full driver logs identical except PowerShell redirection noise.

## 8. Exe fingerprints (fresh `cargo build --locked`, `setup_env.ps1`)

| Binary | SHA-256 |
| --- | --- |
| `target/debug/shahin.exe` | `E0298BD35CB5836E2EB8B2E7E45E1676CB5A9C2FA340BBA274B0EBE3F7FE5A36` |
| `target/debug/check_chars.exe` | `996925DEE62D5BAD7EA99B9804C719A1188168321FEB58B41E550872668FA651` |
| `target/debug/xtask.exe` | `CE0BCB2163109D0B654F48219B23617B3A754F9859B618F54FF616713F847D30` |

## 9. drop_elaboration compatibility (verification, per approved decision)

`elaborate_drops` was **not** integrated. Verified on the arena main path:
`collect_init_states` is linear block-ordered; `mark_maybe_initialized`,
`merge_branches`, `get_or_create_drop_flag` are dead on the main path; the
Conditional machinery is dead; Dead-removal is unsound across loops/branches.
Scope-6 establishes the invariants via null discipline (zero-init + null-guarded
free + move flips) instead, and the OGA-DROP / DBLFREE batteries (32 tests)
validate the recorded schedule 1:1 against the emitted instructions.

## 10. Known limitations (documented, unchanged scope)

- Overwrite of a live value (e.g. `س = س + «ب»`) remains a leak-only
  limitation; reinit-after-move is fully correct via the sweep.
- Call-argument operands carry no fact and stay `Copy`.
- `FieldAccess` object reads stay `Copy` (deep-copy for readability); binding /
  struct-field / return of such results may flip, nulling the deep-copy temp.
- Use-after-move diagnostics unchanged (ownsec_10/15 pre-existing).
- MIR validator StorageLive/StorageDead count warning — pre-existing.

## 11. Final tree state

- HEAD `7d0ac19` unchanged; no commits; nothing reset/cleaned/stashed;
  only untracked additions: `docs/compiler/SH-OWNSEC-S6-CLOSURE-EVIDENCE-03.md`
  and `docs/compiler/SH-OWNSEC-S6-EVIDENCE/` (36 files).
- Scope-6 edits live only in `src/arena_to_mir.rs` and `src/mir_to_ir.rs`
  (working tree, uncommitted, on top of the pre-existing milestone state).