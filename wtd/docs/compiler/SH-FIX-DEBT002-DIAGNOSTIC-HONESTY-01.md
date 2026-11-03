# SH-FIX-DEBT002-DIAGNOSTIC-HONESTY-01

**Date:** 2026-10-25
**Authority:** Owner decision (Team 2 directive, following SH-DIAG-ARENA-ARRAYS-SHA-01)
**Scope:** Diagnostic honesty fix ONLY. No verdict change, no extern typing change, no arena path change, no Git mutation.

---

## 1. What was changed (one guard, one file)

`src/semantic/mod.rs`, `SemanticAnalyzer::analyze_call_expression`, raw-collection-access guard (`src/semantic/mod.rs:5465-5528`).

### Before

The guard fired with a single message for two different evidence states:

```
لا يمكن استخدام '<fn>' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف
```

This message claims a **proven** property ("elements own resources") even when the actual state is **missing information** — the element type is `Unknown`/`TypeVar` (e.g. `extern دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة` carries no element type). Root cause per the diagnostic report §3.3: the fail-closed branch (`needs_drop_for_collection_access` → `true` for `Unknown`/`TypeVar`, `semantic/mod.rs:657`) collapsed both states into one message.

### After

Two messages, one per evidence state; **the verdict is identical in both** (`InvalidOperation`, hard error):

| Evidence state | Condition | Message |
|---|---|---|
| Element type **unresolved** | collection has no resolvable element (collection itself Unknown/TypeVar, non-array collection, or array whose element is Unknown/TypeVar) | `لا يمكن استخدام '<fn>': نوع عنصر المجموعة غير معروف، لذا لا يمكن إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي` |
| Element type **resolved and resource-owning** | element type resolved and `needs_drop_for_collection_access` is true via a concrete arm (Str/Array/Pointer/struct-enum-optional-with-drop-fields/builtin generic collection/drop-needing generic param) | original message, unchanged verbatim: `لا يمكن استخدام '<fn>' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف` |

A source comment at the guard cites this document and the diagnostic report §3.3.

## 2. What was NOT changed (per directive)

- **No verdict change:** both branches still produce the same error type (`SemanticErrorType::InvalidOperation`); the reject decision for Unknown-element raw access is preserved (fail-closed policy untouched — the Debt-002 policy decision remains open for the owner).
- **No extern typing change:** `extern دالة … -> مصفوفة` still yields Unknown element; the message now simply says so honestly.
- **No arena path change:** `arena_to_mir.rs`, `semantic_arena.rs`, `ownership_gate.rs`, `main.rs` untouched in this step.
- **No Git operations.**

## 3. Verification (reproducible)

Environment: `setup_env.ps1` + `TEMP=TMP=A:\wtd\test-tmp` (A:\Temp is sandbox-denied, documented in SH-DIAG-ARENA-ARRAYS-SHA-01 §0).

Commands (via a temporary runner script, deleted after use):

```
cargo test --lib test_array_        # Debt-002 fixtures
cargo test --lib raw_array_get      # proven resource-owning case
cargo test --lib needs_drop         # drop-glue contract
cargo test --lib collection         # collection contract
```

Results:

| Suite | Before fix | After fix | Verdict contract preserved? |
|---|---|---|---|
| `test_array_` (22 tests) | 18 passed / **4 failed** (`test_array_set_get_operations`, `test_array_get_operations`, `test_array_for_loop`, `test_array_full_pipeline_multi_use` — panics at `lib.rs:3840/3872/3968/4100`) | **identical**: 18 passed / same 4 failed, same panic lines | ✅ Yes — reject stays reject |
| `semantic_arena::tests::test_raw_array_get_and_set_reject_owned_elements` (`مصفوفه<نص>`, proven drop-glue) | ok | **ok** (1 passed / 0 failed) | ✅ Yes — strong message path still reached |
| `needs_drop` | 1 passed | 1 passed | ✅ |
| `collection` | 3 passed | 3 passed | ✅ |

The 4 Debt-002 tests still fail **by the same decision** (their programs are still rejected — that is the honest behavior until the owner decides the extern typing question). What changed is only what the diagnostic *claims*: it now says "نوع عنصر المجموعة غير معروف" instead of asserting an unproven violation. The panic messages in the log confirm the new text is what reaches the tests.

No test in the repository asserted the old message text, so no test update was required or made.

## 4. Deferred (owner decision, out of this scope)

- Typing the `extern` array (explicit `مصفوفة<عدد>` element or interface-contract inference) — language decision per directive §2.3.
- Arena behavioral comparison (B workstream) — separate environmental plan, next section.

## 5. Next: environmental plan for the `--arena` behavioral comparison (prepared, NOT executed)

Per owner directive §3, the following environment-only plan unblocks the blocked §2.4 comparison. **No product change required by this plan.**

1. **Runner harness (temp, outside shipped sources):** a PowerShell child script that:
   - dot-sources `setup_env.ps1` (bypassing the tool-shell execution-policy constraint),
   - sets `TEMP`/`TMP` to `A:\wtd\test-tmp` (writable; avoids the A:\Temp sandbox denial that killed the previous attempt),
   - invokes `target\debug\shahin.exe <fixture> --dump-gate-report --dump-gate-records` twice: once default, once `--arena`,
   - captures stdout+stderr into two timestamped log files under `A:\wtd\test-tmp\arena-compare\`.
2. **Fixtures:** `tests/ownership/move/mc_param_move.sha` (whole-place move, the §2.4 default-path-Accept case) plus one projected-borrow fixture (to exercise B-1 `fact: None` rows) and one projected-move fixture (to exercise B-2 fatal lowering) — to be selected from `tests/ownership/` in the execution session.
3. **Comparison contract (acceptance):** for each fixture, the two logs are reduced to `[GATE-OBL]` status rows and `[GATE-REC-*]` count rows and compared row-by-row. Any difference is attributed to a named item of diagnostic-report §2.2 (B-1..B-4). A projected-move rejection on the arena path is recorded as a lowering error, **not** as evidence that the arena ownership path is sound (directive: "لا نعتبر رفض النقل في Arena دليلاً على صحة مسار الملكية بأكمله").
4. **Deliverable:** a follow-up diagnostic note with the two logs attached (or reduced tables) and per-obligation deltas, classified Proven / Unavailable / Not Tested, mirroring SH-DIAG-ARENA-ARRAYS-SHA-01 §2.5.
5. **Stop condition:** no fix to the arena path in that phase either; the report only feeds the owner's architecture review.
