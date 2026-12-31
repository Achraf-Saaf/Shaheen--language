# AO-DROP-PROJECTED-REEXPANSION-FIX-01 -- CLOSURE

Status: CLOSED (implemented, tested, verified).
Owner authorization: granted 2026-10-18 on
`AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md` (the fix scope).
Audit that raised it: `AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md` (section 6).

---------------------------------------------------------------------------

## 1. What the defect was

`elaborate_drops` runs twice on the shipping path (`ast_to_mir.rs:666` pass 1,
`borrow_check.rs:906` pass 2; `drop_elaboration.rs:979`). Pass 1 expands the
whole-local `Drop` of a partially-moved struct into one `Drop` per residual
(non-moved) drop-owning field. Pass 2 saw those residual field drops as STILL
`Open` (a projected `Drop` never marks the whole local `Uninit`, because
`transfer_instr` requires `place.is_simple()`, `drop_elaboration.rs:268-273`), and
the `Open` arm re-expanded EACH field drop into the whole residual set again.

For a struct with R residual drop-owning fields this produced R*R drops of the
residual fields in a reachable block: a double drop, reported by the ownership
gate as `OGA-DROP` / `OGA-DBLFREE` failure -- a false Reject of a legal program.
R = 1 degenerates (1*1 = 1), which is why the earlier F-PMF3 remediation, whose
only shape was `partial_then_scope_exit` (R = 1), could not see it.

## 2. The fix (two bounded edits, no semantics change)

### 2.1 Guard (production)

`src/drop_elaboration.rs`, in `elaborate_drops_in_mir`, at the top of the
`DropStyle::Open` arm (now `:817-828`):

```rust
DropStyle::Open => {
    // AO-DROP-PROJECTED-REEXPANSION-FIX-01: an
    // already-projected drop is the residual destruction
    // emitted by the first elaboration pass. Keeping it
    // preserves exactly-once destruction; re-expanding it
    // would duplicate it (R*R). See
    // AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md.
    if !place.projection().is_empty() {
        new_instructions.push(instr.clone());
        map.push(Some(new_idx));
        continue;
    }
    // ... existing per-field expansion (whole-local drops only) ...
}
```

An already-projected `Drop` is KEPT as-is -- neither deleted (which would leak
the residual) nor re-expanded (which would double-drop it). This is the third
option that the `drop_elaboration.rs:204-208` note had not considered.

### 2.2 Regression test (unit)

`src/drop_elaboration.rs`, test module:
`f_proj_reexpansion_elaborate_drops_is_idempotent_at_r2`. It builds a
partially-moved 3-field struct (R = 2) and calls `elaborate_drops_in_mir`
twice, asserting 2 drops after each pass and that every surviving drop is a
projected field drop of the local.

### 2.3 Regression test (CLI)

New file `tests/cli_drop_partial_move_multi_field.rs` (5 tests). The sources are
Arabic Script embedded as `\u{...}` escapes (ASCII-only file). `S1`/`S3` are the
R = 2 / R = 3 false Rejects; `S2` (R = 1) and `S4` (no partial move) are controls;
one test pins that the A/B lever `SHAHIN_NO_MIR_OPT` does not change the verdict.

### 2.4 What was deliberately NOT changed

`drop_style_at`, `DropStyle`, `collect_init_states`, `mark_field_moved`, and
Fix A/B are untouched. No existing fixture or test file was modified. The change
is confined to the `Open` arm of `elaborate_drops_in_mir`.

Recorded semantic decisions (from the scope doc):

1. An already-projected `Drop` is treated as already elaborated and idempotent.
2. The `Dead` prune still applies to projected drops (style is matched before the
   arm), so no leak is introduced.
3. `Static` and `Conditional` handling are unchanged; only `Open` is gated.

Soundness argument: `drop_style_at` (`:198-214`) returns only `Dead` or `Open`
for a partially-moved local, never `Static`, so after pass 1 NO whole-local
`Drop` of a partially-moved local survives (each site was expanded or pruned).
Every pass-2 `Open` site for such a local is therefore already projected, and
`Open` there means only "the residual is still present" -- emitting it once is
exactly-once destruction.

## 3. Verification

### 3.1 Negative control (the test really pins the defect)

Restoring the pre-fix tree and inserting ONLY the unit test makes it FAIL with
exactly the predicted values:

```text
assertion `left == right` failed: second elaboration pass must be idempotent (R, not R*R)
  left: 4
 right: 2
```

### 3.2 Targeted suites

| command | result |
|---|---|
| `cargo test --lib f_proj_reexpansion_elaborate_drops_is_idempotent_at_r2` | 1 passed |
| `cargo test --lib drop_elaboration` | 29 passed / 0 failed |
| `cargo test --test cli_drop_partial_move_multi_field` | 5 passed / 0 failed |
| `cargo test --test cli_1b_f_move2_drop_insertion` | 3 passed / 0 failed |
| `cargo test --test cli_1b_c2_record_sync` | 3 passed / 0 failed |

### 3.3 Full library suite (no regression)

`cargo test --lib` = **1777 passed / 28 failed / 7 ignored** -- the F-MOVE2
baseline of 1776 passed plus the one new test. The 28 failing test *names* are
byte-identical to the F-MOVE2 baseline (`A:\opencode_tmp\libtests_after_move2.txt`):
25 `ownership_gate::tests::*`, 2 `lexer_audit::*`, and
`arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl` (all pre-existing).

### 3.4 Corpus A/B (pre-fix exe vs fixed exe, 104 files)

Two binaries were built from the same tree differing only by the guard
(`exe_prefix_d1.exe` / `exe_fixed_d1.exe`), then run over 104 `.sha` files
(`compiler/*.sha`, `tests/ownership`, `tests/golden`, `tests/fixtures`, the F-PMF3
fixtures, and the audit probes), capturing verdict + gate obligations + counts of
`[OGA-DROP-DOUBLE-DROP]` / `[OGA-DROP-MISSING-DROP]` + the full `[GATE-STATS]`
line. Exactly FIVE files differ; all other 99 are byte-identical:

| file | verdict | `OGA-DROP` | double-drops | dblfree violations |
|---|---|---|---|---|
| `s1` (R = 2) | Reject -> **Accept** | Failed -> Satisfied | 2 -> **0** | 2 -> 0 |
| `s3` (R = 3) | Reject -> **Accept** | Failed -> Satisfied | 6 -> **0** | 6 -> 0 |
| `compiler/token_stream.sha` | Reject -> Reject | Failed -> **Satisfied** | **138 -> 0** | 142 -> 4 |
| `compiler/diagnostic.sha` | Reject -> Reject | Failed -> Failed | **100 -> 0** | 120 -> 0 |
| `compiler/combined.sha` | Reject -> Reject | Failed -> Failed | 2 -> **0** | 81 -> 79 |

Total gate-visible `OGA-DROP-DOUBLE-DROP` diagnostics removed: **248**
(s1 2, s3 6, token_stream 138, diagnostic 100, combined 2). The fix removes
double-drops ONLY; it adds none, and no MISSING-DROP count changed.

`compiler/token_stream.sha` is a real compiler module (a token-stream struct with
four array fields). Its `OGA-DROP` obligation goes from Failed to **Satisfied**.
The earlier audit sweep had missed it because that sweep selected candidates by
"contains a string literal", and arrays -- not strings -- are its drop-owning
fields; this is recorded as a limitation in the audit doc.

### 3.5 Why the still-Rejecting corpus files are out of scope

`diagnostic.sha`, `combined.sha` and `token_stream.sha` still Reject, but now for
pre-existing, DISTINCT defects that this scope does not touch:

* `diagnostic.sha`: 11 `OGA-DROP-MISSING-DROP` (locals dropped nowhere and moved
  nowhere).
* `combined.sha`: 17 `OGA-DROP-MISSING-DROP` and 79 `OGA-DBLFREE` violations.
* `token_stream.sha`: 4 `OGA-DBLFREE` violations on the shipping MIR.

Each of these remains before and after the fix, in the same amount (except the
removed double-drops). They need their own adjudication and are NOT claimed here.

### 3.6 Encoding integrity

`src/drop_elaboration.rs` stayed CRLF-only (1994 CR = 1994 LF) with an unchanged
non-ASCII character count (110); the inserted comment and code are ASCII-only, as
are the new test files. No BOM. No `git` mutation was performed; all work is
uncommitted at `df1efa2`.

### 3.7 Re-verification on the current (foreign-modified) tree

After this work was finished, the concurrent workstream modified
`src/ast_to_mir.rs`, `src/arena_to_mir.rs` and `src/mir_to_ir.rs` and left
`src/ast_to_mir.rs` non-compiling (3x `E0425` `func_stmt` inside a
`SHAHIN_TRACE_FN_BUILD` debug trace). To avoid blocking on, or touching, foreign
work, a byte-copy of the tree was built in isolation and those three trace lines
were neutralised IN THE COPY ONLY (the shared worktree was not modified):

* `cargo test --lib` = 1777 passed / 28 failed / 7 ignored; the 28 failing names
  are the baseline composition (25 `ownership_gate`, 2 `lexer_audit`, 1
  `arena_to_mir`), byte-identical to the F-MOVE2 baseline.
* `cli_drop_partial_move_multi_field` = 5 passed; `cli_1b_f_move2_drop_insertion`
  = 3 passed; `cli_1b_c2_record_sync` = 3 passed.
* D-1 targets with the copy exe: `s1`/`s2`/`s3` Accept with `OGA-DROP=Satisfied`
  and 0 double-drops; `compiler/token_stream.sha` 138 -> 0 (`OGA-DROP` Satisfied);
  `compiler/diagnostic.sha` 100 -> 0; `compiler/combined.sha` 2 -> 0.

The fix therefore coexists with the concurrent workstream's changes and the
outcome is unchanged.

## 4. Outcome

* Defect D-1 (projected-drop re-expansion, quadratic, false Reject): **FIXED**.
* F-MOVE2 class: closed (unchanged by this work).
* `OGA-DROP` obligations in the self-host corpus carry no double-drop from
  projected re-expansion.
* No verdict, obligation, or statistic changed anywhere except the five files
  above, and every change is a decrease in reported violations.
