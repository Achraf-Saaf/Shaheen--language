# M1 — Attribution of the Two Adjudication Items (R0)

**Type:** read-only semantic attribution, plus one authorized marker comment
**Predecessor:** `M1_MIR_TO_IR_DIFF_ISOLATION_R0.md`
**Status:** final M1 patch boundary fixed. **STOP** — no golden refresh performed.
**Code change:** one comment only (`src/mir_to_ir.rs`, `M1-ABI-AUTHORITY / A.4` marker
next to the `has_destination && !is_void_function` guard). No behavioural change.

---

## 1. Verdicts

| Item | Verdict | Disposition |
|---|---|---|
| A.2–A.5, 8 marked hunks | M1, isolated | **accepted** as M1 patch |
| `!is_dest_void` deletion | **required by A.4** | **attributed to M1**, marker added |
| B.3.4 authority deletion | **unapproved** | **quarantined**, does not enter M1 baseline |
| B.2.3 typed-array removal | external | quarantined |
| Arabic builtin wrapper removal | external | quarantined |

---

## 2. `!is_dest_void` — REQUIRED BY A.4 ⇒ attributed to M1

### 2.1 What it was

HEAD (`@@ -2900..2919` region):

```rust
// Also detect void by checking the destination local's type
let is_dest_void = if has_destination {
    if let Some((place, _)) = destination {
        let Place::Local { local, projection: _ } = place;
        self.local_types.get(local).map_or(false, |t| t == "void")
    } else { false }
} else { false };
```

### 2.2 What replaced it

Working tree, `src/mir_to_ir.rs:5788` (A.4 hunk `@@ -2971,0 +5808,28 @@`):

```rust
let ret_type = /* local_types[dest_local].cloned().unwrap_or("i64") */;
if ret_type == "void" {           // src/mir_to_ir.rs:5814
    self.ir_lines.push("  call void @{}({})");
    ...
}
```

### 2.3 Equivalence proof

Both predicates read the **same map at the same key**:

- `is_dest_void` = `local_types[dest_local] == "void"`
- `ret_type` = `local_types[dest_local].cloned().unwrap_or("i64")`, gated on `ret_type == "void"`

⟹ `is_dest_void  ⟺  ret_type == "void"`.

### 2.4 Why the deletion is a precondition for A.4

HEAD control flow:

```rust
if needs_sret { ... }
else if has_destination && !is_void_function && !is_dest_void { /* value capture */ }
else { /* "Void function call" -> call void, HEAD:3002-3018 */ }
```

With `!is_dest_void` retained, any destination-typed-void call fails the `else if`
and lands in the **trailing `else`** (`src/mir_to_ir.rs:5898-5926`), never reaching
the new A.4 clause. By §2.3 that is precisely the set of calls
`ret_type == "void"` was written to handle — so A.4's void-call emission would be
**unreachable dead code** for its own target cases.

Removing the term is therefore required for A.4 to function, not merely tidy-up.

### 2.5 Nothing is orphaned

The trailing `else` (`src/mir_to_ir.rs:5898-5926`) still exists and still serves the
`!has_destination` and `is_void_function == true` cases. The change removes a
duplicate void-decision path; it does not delete a capability. `is_dest_void` has
**zero** remaining references in the file.

### 2.6 Recorded behavioural difference

`shahin_char_at` is special-cased to force `ret_type = "i64"`
(`src/mir_to_ir.rs:5794-5796`) even if the destination local type were `"void"`.
Pre-A.4 such a call took the `call void` path; post-A.4 it takes the
value-capture path. `shahin_char_at` is declared `declare i64 @shahin_char_at(i8*, i64)`
and is never void, so the new routing is the correct one. Noted for the M1
evidence record rather than treated as a defect.

---

## 3. B.3.4 authority deletion — UNAPPROVED ⇒ quarantined

### 3.1 The deletion is not one hunk; it is a wholesale pattern removal

`B.3.4` marker occurrences:

- HEAD: **7**
- working tree: **0**

Seven hunks remove B.3.4 authority markers, spanning three concerns:

| HEAD line | Marker removed | Concern |
|---|---|---|
| 768 | `B.3.4 Authority switch: Arena is primary, legacy is fallback` | struct IR type |
| 813 | `B.3.4 Authority: arena lookup first for struct IR type` | struct IR type |
| 856 | `B.3.4 Authority: arena lookup first` | struct IR type |
| 886 | `B.3.4 Authority: arena lookup first` | struct IR type |
| 2900 | `B.3.4 Authority: check arena function registry first` | **function registry void detection** |
| 3535 | `Get alignment for an ArenaTypeKind (B.3.4 authority path)` | struct alignment |
| 3560 | `B.3.4 Authority: check arena first for struct alignment` | struct alignment |

The isolation report surfaced only the `2900` instance because the others did not
match its markers. **This is the correction to that report:** the authority change
is file-wide, not a single deleted lookup.

### 3.2 The edit was deliberate

HEAD: `// First check: hardcoded list…` (2884) → `// B.3.4 Authority…` (2900) →
`// Legacy fallback: function_return_types…` (2907).

Working tree: `// First check: hardcoded list…` (5669) → `// Second check:
function_return_types from semantic analyzer` (5701).

The ordinals were renumbered, so this was an intentional reordering, not an
accidental deletion.

### 3.3 But no contract authorises it

Searched `docs/` for `B.3.4` / `lookup_function_legacy`. Every hit points the
**opposite** way:

| Document | Line | Statement |
|---|---|---|
| `CAMPAIGN1_ADOPTION.md` | 10 | function signatures migrated to `function_registry`; `lookup_function_legacy` listed as an arena-owner function, status **`✅ Migrated (Arena owner)`** |
| `CAMPAIGN1.5_API_CONVERGENCE.md` | 34 | `lookup_function_legacy` in the API inventory, flagged `⚠️ Legacy` |
| `CAMPAIGN1.5_API_CONVERGENCE.md` | 104 | `get_function(name)` → **`lookup_function_legacy`** as the convergence target |
| `CAMPAIGN2_TYPE_INVENTORY.md` | 73 | `lookup_function_legacy()` labelled `Legacy` — *not* deprecated or scheduled for removal |

Additionally, M1's own A.1 decision designated `SemanticArena::function_registry`
as the single authority. And the API itself was **not** retired:
`lookup_function_legacy` is still defined at `src/semantic_arena.rs:1443` and still
called at `src/semantic/mod.rs:2374`. Only codegen stopped consulting it.

### 3.4 Verdict

No contract, decision, or evidence authorises removing arena-first authority, and
the documented campaign direction is *toward* the arena registry. Under the
standing rule — *no contract ⇒ unapproved deletion* — this deletion:

- does **not** enter the M1 baseline,
- is **quarantined**, not accepted,
- is recorded as a **separate architectural authority defect** for the owning
  track, alongside the typed-array and Arabic-wrapper defects.

It must not be treated as settled by this report. This report establishes only
that the deletion is **unauthorised as of now**, and surfaces the file-wide scope
that the earlier isolation report understated.

---

## 4. Final M1 patch boundary

**M1 patch = 9 hunks**

| # | Hunk (HEAD → working) | Substance |
|---|---|---|
| 1 | `@@ -629,0 +1196,17 @@` | A.4 `@main` wrapper `ret i32 0`, `call void` un-named |
| 2 | `@@ -914,0 +2012,12 @@` | A.3 rationale doc comment |
| 3 | `@@ -921,12 +2035,11 @@` | A.3 block-scan removed → `mir.return_type` + hard `panic!` |
| 4 | `@@ -933,0 +2047,12 @@` | A.3 arena resolve; raw-`TypeId` fallback rejected + `panic!` |
| 5 | `@@ -2900,13 +5700,13 @@` | ⚠️ **MIXED — not part of M1** (see §3; quarantined) |
| 6 | `@@ -2951 +5766,3 @@` | **`!is_dest_void` removed — attributed to M1, marker added** |
| 7 | `@@ -2971,0 +5808,28 @@` | A.4 `call void` un-named + `null_moved_place` + `br` |
| 8 | `@@ -3025 +5942,14 @@` | A.4 `ret void` un-adorned |
| 9 | `@@ -3883 +7207,7 @@` + `@@ -3886,0 +7219,3 @@` | test fixture `mut arena` + `func.return_type = Some(void_tid)` |

M1-owned: hunks 1–4, 6–9. **Not** M1: hunk 5 (B.3.4) and the 6 other B.3.4
removals in §3.1.

### Quarantine list

| Quarantined delta | Size | Status |
|---|---|---|
| B.3.4 arena authority removal | 7 hunks, 7 markers | 🔴 unapproved, needs owning-track contract |
| B.2.3 typed-array ABI removal | 11 hunks, −205 | 🔴 separate defect |
| Arabic builtin wrapper removal | 1 hunk, −14 | 🔴 separate defect |
| Blank-line reformat | 3078 hunks, +3253 | external churn |
| Unclassified remainder | ~70 hunks | unattributed |

---

## 5. State verification

- `cargo build --lib` → `Finished` (the marker comment is comment-only)
- `git status --porcelain -- tests/golden` → **empty** (goldens untouched)
- `cargo test --test golden_test` → `2 passed; 1 failed`; LLVM corpus `15/15`
  mismatching — byte-identical to the pre-refresh state
- No commit, no stash, no reset, no reformat, no golden regeneration
- `sle` untouched

## 6. Official state

```
M1
├── A.1 reconnaissance        CLOSED
├── A.2–A.5 implementation    IMPLEMENTED + VERIFIED
├── A.2–A.5 isolation        ACCEPTED (8 hunks, line-disjoint)
├── DoD-2                    SATISFIED
├── DoD-6                    VERIFIED
├── M1 patch boundary        FIXED (9 hunks)
│   ├── !is_dest_void        ATTRIBUTED TO M1 (required by A.4)
│   └── B.3.4 hunk           QUARANTINED
├── B.1 goldens              BLOCKED — awaiting green light
├── driver capstones         WAITING
└── Closure Review           WAITING

I11                         LOCKED
sle defect                  OUT OF SCOPE
typed-array issue           SEPARATE DEFECT
Arabic wrappers             SEPARATE DEFECT
B.3.4 authority removal     SEPARATE DEFECT (unapproved)
```

**STOP.** B.1 remains untouched pending authorisation. When authorised, the
required shape is: baseline **+** M1 A.2–A.5 **+** only explicitly attributed M1
hunks → 15 goldens → expected Void-only delta → byte/SHA verification. The
quarantined deltas must not be absorbed into the goldens as accepted behaviour.
