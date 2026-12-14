# AO-E30003-DIAGNOSTIC-CONTRACT-01 — read-only diagnostic contract for `E30003`

*Status:* **CONTRACT ONLY — no production change made.** Implementation waits for a
separate approval (owner ruling: "التنفيذ ينتظر مراجعة العقد").
*Predecessor:* `AO-OWNERSHIP-SIGNATURE-KEY-01` (F3 **closed, no normalization defect
established**).
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · HEAD `df1efa2` · no `git add/commit/reset/stash`.
*Explicitly out of scope:* F1 (condition policy), F4 (unknown receiver), F5 (diagnostics
quality beyond this contract), the 648-file corpus sweep, any change to language
semantics or ownership rules.

> **Non-goal, stated up front.** Reducing the number of `E30003` messages is **not** a
> success criterion of this contract. The success criterion is that each emitted
> diagnostic is *true of its cause*, and that no diagnostic claims a cause that was not
> established.

---

## 1. What emits `E30003`, and from which state

| item | evidence |
|---|---|
| emitter | `src/semantic/mod.rs:5523`, inside `fn analyze_call_expression(&mut self, expr: &CallExpression)` (starts `:5389`) |
| condition | `self.ownership.function_signatures().get(&func_name)` returned `None`, with `func_name` already resolved from the call's `Identifier` |
| state available at that point (measured, references within 120 lines above the site) | `self.current_scope`, `self.ownership`, `self.get_struct_method(..)`, `self.get_enum(..)`, `self.unify(..)`, `self.add_error(..)` |
| the callee-existence witnesses that exist on the analyzer | `function_return_types: HashMap<String, ShahinType>` (`:899`), `discovered_functions: Vec<String>` (`:930`, filled at `:3012`, `:3033`, `:3059`, `:3062` from `FunctionStatement` **and** `ExternStatement`; cleared at `:3005`, `:3054`) |
| the registry itself | `src/ownership.rs:3401` register → `:3826`; lookup `:3829`; key = the name string as received |

### 1.1 A code-identity defect, independent of cause

`SemanticErrorType::OwnershipError` maps to `error_codes::OWN_USE_AFTER_MOVE`
(`src/semantic/mod.rs:2146` → `src/diagnostic.rs:461`, `E30003`). The ownership code
table (`src/diagnostic.rs:457-466`) defines `OWN_CANNOT_MOVE`…`OWN_DIVISION_BY_ZERO`
but has **no code for a missing signature**, so an *internal registration gap* is
rendered with the code that means **"use after move"**.

That is a diagnostic-identity defect that exists **before** any cause analysis: even a
perfectly classified case is printed under a misleading code. The contract therefore
requires a **distinct code** for the registration gap (proposal: `OWN_MISSING_SIGNATURE`,
`ErrorCode::ownership(10)` → `E30010`) and reserves `E30003` for its documented meaning.
This is a diagnostics change only; it does not touch ownership rules.

---

## 2. Cause classes in the current sample, and the responsible phase

Source of the counts: 60-file sample, 3 046 messages, **165 unique `(file, name)` pairs**
(`target/d1-evidence/e30003_classes.txt`, produced in `AO-OWNERSHIP-SIGNATURE-KEY-01` §3).

| # | class | pairs | example | responsible phase | what that phase knows |
|---|---|---|---|---|---|
| C1 | name appears nowhere | 83 | `gcd`, `بحث_خطي`, `المضروب_enisursive` | **name resolution** (semantic, `analyze_call_expression`) | no entry in `function_return_types` / `discovered_functions` |
| C2 | definition split by a space (`X_ Y`) | 56 | `دالة بحث_ خطي(...)` called as `خطي(...)` | **parser** (the identifier ends at the space); the call then resolves to nothing | parser has already recorded an error *and* a location (`error_locations()`) |
| C3 | name present in the file but never a definition head | 17 | `حجم_هيكل` | name resolution, same as C1 | same as C1 |
| C4 | defined in the file, signature still missing | 4 | `خيط_عدد` (extern, standalone stdlib file); `_توليد_تعليمات` (default-arg expression); `جديد` (called as `دائرة جديد(5)`, method syntax); `تطبيق_closing` (closure-typed parameter) | **registration** (pre-registration / statement walk), not resolution | the name *is* in `discovered_functions` (and/or `function_return_types`), yet the table has no entry |
| C5 | suffix variant of a real entry point | 2 | `مصفوفه_جديد` vs registered `مصفوفه_جديده` | name resolution | not present under either name; **must not** be matched by prefix |
| C6 | stdlib name matched only as text | 2 | `ASCII`, `خطي` | same as C2/C3 | the names come from space-split definitions in `comprehensive_test.sha` |

**C1 + C3 + C5 + C6 (104 pairs) are "the callee does not exist" candidates.**
**C4 (4 pairs) is the class where "unknown function" would be a lie.**
**C2 (56 pairs) is a parse-level cause whose *root* diagnostic already exists.**

---

## 3. Ordered decision procedure (proposed, not implemented)

At the current `E30003` site, in this order — each guard exists to keep a claim
*provable from state at that phase*:

```
0. If the parser reported an error whose span overlaps this call
      -> emit nothing for the signature (cascade suppression; the parse error is the
         root and is already reported).  [C2]
1. Else if the callee is a struct method or enum variant
      -> already handled earlier in the function; unreachable here.
2. Else if the name is KNOWN to the analyzer as a function
      (function_return_types contains it OR discovered_functions contains it)
      -> registration gap: keep the internal diagnostic, under the NEW code
         (OWN_MISSING_SIGNATURE).  NEVER report "unknown function".  [C4]
3. Else if the name is unknown to the analyzer
      -> "unknown function '<name>'" (a resolution diagnostic; proposal
         E20009 / SEM_UNKNOWN_FUNCTION), naming the call site.
      [C1, C3, C5, C6]
4. Else (unreachable by construction)
      -> keep the current E30003 unchanged and log it as an invariant violation.
```

Two properties make this safe:

* **Guard 2 precedes guard 3.** A function that exists but whose signature registration
  failed can never be reported as unknown — the contract's architectural condition.
* **Guard 0 precedes both.** A construct the parser already failed on cannot produce a
  *second, differently-worded* claim about the same site.

### 3.1 The witness ordering is VERIFIED (read-only)

Checked in `src/semantic/mod.rs::analyze_inner` (`:2996`): the discovery pass runs to
completion **before** the analysis pass begins.

```
3005  self.discovered_functions.clear();
3007  for stmt in &program.statements {        <- discovery pass: FunctionStatement
3012/3033  self.discovered_functions.push(func_name)
3054  self.discovered_functions.clear();
3055  for stmt in &program.statements {        <- discovery pass: Function + Extern
3059/3062  push(func_stmt.name) / push(extern_stmt.name)
3069  for stmt in &program.statements {        <- ANALYSIS pass (calls analyzed here)
```

So guard 2's witness is available at the `E30003` site, and C4 can be separated from C1.
Acceptance criterion 2 is therefore satisfied **as a code fact**; the implementation must
still prove it with a test (T3).

Consequence worth recording: an extern declaration is also discovered (`:3062`), so the
`extern, standalone stdlib file` member of C4 is covered by the same witness.

### 3.2 An existing second emitter must be reconciled

The analyzer already validates signature coverage *globally*:

* `:3097` — "Signature coverage validation — every discovered function must have a signature";
* `:3111` — the validator walks `self.discovered_functions` (`:3115`);
* `:3130` — *"Compiler Internal Error — Missing ownership signature for function '{}'. This
  indicates a compiler registration bug."*

That is the **correct home** for a registration gap: it is a whole-program property, not a
per-call one. The contract therefore requires the per-call site to stop inventing that
message and to defer to this validation. To verify during implementation: a name that is
in `discovered_functions` without a signature should produce the `:3130` diagnostic
**once**, not once per call site -- which also removes duplicate noise without changing
any meaning.


---

## 4. Proposed tests (to be written with the implementation, not now)

All cells run the real binary with `--dump-gate-report` and assert on the *diagnostic*,
never on a message count. Sources embedded ASCII-only as `\u{...}` escapes.

| # | cell | asserts |
|---|---|---|
| T1 | unknown function, no definition anywhere (`gcd`-shape) | output contains **"unknown function"** and does **not** contain `E30003` |
| T2 | function defined, signature present (normal case) | accepted; no ownership diagnostic of any kind |
| T3 | **negative / architectural**: function defined, signature deliberately unavailable (the `خيط_عدد` extern-standalone shape) | must **not** say "unknown function"; must say the registration-gap diagnostic |
| T4 | **negative**: `مصفوفه_جديد` (suffix variant) | must **not** resolve to `مصفوفه_جديده`'s signature; must not be Prefixed-matched; reported as unknown |
| T5 | **negative**: two different names, one defined (`تحين` vs `تحيه`) | the call must not borrow the other's signature (already pinned in `tests/ownership_signature_key_cells.rs`; keep it) |
| T6 | parse-broken definition (`دالة بحث_ خطي(...)`) with a call to `خطي` | the parse error is reported **once**; the call site must not produce a *contradictory* extra claim (guard 0) |
| T7 | default-argument / closure-parameter function (C4 sub-cases) | classified with the registration gap, or, if the cause proves different, its own diagnostic — never "unknown" |
| T8 | `E30003` keeps its documented meaning | a genuine use-after-move program still reports `E30003` (guards against the code being silently repurposed) |

T8 is the guard against the classic failure of this kind of change: making the noise go
away by redefining the code that the noise used.

---

## 5. Acceptance criteria (before requesting implementation approval)

1. **Cause table complete for the sample:** every one of the 165 pairs is assigned to
   C1–C6 with the evidence used (file, line, registry state), no residue.
2. **Witness ordering proven:** a measurement shows `discovered_functions` and
   `function_return_types` are populated before `analyze_call_expression`, *or* the
   contract is amended to the witness that is actually available. Without this, C4 cannot
   be separated from C1 and no implementation may proceed.
3. **Guard 2 is demonstrable:** a test proves an existing-but-unregistered function is
   *not* reported as unknown (T3).
4. **Guard 0 is demonstrable:** a parse-broken program does not receive a contradictory
   duplicate claim (T6).
5. **Code identity is restored:** the registration gap has its own code; `E30003` still
   means use-after-move (T8). No existing test's *meaning* changes except where this
   contract states.
6. **No semantic delta:** `cargo test --lib` keeps 1775 passed / 28 failed / 7 ignored
   with the same 28 names, and all cell targets stay green.
7. **No name merging:** T4/T5 and the existing `negative_*` cells stay green; the
   implementation introduces **no** normaliser, no prefix matching, no whitespace
   stripping, no suffix folding.
8. **Counts are reported, not targeted:** the E30003 delta is reported per class with its
   cause; a smaller number is not evidence of success and a larger one is not evidence of
   failure.

---

## 6. What this contract deliberately does not decide

* Whether the language should accept spaces inside identifiers (C2). That is a language
  decision; the contract only requires that the *root* diagnostic is the parse one.
* Whether `مصفوفه_جديد` should exist as an alias (C5). Merging it would change the
  language surface and is forbidden by the F3 ruling.
* Anything about F4 (unknown receiver types) or F1 (condition policy).

*Prepared as a read-only analysis; the tree contains no production change from this
contract.*
