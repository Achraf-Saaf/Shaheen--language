# REPRO-001 — Committed Baseline Reproducibility Break (C-style-for partial commit)

Status: **CLOSED — REPRO-001-FIX `894e1dd`** (director GO 2026-08-31)
Severity: **Critical** (committed tree cannot build its own crate)
Owner candidate: **c6d61eb** `GoldenCodeSaaf` (G2/F01 gate)

---

## 1. Finding Statement (approved by director)

The pure committed trees at **`cb1818a`** (MFC-2/A2) and **`fce1f01`** (MFC-3/A3) do **not**
compile standalone. `cargo build` of a clean checkout fails with exactly **two** compiler
errors, both tracing to **one** commit: **`c6d61eb`** (G2/F01 — Result modeling).

> commit = green is **not** valid for any gate whose tree was validated while the working
> tree carried out-of-band source artifacts. This invalidates naive "commit → green" claims
> and reclassifies all MFC/legacy gate evidence pending reproduction on a clean tree.

---

## 2. Investigation (read-only, no src edits, no commits)

### 2.1 Baseline build failure — exact error set

Fresh `cargo build` of clean `cb1818a` checkout (target on `A:`):

```
error[E0407]: method `visit_c_style_for_statement` is not a member of trait `ArenaVisitor`
    at src/semantic_arena.rs:4533
error[E0599]: no variant named `CStyleForStatement` found for enum `ast_arena::Node`
```

Dedup across whole log: `E0407` + `E0599`. **No other errors.** 78 warnings.

### 2.2 Where each error comes from

| Error | Missing piece in committed tree | Working-tree supply |
|---|---|---|
| `E0407` | `ArenaVisitor::visit_c_style_for_statement` trait method + `visit_node` dispatch arm (arena_visitor.rs) | `+10` in `src/arena_visitor.rs` |
| `E0599` | `Node::CStyleForStatement` variant (+ Display + span pattern) in `ast_arena.rs` | `+9` in `src/ast_arena.rs` |

### 2.3 Origin — single commit owns both gaps

Pickaxe `git log -S "visit_c_style_for_statement"` returns exactly one commit:

```
c6d61eb  fix(semantic): model Result (نتيجه<T,E>) + نجاح/فشل constructors, close G2 (F01)
         author: GoldenCodeSaaf <goldencode@example.com>
         date:   Sun Aug 30 03:24:17 2026 +0100
         parents: 335e15c, 633dc88a2ced
```

- c6d61eb **added** the impl `semantic_arena::visit_c_style_for_statement` (now `semantic_arena.rs:4583`)
  and `arena_to_mir::Node::CStyleForStatement` lowering `(+161)`.
- c6d61eb **did NOT add** the `ArenaVisitor` trait member nor the `ast_arena` variant.
- Pickaxe confirms `arena_visitor.rs` **never** received the symbol in any commit.

### 2.4 The feature is otherwise fully committed

Committed pipeline (all present in c6d61eb/fce1f01):
`parser.rs:2448/2501` (parse) → `ast.rs:1820` (`CForStatement`) → `normalizer.rs:295`
→ `convert.rs:321/327` (`Node::CStyleForStatement`) → `arena_to_mir.rs:2302` (lower)
→ `semantic_arena.rs:4583` (semantic override). Legacy path (ast_to_mir, visitor.rs,
serializer.rs, semantic/mod.rs) also handles it.

**Conclusion:** this is a *partial commit* of one feature. The author committed the body and
forgot the two compile-critical leaves (trait member + enum variant). It is **not** a 10-line
"feature" — the 10-line arena_visitor diff + 9-line ast_arena diff are the **canonical missing
fragments** of the already-committed feature.

### 2.5 Similarity scan — are there other such mismatches?

- The 5 modified working-tree src files (`arena_visitor`, `ast_arena`, `convert`,
  `ownership_pass`, `constraint_gen`) are **all** C-style-for feature fragments; none contains
  independent content.
- `ownership_pass.rs` and `constraint_gen.rs` overrides are **working-tree only** (absent at
  committed fce1f01) — they are *behavioral* extensions, not required for standalone build.
- `convert.rs:321/327` is committed; its `Node::CStyleForStatement` alloc is unbuildable until
  the variant lands (part of E0599).
- The baseline's complete error set is exactly `E0407 + E0599` — no hidden third break.
- **Scan verdict:** the sole reproducibility break is the two-fragment C-style-for partial
  commit. No other trait-declaration vs impl mismatch was found that affects standalone build.

### 2.6 Why it went unnoticed

Gates/regressions were run over the **working tree** (which carries the 19 lines that complete
the feature). A clean-checkout build was never part of gate closure, so commits were assumed
green without the only check that would have caught it.

### 2.7 MFC evidence reclassification template

All prior gate evidence must be labeled before reuse:
- **Verified on clean committed tree** — none yet (nothing builds standalone).
- **Verified only on working tree** — MFC-1/2/3, G-series findings (all run over WT).
- **Unverified** — A4 and any claim hinging on baseline behavior.

---

## 3. Ownership

| Axis | Value |
|---|---|
| Introduced by | `c6d61eb` (G2/F01 — Result modeling) |
| Author | `GoldenCodeSaaf <goldencode@example.com>` |
| Feature | C-style-for (`for (init; cond; update) { }`) arena pipeline |
| Missing fragments | `ArenaVisitor` trait member (`arena_visitor.rs`) · `Node::CStyleForStatement` variant (`ast_arena.rs`) |
| Working-tree carrier | `src/arena_visitor.rs` (+10), `src/ast_arena.rs` (+9) |

---

## 4. Contract (proposed fix, gates on director approval)

1. **Create one independent commit** — `fix(repro): restore committed ArenaVisitor/ast_arena C-style-for contract, close REPRO-001`:
   - `src/arena_visitor.rs`: add `Node::CStyleForStatement` dispatch arm in `visit_node`
     + trait default method `visit_c_style_for_statement` (matches `semantic_arena.rs:4583`
     signature — verified byte-identical semantics).
   - `src/ast_arena.rs`: add `CStyleForStatement { init, condition, update, body, span }`
     variant + Display `"CStyleFor"` + span pattern.
   - **In scope:** only these two files. `convert/ownership/constraint_gen` continuations stay out.
2. **Verification (all required):**
   - `cargo build` from a **clean checkout** of the new commit (fresh target) — 0 errors.
   - `cargo test --lib`.
   - Gate regression suites (at least the C-style/control-flow and MFC suites) with
     `--test-threads=1`.
   - Document "baseline reproducible" in the commit body / gate report.
3. **Out of scope / not mixed:**
   - No MFC-4/A4 work. No E17/E18. No src "fixes by the way".
   - No injection of the trait method into old commits (that would corrupt the baseline).
4. After the fix, **revalidate MFC evidence on the clean tree** before any new gate.

---

## 5. Reopened decision funnel (per director)

`REPRO-001 → clean reproducible baseline → revalidate MFC evidence → A4 investigation →
contract → implementation`

A4 remains **INVESTIGATION / UNPROVEN** until a valid baseline exists for the A/B probe.

---

## 6. VERIFICATION (director GO, completed on `894e1dd`)

Commit: `894e1dd` `fix(repro): restore committed ArenaVisitor/ast_arena C-style-for contract,
close REPRO-001` — branch `milestone/i9.3`, exactly 2 files (+19): `src/arena_visitor.rs`,
`src/ast_arena.rs`. `convert/ownership_pass/constraint_gen` continuations kept out (WIP).

Real clean checkout: `git worktree add --detach A:\wtd.worktrees\repro001_check 894e1dd`
(1628 files). Crate at `A:\wtd.worktrees\repro001_check\wtd`. Fresh target `repro001_tgt`.

| Check | Command | Result |
|---|---|---|
| Clean build | `cargo build --locked` (fresh target) | **0 errors**, `Finished dev` in 1m03s |
| Lib tests | `cargo test --lib --locked` | **1681 passed; 0 failed; 7 ignored** |
| MFC-1/A1 | `--test mfc_a1_generic_call_discovery` (`--test-threads=1`) | **8 passed; 0 failed** |
| MFC-2/A2 | `--test mfc_a2_instantiation_ceiling` (`--test-threads=1`) | **3 passed; 0 failed** (ceiling=4096, 132s) |
| MFC-3/A3 | `--test mfc_a3_generic_inference_barrier` (`--test-threads=1`) | **9 passed; 0 failed** |
| Control-flow (cfor) | `--test sh_audit_e4_control_flow` | **1 passed; 0 failed** (incl. `c3_4b_cfor_loop_no_semantic` expect_ok) |
| Parity/MIR | `--test dx3_closure_gates e032_differential_parity e033_mir_validator_pipeline` | **18 + 9 + 9 passed; 0 failed** |

**Conclusion:** `894e1dd` is a standalone-reproducible committed baseline. MFC-1/A1, MFC-2/A2,
MFC-3/A3 evidence is **re-verified on the clean committed tree** (label: ✅ Verified on clean
committed tree). A4 reopens strictly after this baseline is used for the causal A/B comparison.