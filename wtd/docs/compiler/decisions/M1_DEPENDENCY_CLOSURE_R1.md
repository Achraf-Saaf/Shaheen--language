# M1 Dependency Closure — R1 (read-only reconstruction)

Status: analysis only. No source file, golden, or git state was modified.
Baseline for all "HEAD" claims: `git show HEAD:wtd/src/<file>` (repo root `A:\wtd`).

## 0. Correction to the previous count (important)

The earlier figure "31 M1 hunks" came from a line regex
(`return_type|M1-ABI-AUTHORITY|ReturnType`). That regex also matches
**I11.0.5 Option/Result identity work**, array-lowering changes (via removed
`return_type: Some(..)` inside `Terminator::Call`), and test churn. After
semantic classification the M1 set is **25 hunks**, not 31.

Also: `SemanticArena::void_type()` **does exist at HEAD**
(`pub fn void_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Void) }`).
An earlier "MISSING" reading was an artifact of indexing git output as a single
string instead of lines; re-verified line-wise.

## 1. Per-file classification

| file | total hunks | M1 | external | HEAD-resolvable M1 |
|---|---|---|---|---|
| `src/mir.rs` | 9 | 2 | 7 | no (defines the carrier) |
| `src/ast_to_mir.rs` | 9 | 8 | 1 | yes |
| `src/arena_to_mir.rs` | 5649 | 6 | 5643 | 5 of 6 |
| `src/mir_to_ir.rs` | 3171 | 9 | 3162 | yes (given `mir.rs`) |
| **total** | | **25** | | |

### `src/arena_to_mir.rs` — the 20 regex hits, resolved

**Pure M1, HEAD-resolvable (5):**
- `@@ -1087,0 +1885,9 @@` — implicit `main`: `mir.return_type = Some(self.number_type())`. Needs `number_type()` (HEAD ✅).
- `@@ -2950,0 +5328,33 @@` — A.4 void call: `destination: None`, yields unit operand. Needs `shahin_type_of()` (HEAD ✅).
- `@@ -2033,0 +3682,12 @@` — method return: `method_return_types.get(mangled).unwrap_or_else(|| semantic.void_type())`. Needs `method_return_types` (HEAD ✅), `SemanticArena::void_type()` (HEAD ✅).
- `@@ -1937 +3484,8 @@` — `mir.return_type = self.fn_return_types.get(&func_name).copied()`. ⚠️ **also drops one `is_main` alternative (6 → 5 names)** — non-M1 change bundled in; must be split out.
- `@@ -853,0 +1399,22 @@` — A.2 unannotated → Void. ⚠️ **interleaved** with I11 in one contiguous block (the I11 `fn_return_types_by_id.insert(func_id, ret_tid)` sits immediately above the M1 block). M1 portion needs only `lookup_function_id` (HEAD ✅) + `fn_return_types` (HEAD ✅) — but the hunk boundary is shared, so extraction requires line-level surgery.

**M1 but hard-dependent on external I11 (1):**
- `@@ -855,0 +1423,5 @@` — `self.current_fn_return_type = self.fn_return_types.get(&fn_name).copied();` reads field `current_fn_return_type`, which is **absent at HEAD** and is declared by I11 hunks. Cannot be taken without I11.

**External / I11 — not M1 (14):** `[1][2][3][4][7][9][12][13][14][16][17][18][19][20]`
- `[9] @@ -1781,13 +2819,401 @@` (401 lines) Option/Result instance resolution (`builtin_enum_instance_name_of`, `option_instance_name`, `result_instance_name`, `lower_builtin_enum_value`) — the e19 work.
- `[14]` `Node::OptionalValue` lowering arm.
- `[12][13][16][17][18]` array lowering (for-loop iteration, array literal init, array index).
- `[19][20]` test churn, including deletion of `test_e031_typevar_in_return_type_resolves`.

### `src/ast_to_mir.rs` — 8 M1 (was 7)

The regex misclassified hunk `@@ -1701 +1718 @@`
(`- ShahinType::Number // Default return type` → `+ ShahinType::Void`).
That is the **core A.2 change**; the surrounding comment hunk says so explicitly.
Its symbols (`ShahinType::Void`, `intern_type`, `pool`, `lookup_function_id`,
`type_id_to_shahin_type_opt`, `builtin_registry::builtin_return_type_name`)
all exist at HEAD → independently extractable.
The single external hunk (`fact: None`) depends on the uncommitted `FactId`
field in `src/mir.rs`.

## 2. The one hard cross-file dependency

`MirFunction.return_type` is added by the 2 M1 hunks in `src/mir.rs`; HEAD's
`MirFunction` has no such field. Every `mir_to_ir` M1 hunk reads it. The other
`return_type` at HEAD belongs to an unrelated `Option<CompilerTypeId>` call-result
type — not a substitute.

## 3. Verdict on a clean candidate tree

**Constructible in principle, but not without surgery.** A candidate can be
assembled from `HEAD` by taking:

1. `src/mir.rs` — 2 M1 hunks (the carrier). This is M1-owned.
2. `src/ast_to_mir.rs` — 8 M1 hunks. All HEAD-resolvable.
3. `src/arena_to_mir.rs` — 5 pure M1 hunks; **exclude** the `current_fn_return_type`
   hunk (I11-owned).
4. `src/mir_to_ir.rs` — 9 M1 hunks (incl. `!is_dest_void`).

Open items that must be resolved before the candidate is reproducible:

- **arena `[5]`**: needs line-level surgery to separate M1 from interleaved I11.
- **arena `[10]`**: contains an unrelated `is_main` behaviour change; must be split.
- **The 15/15 goldens are contaminated.** The current worktree output also carries
  I11 Option/Result, array, and test changes, so the golden deltas are *not*
  explained by M1 alone. They cannot be attributed to M1 as they stand.
- **Index state is `MM`** for `src/arena_to_mir.rs` and `src/semantic_arena.rs`
  (index holds a different, smaller mid-campaign state: `semantic_arena.rs` is
  7770 lines in the index vs 8261 at HEAD vs 8731 in the worktree). It is not a
  clean M1 baseline either, and no reset/stash/commit is permitted.

**Missing artifact**, stated precisely: a committed tree (or an exported
byte-level patch bundle) that contains *all* 25 M1 hunks with the I11 Option/Result
delta absent. That artifact does not exist in this repository today, and it cannot
be manufactured under the current read-only constraint.
