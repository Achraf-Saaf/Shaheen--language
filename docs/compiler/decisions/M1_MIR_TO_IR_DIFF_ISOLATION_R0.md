# M1 — `src/mir_to_ir.rs` Uncommitted-Diff Isolation (R0)

**Type:** read-only forensic report
**Status:** B.1 remains `BLOCKED`; no code changed, no golden regenerated, no commit
**Scope of this report:** isolate the uncommitted `src/mir_to_ir.rs` delta into
M1 A.2–A.5 vs external work, from git/tree evidence only. No speculation about authorship.

---

## 1. Headline

| Question | Answer |
|---|---|
| Can the M1 delta be isolated without touching other work? | **YES** — M1 hunks are line-disjoint from the external hunks |
| Genuinely mixed hunks (M1 **and** external in the same hunk) | **0** |
| Is the golden refresh confounded by non-Void changes? | **YES** — confirmed, 2 external regressions |
| Are those regressions mine (A.2–A.5)? | **NO** |
| Items requiring lead adjudication | **2** |

---

## 2. Diff shape

`git diff -U0 -- src/mir_to_ir.rs` → **3171 hunks**.

| Class | Hunks | +lines | −lines |
|---|---|---|---|
| Blank-line-only churn (3253 empty lines inserted, 0 removals) | 3078 | 3253 | 0 |
| **Content hunks** | **93** | — | — |
| &nbsp;&nbsp;M1 A.2–A.5 (attributed) | 8 | +79 | −28 |
| &nbsp;&nbsp;M1 candidates (unmarked, needs adjudication) | 2 | +14 | −14 |
| &nbsp;&nbsp;B.2.3 typed-array ABI removal | 11 | +8 | −205 |
| &nbsp;&nbsp;Arabic builtin wrapper removal | 1 | +0 | −14 |
| &nbsp;&nbsp;Unattributed remainder | 71 | +244 | −307 |

**Note on the 3078 blank hunks:** the file has been mass-reformatted (3253 blank
lines inserted throughout). This is external churn, not M1. It inflates the diff
and makes naive line-number attribution unreliable — every hunk range below was
extracted with `-U0` hunk parsing, not by eyeballing offsets.

---

## 3. M1 A.2–A.5 delta (attributed)

8 hunks. 7 carry the explicit `M1-ABI-AUTHORITY` marker; 1 is attributed by content
(it assigns `func.return_type`).

| Hunk (HEAD → working) | +/− | Substance |
|---|---|---|
| `@@ -629,0 +1196,17 @@` | +10/−0 | **A.4** `@main` wrapper: `ret i32 0`; `call void @{}()` emitted with no result name |
| `@@ -914,0 +2012,12 @@` | +11/−0 | **A.3** doc comment recording that the old block-scan + literal `"i64"` fallback is forbidden |
| `@@ -921,12 +2035,11 @@` | +10/−12 | **A.3** removed the `for block in &mir.blocks` value-carrying-`Return` scan; now reads `mir.return_type` with a hard `panic!` on `None` |
| `@@ -933,0 +2047,12 @@` | +11/−0 | **A.3** resolve via arena → `shahin_type_to_ir`; raw-`TypeId` fallback (which maps `TypeId(0)`→`i32`) explicitly rejected with a second `panic!` |
| `@@ -2971,0 +5808,28 @@` | +16/−0 | **A.4** `if ret_type == "void"` → `call void @f(args)`, no result name, `null_moved_place`, `br label %block_N` |
| `@@ -3025 +5942,14 @@` | +9/−1 | **A.4** `if func_return_type == "void"` → `ret void` with no operand, before the value-carrying `ret` |
| `@@ -3883 +7207,7 @@` | +4/−1 | test fixture: `let arena` → `let mut arena`, interns `ShahinType::Void` |
| `@@ -3886,0 +7219,3 @@` | +1/−0 | test fixture: `func.return_type = Some(void_tid);` (attributed by content) |

These 8 hunks account for the entire sanctioned golden delta:
`define i64 → define void`, `ret i64 %N → ret void`,
`call i64`+`trunc`+`ret i32 %result_i32` → `call void`+`ret i32 0`,
void calls losing result name and store, and consequent SSA renumbering.

---

## 4. External regressions (NOT M1)

### 4.1 B.2.3 typed-array ABI removal — 11 hunks, −205 lines

Removed from `add_std_functions()` and the builtin-call lowering:

- declares: `shahin_array_new_typed`, `shahin_array_copy_out`, `shahin_array_copy_in`,
  `shahin_array_push_copy`, `shahin_array_element_ptr`, `shahin_array_free`,
  `shahin_array_free_elements`, `shahin_array_drop_elements`
- the B.2.3 lowering `shahin_array_get → copy_out`, `set → copy_in`, `push → push_copy`
  (hunks `@@ -3697,38 +7084 @@` and `@@ -3745,15 +7088 @@`)
- `emit_field_drops` (hunk `@@ -1118,47 +2399,4 @@`), which carried the
  `shahin_array_drop_elements` / `shahin_array_free` cleanup emission

**Architectural consistency defect (separate blocker, not fixed here):**
`src/runtime_abi.rs:446-450` still asserts the B.2 typed array functions are
*"the functions the arena lowering (arena_to_mir B.2.2/B.2.3) and mir_to_ir
declarations actually emit"*. After this diff that statement is **false**:
`mir_to_ir.rs` contains **zero** references to any of those symbols.

```
runtime_abi.rs registry contract  ≠  actual mir_to_ir emission
```

### 4.2 Arabic builtin wrapper removal — 1 hunk, −14 lines

Hunk `@@ -419,14 +802 @@` deletes both wrappers from
`add_stdlib_implementations()`:

- the `اطبع_عدد` / `اطبع_عشري` wrapper → `call void @print_double(double %value)`
- the `جذر` wrapper → `call double @shahin_math_sqrt(double %value)`

The underlying `print_double` / `shahin_math_sqrt` *declares* remain; only the
Arabic-facing wrapper `define`s are gone.

### 4.3 Coverage gap

`c44_llvm_executable` is 25/25 green and does **not** exercise the typed-array ABI
contract. Its PASS is therefore **not** evidence for §4.1. Current suite coverage
does not protect this contract.

---

## 5. Separability evidence

Naive marker matching initially flagged 4 "mixed" hunks
(`@@ -419,14 +802 @@`, `@@ -1118,47 +2399,4 @@`, `@@ -3697,38 +7084 @@`,
`@@ -3745,15 +7088 @@`). All four were **false positives**: the M1 regex matched
`call void` / `ret void` occurring *inside the deleted external text*, not in any
added line.

Per-hunk check of M1 markers **on added lines only**:

| Hunk | added | removed | M1 on added | Verdict |
|---|---|---|---|---|
| `@@ -419,14 +802 @@` | 1 | 14 | 0 | external-only |
| `@@ -1118,47 +2399,4 @@` | 4 | 47 | 0 | external-only |
| `@@ -3697,38 +7084 @@` | 1 | 38 | 0 | external-only |
| `@@ -3745,15 +7088 @@` | 1 | 15 | 0 | external-only |

Global sweep over all 3171 hunks:

- genuinely mixed hunks (M1 **and** external markers on added lines) = **0**
- hunks with M1 markers on added lines = **10**

**Conclusion:** the M1 delta can be extracted as a clean, line-disjoint patch.
Isolation is blocked only by the unclassified remainder (§6) and the two
adjudication items (§7), not by interleaving.

---

## 6. Unattributed remainder

71 content hunks, +244/−307, plus 3078 blank-line hunks. Largest unclassified
hunks:

```
@@ -797,0  +1580,175 @@   (+175/-0)
@@ -856   +1895,32   @@   (+32/-1)
@@ -1166, +2404,27   @@   (+27/-6)
@@ -1855,29 +3680,0  @@   (+0/-29)
@@ -699   +1346,25   @@   (+25/-1)
@@ -837,0  +1817,24  @@   (+24/-0)
@@ -791,0  +1548,23  @@   (+23/-0)
@@ -853,0  +1872,21  @@   (+21/-0)
```

This body is not attributed here. It is the reason B.1 cannot be closed by
regeneration alone: a refresh would bake its behaviour into the goldens as
"expected".

---

## 7. Requires lead adjudication (2 hunks)

### 7.1 `@@ -2900,13 +5700,13 @@` — contradicts A.1

Deliberately removed:

```
-  // B.3.4 Authority: check arena function registry first
-  let arena_ret = self.type_arena.lookup_function_legacy(func_name_for_lookup)
-      .map(|(_params, ret)| ret);
-  match arena_ret {
-      Some(ShahinType::Void) => true,
-      Some(_) => false,
-      None => { /* legacy fallback */ }
```

leaving only the legacy `function_return_types` fallback. This removes the
**arena-registry-first** lookup that A.1 designated as the single authority.
It carries no `M1-ABI-AUTHORITY` marker, and it has the same shape as the
de-authoritization in §4.1. **Not claimed as M1.** Needs an owner decision.

### 7.2 `@@ -2951 +5766,3 @@` — plausible M1, unmarked

```diff
- } else if has_destination && !is_void_function && !is_dest_void {
+ } else if has_destination && !is_void_function {
```

Content-plausibly A.2–A.5 (it is adjacent to the A.4 void-call hunk at
`@@ -2971,0 +5808,28 @@`) but carries no marker. Needs confirmation.

---

## 8. State and constraints honoured

- All 15 `tests/golden/llvm/*/expected.ll` restored byte-identically (SHA256-verified)
  after the aborted regeneration; `git status --porcelain -- tests/golden` is **clean**
- `cargo test --test golden_test` → `2 passed; 1 failed` (LLVM corpus 15/15 mismatching),
  i.e. exactly the pre-refresh state
- No commit, no stash, no reset, no reformat, no code edit
- `sle` (`icmp sle` → `icmp slt`) untouched — out of M1 scope
- B.2.3 / Arabic wrapper restoration **not** attempted — separate defects, other track
- I11 remains `LOCKED`

## 9. Official state

```
M1
├── A.1                 CLOSED
├── A.2–A.5             IMPLEMENTED + VERIFIED
├── DoD-2               SATISFIED
├── DoD-6               VERIFIED
├── B.1 goldens         BLOCKED — mixed uncommitted diff
│                        ├── M1 delta: isolated, 8 hunks, line-disjoint
│                        ├── B.2.3 typed-array removal   SEPARATE DEFECT
│                        ├── Arabic wrapper removal      SEPARATE DEFECT
│                        └── 71 hunks unattributed
├── driver capstone     WAITING
└── Closure Review      WAITING

I11                    LOCKED
sle defect             OUT OF SCOPE
typed-array issue      SEPARATE DEFECT
Arabic wrappers        SEPARATE DEFECT
```

**B.1 can only be closed by regenerating the 15 goldens once the external
deltas (§4, §6) are resolved or explicitly accepted by their owners — so that
the golden delta contains the Void/ABI change and nothing else.**
