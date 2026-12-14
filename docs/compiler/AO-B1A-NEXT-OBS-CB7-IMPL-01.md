# AO-B1A-NEXT-OBS-CB7-IMPL-01 — implementation record for C-B7-a/b/c (OPTION 1)

**Date:** 2026-10-22.
**Authorization:** owner ruling — OPTION 1 APPROVED (C-B7-a, C-B7-b, C-B7-c
only; B-1 activation NOT authorized). Contract of record:
`AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01.md`.
**Status:** the three authorized diagnostic changes are applied and the diff
is reported below for architectural review. **Not done:** compile/validation
runs (execution separately authorized per the ruling), Git staging/commit
(forbidden), any other track.

---

## 1. Pre-implementation state (recorded before any modification; nothing modified to obtain it)

| item | value |
|---|---|
| branch | `milestone/i9.3` |
| HEAD | `df1efa21163294ed85ada81906b8ae34d5020691` |
| working tree | uncommitted by design (206 dirty paths measured via `git status --porcelain`) — consistent with the standing no-Git-mutation rule |
| stash entries (pre-existing, untouched) | 2 (`WIP on milestone/i9.3: bb9308a …`, `WIP on milestone/i9.3: e4be3a5 …`) — read via `git stash list` only; nothing stashed or popped |
| index | empty (`git diff --cached` shows nothing staged) |
| `src/main.rs` SHA-256 (before) | `70D9ED0AA34FD366A28C5AAD8B69F765B44EEB4020D1A17BAEC6168118AE6E6E` |
| `src/ast_to_mir.rs` SHA-256 (before) | `F8D4C0D852E758B533377A1246516AF17BCED7BC497E2E863BB5F19A6F2E787E` |

Relevant source excerpts before the change:

* `src/main.rs:2507-2509` — the `[GATE-REC-DROP]` line printed
  `fn/place/ty/block/stmt/terminal/fact` only (no `retired`).
* `src/main.rs:2501-2503` — the `dump_gate_records` block had no phase
  self-identification.
* `src/ast_to_mir.rs:7278` — header literal
  `"; Shahin MIR dump -- as lowered, before optimize_mir\n"` with no phase tag.

---

## 2. The applied diff (restricted to the three authorized changes)

The repository's working tree carries a large pre-existing uncommitted delta
on these same files (the standing B1a-era work); the full-file `git diff` is
therefore not attributable to this change. The three lines attributable to
this authorization, extracted by marker from `git diff -U0`, are exactly:

**C-B7-a — `src/main.rs` (now at line 2517; comment lines 2514-2516 added to
cite the field's provenance):**

```diff
                 for r in &f.drop_records {
+                    // C-B7-a: retirement status is an existing record field
+                    // (MirDropRecord.retired, src/mir.rs); a retired site must
+                    // not look identical to an active one in this artifact.
-                    eprintln!("[GATE-REC-DROP] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact);
+                    eprintln!("[GATE-REC-DROP] fn={:?} place={:?} ty={} block={} stmt={} terminal={} fact={:?} retired={:?}", f.name, r.place, r.ty.0, r.location.block, r.location.statement, r.terminal, r.fact, r.retired);
                 }
```

**C-B7-b — `src/main.rs` (now at line 2507; comment lines 2502-2506 cite the
contract):**

```diff
         if dump_gate_records {
+            // AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01 (C-B7-b): self-identification
+            // of this artifact's phase. It prints committed records from the
+            // SHIPPING MIR (after the pass pipeline), which can legitimately
+            // differ from the pre-optimization dump (retirements happen in
+            // between) — the label makes C-5 dump provenance machine-checkable.
+            eprintln!("[GATE-REC-SRC] phase=shipping");
             for f in &mir_functions {
                 eprintln!("[GATE-REC] fn={:?} locals={} blocks={} drop_records={} move_records={}", ...);
```

**C-B7-c — `src/ast_to_mir.rs:7278` (string literal only):**

```diff
-            let mut out = String::from("; Shahin MIR dump -- as lowered, before optimize_mir\n");
+            let mut out = String::from("; Shahin MIR dump -- as lowered, before optimize_mir [GATE-REC-SRC] phase=pre-optimize\n");
```

**Post-change hashes:**

| file | SHA-256 (after) |
|---|---|
| `src/main.rs` | `8369E64CF41CE521A60F26BD240561CD6545520751BC620EF84F78F3D29E45F8` |
| `src/ast_to_mir.rs` | `6E5C61D7D242FAC48B6A177309A3CD79C3595CDDA802346EFCA8F6F2EAF4B6C8` |

---

## 3. Required evidence

**3.1 `retired` is sourced from the existing record field.**
The added argument is `r.retired` where `r: &MirDropRecord` (the loop at
`main.rs:2513`). The field exists in the model at `src/mir.rs:389-396`
(`pub retired: Option<DropRetireReason>`, with `DropRetireReason::Unreachable`
at `:364-367`). No new field, no computation, no synthesis — the format
argument reads the same field the before-optimization dump already prints via
`{:#?}`.

**3.2 Each dump phase is labeled at the correct emission point.**
* Shipping label: the `eprintln!` sits immediately inside
  `if dump_gate_records` (`main.rs:2501→2507`), i.e. it prefixes exactly the
  artifact that prints committed records from the shipping MIR
  (`main.rs:2508-2519`); it appears once per invocation, before any
  per-function record line.
* Pre-optimize label: the tag was appended to the header literal that is the
  first line of the before-pipeline dump written under `SHAHIN_DUMP_MIR_BEFORE`
  (`ast_to_mir.rs:7275-7292`), so every file produced by that dump carries
  the tag on its first line. The two artifacts remain separate outputs
  (stderr vs. file), preserving the B-8/C-5 separation.

**3.3 No B-1 activation or runtime instrumentation was introduced.**
A marker search over `src/main.rs`, `src/ast_to_mir.rs`,
`src/qamar/runtime.c`, `src/mir_to_ir.rs`, and `src/ownership_gate.rs` finds
`shahin_init_memory` at exactly one location — its definition,
`src/qamar/runtime.c:1218` — with **no caller added**. `runtime.c`,
`mir_to_ir.rs`, and `ownership_gate.rs` were not modified. No new counter,
event, flag, or tracking path exists in the diff (the only added tokens are
two `eprintln!` format strings and one string-literal suffix).

**3.4 Invariants check (per the authorization):**

| invariant | status |
|---|---|
| no ownership/drop semantics change | honored — diagnostic output only |
| no new event classes/counters/flags/tracking | honored |
| no change to `runtime.c` / `mir_to_ir.rs` / `ownership_gate.rs` | honored (hash-unverified but untouched; marker search confirms no new references) |
| no test modifications | honored |
| pre-optimize vs shipping distinction preserved | honored — both labeled, never merged |
| no Git operations | honored (diffs read via `git diff` only; nothing staged/committed) |
| no unrelated formatting/cleanup | honored — three changed lines total, two of them with provenance comments as the contract's evidence requires |

---

## 4. Not done (per the stop condition)

* No compile/check run: the authorization states compilation or validation
  results are provided "only if execution is separately authorized". The
  changed lines are format-string edits in an `eprintln!` path and one string
  literal, so the residual compile risk is a format-argument mismatch; the
  added argument `r.retired` implements `Debug` (the enclosing struct derives
  `Debug`, `mir.rs:369`), which is the same bound the pre-existing
  `fact={:?}` argument already exercises on the same line.
* No corpus A/B sweep (execution).
* No Git staging/commit.
* No other track started.

## 5. Handoff

Diff reported for architectural review. On approval, the natural (separately
authorized) validation is one `cargo build` followed by `--dump-gate-records`
on a fixture with a known retired site and one `SHAHIN_DUMP_MIR_BEFORE` dump,
checking the two `[GATE-REC-SRC]` labels and a `retired=Some(Unreachable)`
line — then the C-5 convention in the evidence template switches from
before-dump-only to either-artifact-with-phase-label.
