# AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-FIX-01

Status: IMPLEMENTED. Design C transitional record re-anchoring for the
pre-optimizer drop pipeline, per the owner-approved scope in
`AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-SCOPE-01.md`. Acceptance criteria
D2-1..D2-13 were all run; results and the two honest caveats are below.

Owner decisions that authorized this change (answers to the scope doc's
section 8):

1. Option 1 -- apply the remap to `move_records` **and** `borrows`.
2. `src/drop_elaboration.rs` may be touched for **record re-anchoring only**
   (drop semantics untouched).
3. The section 6 acceptance set is sufficient.

No git mutation was performed. `Accept`/`Reject`/`Unavailable` semantics, the
`Unavailable` cap, verdict precedence, and gate obligation/diagnostic formats
are unchanged. Drop placement/order in the shipping MIR is byte-unchanged; only
record coordinates move.

---

## 1. What changed

The defect class (see the scope doc, section 2): move/borrow records are
anchored to `(block, statement)` coordinates at lowering (`ast_to_mir.rs`), and
the **pre-optimizer** drop pipeline rewrites the per-block instruction vector
without re-anchoring. Three stages mutate positions between lowering and the
gate:

| Stage | Mutation |
|---|---|
| `nll::insert_automatic_drops` | inserts `Drop` at `last_use + 1` (shift +1 per insert) |
| `drop_elaboration::elaborate_drops_in_mir` | removes `DropStyle::Dead` drops; expands others |
| `drop_elaboration::insert_drop_flag_inits` | prepends flag inits to block 0 |

(DCE and canonicalize already reported remaps via `apply_dce_index_shifts` /
`renumber_blocks`; the drop pipeline did not.)

### 1.1 New shared helper -- `src/mir.rs`

`MirFunction::apply_statement_remap(&mut self, remap: &[(BlockId, Vec<Option<usize>>)])`

Generalizes `apply_dce_index_shifts` from "removed indices only" to a full
per-block `old -> new` map, because the drop pipeline both **removes** and
**inserts**. For each non-terminal `move_records`/`drop_records` entry and every
`borrows` entry whose block is present: `Some(new)` moves the coordinate; `None`
sets `ORPHAN_SENTINEL` (fail-closed; never silently rebound, never
proximity-matched, never reconstructed from final MIR). Terminal records are
skipped; records in absent blocks are untouched; out-of-range statements are
untouched.

### 1.2 Each mutator reports and applies its own map

| File | Site | Map |
|---|---|---|
| `src/nll.rs` | `insert_automatic_drops` | live `pos[b][o]` per pre-existing instruction, updated per `Vec::insert`; applied after the loop |
| `src/drop_elaboration.rs` | `elaborate_drops_in_mir` | built during the existing rebuild: `Some(new_idx)` when the instruction emitted >= 1, `None` when it emitted nothing (a `Dead` drop) |
| `src/drop_elaboration.rs` | `insert_drop_flag_inits` | block 0: `old -> old + k` |

Each map is applied immediately after its own stage, so no map composition is
needed and the two `elaborate_drops` calls (see D2-10) each remap against their
own map.

### 1.3 Files

| File | Change |
|---|---|
| `src/mir.rs` | add `apply_statement_remap` (sibling of `apply_dce_index_shifts`) |
| `src/nll.rs` | `insert_automatic_drops` builds + applies its insert map |
| `src/drop_elaboration.rs` | `elaborate_drops_in_mir` + `insert_drop_flag_inits` build + apply their maps |
| `src/ast_to_mir.rs` | none (mutators self-report) |

Source SHA256[:16] at the acceptance run:
`mir.rs 846DE3E547DEBA3A`, `nll.rs 4F75B7A7D07FF357`,
`drop_elaboration.rs F32CF3CCBEAF3AE2`.

---

## 2. Defect 2 correction (the target)

Fixture `read_fld_reinit_whole` (a legal program; the old `n` is fully moved
when overwritten, so no whole-`n` drop is owed):

```
struct M { f: Text }
func foo() {
    n  = M { f: "a" };
    t1 = n.f;
    n  = M { f: "b" };
    t2 = n.f;
}
```

Before: `verdict=Reject`, `false_move=1`, `move_false_move=2`; the second move
record was at `stmt=8` while its serving `Operand::Move` was at `stmt=7` (stale
+1, one instruction removed below index 8 by the drop pipeline).

After: `verdict=Accept`, `false_move=0`, `move_false_move=0`; the record is at
`stmt=7`, matching its serving instruction. Both movers now class-verify as true
moves. Identical under OPT and NOOPT.

---

## 3. Acceptance results (D2-1..D2-13)

| Id | Result | Evidence |
|---|---|---|
| D2-1 | **PASS** | `read_fld_reinit_whole` OPT+NOOPT: `verdict=Accept`, `false_move=0`, `move_false_move=0` |
| D2-2 | **PASS** | 18-corpus OPT+NOOPT differential: exactly one change, `read_fld_reinit_whole Reject -> Accept`; all 17 others identical |
| D2-3 | **PASS** | OPT vs NOOPT gate signatures identical for 15/18; the 3 that differ (`ret_fld_str`, `ret_fld_multi`, `partial_then_bare_return`) differ only in RETIRED drop-record block ids and do so **byte-identically in the pre-fix baseline** (pre-existing optimizer block renumbering, untouched) |
| D2-4 | **PASS** | `cargo test --lib`: `1765 passed / 28 failed / 7 ignored`; failing set is exactly the pre-existing 25 `ownership_gate` + 2 `lexer_audit` + 1 `arena_to_mir` (1761 pre-existing + 4 new D2 tests) |
| D2-5 | **PASS** | `cargo test --test cli_drop_loss_injection`: `cli_intra_block` ok; `cli_whole_block_...` fails its baseline assertion exactly as at the P2 baseline (unchanged) |
| D2-6 | **PASS** | `partial_then_scope_exit` / `partial_then_bare_return`: still `Accept`, `drop_sites_checked=2` |
| D2-7 | **PASS** | no temporary debug flags / scaffolding in the touched files (grep: no `dbg!`, no new `env::var`) |
| D2-8 | **PASS (caveat)** | `--determinism` twice per fixture: `All Equal: true`, `Iterations: 20`, and every hash line (Input/AST/Norm-AST/Semantic/MIR/Optimized/LLVM) identical across runs. See caveat A |
| D2-9 | **PASS** | new unit test `test_elaborate_drops_reanchors_move_record_at_reinit_shape` (a move record + an overwrite `Dead` drop): record follows its serving instruction; strong-form check that each record names the place its serving move consumes |
| D2-10 | **PASS** | new unit test `test_elaborate_drops_twice_does_not_double_shift_records`: second `elaborate_drops` leaves records and layout unchanged (`[1, 3]`) |
| D2-11 | **PASS (scope note)** | new unit test `test_elaborate_drops_orphans_record_whose_serving_site_is_removed` (record pointing at a removed `Dead` drop -> `ORPHAN_SENTINEL`, never rebound, no substitute invented); see caveat B |
| D2-12 | **PASS** | all 13 `tests/reproducers/*.sha` x {OPT,NOOPT}: zero gate-output changes vs a freshly built pre-fix binary |
| D2-13 | **PASS** | `OGA-BORROW` status and all `borrow*` stats unchanged for every fixture, before/after (no unintended borrow-surface change; Option 1 held) |

### Caveat A (D2-8)

The criterion says "byte-identical across runs". The compiler's own determinism
verdict is `All Equal: true` over 20 in-process iterations, and every hash line
is identical across runs. The raw process output is **not** byte-identical
because the fingerprint block embeds a wall-clock `Timestamp`/`build_time`. This
is pre-existing: the pre-fix binary exhibits the same non-byte-identity (only
timestamp lines differ). It is outside the Defect-2 change surface (which touches
no diagnostic/fingerprint code).

### Caveat B (D2-11)

The "gate does NOT Accept (non-vacuity)" half is demonstrated in two parts: the
unit test proves the record becomes `ORPHAN_SENTINEL` and is neither rebound nor
replaced (so the gate still observes a move record with no serving move), and the
gate's established non-Accept on a false/orphan move record is exercised by the
existing false-Move `Reject` fixtures (e.g. `structfield_ident`,
`structfield_fld`, `arg_fld_str`, and the P2 `cli_whole_block` baseline). A
fixture that *naturally* drives the drop pipeline to remove the exact
instruction a persisted record points at is not a production shape (move records
serve `Assign` moves, never `Drop`s), so the orphan path is covered
mechanistically rather than by an end-to-end fixture. Flagged for the owner if an
end-to-end orphan fixture is wanted.

### D2-12 method note

The pre-fix baseline binary was reconstructed by reverting only the three D2
call-site hunks (keeping all earlier authorized work), building to a separate
target dir, capturing, then restoring the exact modified files from a
hash-verified backup and rebuilding. The pre-fix binary reproduces Defect 2
(`Reject`, `false_move=1`); the restored tree rebuilds and re-passes D2-1.

---

## 4. What is explicitly NOT changed

- Drop semantics: `drop_style_at`, `collect_init_states`, `DropStyle`, `Open`
  expansion, `mark_field_moved`, Fix A (Drop is a consumer, never a move), Fix B
  (point-aware `Open`) -- untouched.
- The gate: no gate-side re-anchoring (per the Stage-1A contract).
- `Accept`/`Reject`/`Unavailable` semantics, the `Unavailable` cap, verdict
  precedence, obligation/diagnostic formats -- untouched.
- Drop instruction placement/order in the shipping MIR -- byte-unchanged.

---

## 5. Follow-ups / open items (not part of this fix)

- The Stage-1A contract's pass audit (`MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md`,
  section 6) recorded only `canonicalize`/`dce` as coordinate-mutating; it has
  been additively amended to include the drop-pipeline stages now covered here.
- P2 (`cli_drop_loss_injection` `CASE_BRANCH` baseline false-Reject) remains
  open and unchanged by this fix.
- R-C1, WP-I I5, O-B+1/O-B+2 are now **CLOSED** by the owner rulings D-1..D-4
  (`AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`).
- WP-ARENA U-1..U-5 are **CLOSED in disposition**: U-2(a) ratified (arena stays
  experimental; R-1/R-2 not authorized), U-4 resolved, U-1/U-3/U-5 deferred. See
  `AO-ARENA-CARRIER-ADJUDICATION-01.md` section 11.
- The C/E front-end boundary (read_fld_twice / read_fld_then_whole) is **CLOSED**:
  determined **NOT A DEFECT** and boundary B1-B4 ratified. See
  `AO-F-PMF3-CE-BOUNDARY-DETERMINATION-01.md`. (P3 H/I and P2 have also since
  closed - see the respective closure notes.)
- **C2** (the record<->location maintenance class) is **CLOSED with evidence**:
  a W1 regression test, A/B neutrality, the ratified coupling witnesses, an
  orphan unit pin, and extended move coverage (no production change). See
  `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-01.md`.

---

## 6. Evidence inventory (durability)

Raw captures live under `A:\opencode_tmp\pmf3\` (a scratch tree; may be purged).
The table below records which names back which acceptance item so the evidence
can be re-derived from the fixtures and the build recipe if the scratch tree is
lost. Re-derivation inputs: current `src/*` (verified by the SHA256[:16] hashes
in section 1.3), the `tests/reproducers/*.sha` fixtures, and the build recipe in
the closure audit.

| Item | Evidence files |
|---|---|
| D2-1 | `d2_OPT_reinit.*`, `d2_NOOPT_reinit.*`, `d2_reverify.*`, `bt_read_fld_reinit_whole.*` |
| D2-2 | `reissue_{OPT,NOOPT}_*.{out,err}` (18 fixtures, pre-fix) vs `d2f_{OPT,NOOPT}_*.{out,err}` (post-fix); `d2_verdict_table.txt` |
| D2-3 | `d2_before_{OPT,NOOPT}_*.{out,err}` vs `d2_after_{OPT,NOOPT}_*.{out,err}` |
| D2-4 | `d2fix_libtest_final.txt` (and intermediates `d2fix_libtest.txt`, `d2fix_libtest2.txt`) |
| D2-5 | `d2fix_injection.txt` (vs pre-fix `reissue_injection.txt`) |
| D2-6 | `d2f_{OPT,NOOPT}_partial_then_{scope_exit,bare_return}.{out,err}` |
| D2-7 | source grep over the three touched files (no `dbg!`, no new `env::var`) |
| D2-8 | `det{1,2}_{read_fld_str,read_fld_reinit_whole,partial_then_scope_exit}.{out,err}`, `detpre{1,2}.*` |
| D2-9/D2-10/D2-11 | in-tree unit tests (no scratch artifact); `dbg_*` captures are exploratory only |
| D2-12 | pre-fix binary at `A:\opencode_tmp\shahin_pred2`; `pred2_sanity.*`; `d2_before_*` (captured with it) |
| D2-13 | `obl_*.txt`, `rec_{OPT,NOOPT}.txt`, `recr.txt` (borrow/OGA-BORROW stat extracts) |
| Source backup | `A:\opencode_tmp\pmf3\d2src_backup\` (hash-verified copies of the 3 modified files) |
| Build | `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`; binary SHA256 `FEB9C95C2AFA4ADD9F59BA96130A174AD4D0DA3D4658FE7AB885F6CB6A2F92C1` |
