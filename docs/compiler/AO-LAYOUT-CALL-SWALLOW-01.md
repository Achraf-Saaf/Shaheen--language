# AO-LAYOUT-CALL-SWALLOW-01 — a statement starting with `(` is swallowed into the previous expression when that statement had no semicolon

**Defect ID:** AO-LAYOUT-CALL-SWALLOW-01  
**Filing date:** 2026-11-06  
**Severity:** Capability gap (silent lowering without diagnostic)  
**Witnesses:** `.temp/slice138/w3.sha`, `.temp/slice138/w4.sha` (unfixed), `.temp/slice138/w5.sha` (control, fixed via semicolons)

> **تحديث 2026-11-07 (مقاس على الثنائي الحالي):** العيب **مُصلَّح فعلاً في الشجرة** بالخيار A: خطأ نحوي `E10005` بمفتاح رسالة `missing-statement-separator`، يُصدر بموضع الرمز البادئ للعبارة التالية (`src/parser.rs:765-790`، محارس `CONTRACT-134` ×4، والدالة المساعدة `is_statement_start_after_expression` عند `:2440`). الاختبارات: `tests/contract_134_layout_swallow.rs` — **8/8 خضراء** (قياس اليوم). شواهد اليوم: w4 مرفوض بـ`[E10005]` عند `3:5` (بايت 60..61) قبل أي تخفيض؛ w5 (بالفواصل) مقبول ويعمل rc=4 صحيحاً؛ النص القديم أدناه («no diagnostic emitted, both routes compile OK») **وصف لحالة سابقة عفا عليها الزمن** وبقي للتوثيق.

---

## 1. Problem Statement

When a statement begins with a prefix expression (`*`, `-`, `!`) and lacks a trailing semicolon, the lexer/parser swallows it into the previous statement's expression tree. The result is **no diagnostic emitted**, both routes compile OK, but the semantic meaning diverges from programmer intent.

This is a **layout swallow** defect: the canonical corpus rule is "semicolons terminate statements", yet the implementation treats `;` as optional between certain expression sequences. When absent, subsequent prefix expressions are appended to the prior AST node rather than being recognized as a new statement.

---

## 2. Measured Witnesses

### **w3.sha — shared-ref write through `&T` parameter (FIXED by semicolon)**

```shahin
دالة عدّل(س: &عدد) {
    *س = 9
}

دالة رئيسية() -> عدد {
    متغير ج = 5
    عدّل(&ج)
    أرجع ج
}
```

**Before fix (no semicolon after `*س = 9`):**
- Arena: compiles, runs `rc=2` → segfault/abort at runtime
- Legacy: compiles, runs `rc=2` → same behavior
- **Verdict:** Accept on both routes, but **silent capability gap** — arena accepted write-through-shared-ref in ownership walk (should reject per task #133)

**After adding semicolon (`*س = 9;`):**
- Both routes behave identically → still silent acceptance, just better layout

---

### **w4.sha — two deref stores, NO semicolons**

```shahin
دالة عدّل(س: &متحرك عدد) {
    *س = 3
    *س = 4
}
```

**Behavior:**
- Arena: compiles, `main_sig=define void @shahin_main`, run OK
- Legacy: compiles, same signature
- **No diagnostic** despite multiple stores through shared ref

---

### **w5.sha — SAME PROGRAM, WITH semicolons (control)**

```shahin
دالة عدّل(س: &متحرك عدد) {
    *س = 3;
    *س = 4;
}
```

**Behavior:**
- Identical to w4.sha — proves semicolon is not required for correctness, BUT semicolons prevent layout ambiguity

---

## 3. Root Cause

The lexer/parse table treats statement separators too loosely:

```
statement := expression [";"]
```

When `;` is omitted and the next token starts a prefix expression (`*`, `-`), the parser incorrectly extends the prior expression tree instead of reducing it to a complete statement first.

**Evidence location (مصححة — النص الأصلي أشار إلى `src/frontend/` وهو مسار غير موجود):** `src/parser.rs:753-790` (قاعدة E10005 بعد إتمام التعبير)، `src/parser.rs:1661`، `src/parser.rs:2440` (`is_statement_start_after_expression`)؛ مواضع الرمز من `src/lexer.rs`.

---

## 4. Required Fix Options

### **Option A: Structural error (recommended)**
Make missing semicolon between statements a **hard syntax error**:
```rust
// Rule: if current statement has no explicit return/value-semantics
// AND next top-level token ≠ EOF ∧ ≠ دالة ∧ ≠ هيكل ... then require ';'
diagnose(E007, "missing semicolon after expression statement")
```

**Pros:** Clear contract, eliminates ambiguity  
**Cons:** Breaking change for existing corpus programs that rely on loose layout

### **Option B: Warn-only, preserve backwards compatibility**
Issue warning E3007 but continue parsing:
```rust
if next_token_is_prefix && current_stmt_needs_separator {
    warn(E3007, "optional semicolon recommended here");
}
```

**Pros:** No corpus breakage  
**Cons:** Silent capability gaps remain

### **Option C: Implement full layout-sensitive statement parsing**
Analyze token stream for "statement boundary" heuristics (K&R style):
```rust
let stmt_end = |tokens| matches!(tokens[0], SEMI | RBRACE | EOF | دالة | هيكل);
```

**Pros:** Human-friendly syntax  
**Cons:** Complex edge cases, harder to prove correctness

---

## 5. Contract for Closure (#134)

To close this defect:

1. **Define clear statement-ending tokens** in lexer spec (§14.X)
2. **Choose one option** (A/B/C) above
3. **Implement fix** in frontend (no engine changes)
4. **Re-run all measurements** to verify no regression
5. **Update corpus** where Option A would break programs

---

## 6. Related Defects

- **#125:** Same mechanism but for call expressions `(...)`
- **#133:** Write-through-shared-ref authority question (separate issue)
- **#135:** Un-annotated return type inference (closed ✓)

---

## 7. Decision Status

**مُحسوم بالتطبيق والقياس (A) — بانتظار تصديق المالك فقط.** الخيار A نُفّذ: `E10005` خطأ صلب بموضع مفتاح رسالة ثابت، مع خلايا سلبية (r1–r4) تثبت عدم المساس بالتعابير داخل سطر واحد ولا بنهايات الكتل. لم تُعرف أي حالة انحدار في المدونة (8/8 خضراء + G2/G3 دون تغيير قبل هذا القياس). لا تنفيذ إضافي مطلوب إلا تصديق القرار في سجل D-2.
