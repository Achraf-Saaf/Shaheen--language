# Diagnostics Specification — Shahin Programming Language

## 1. Design Principles

1. **Recover by default** — All errors are non-fatal. The compiler always attempts to continue to find more errors.
2. **No panic** — The compiler never panics on user input errors. `Fatal` is reserved for internal compiler errors.
3. **Span everything** — Every diagnostic attaches to a source span when available.
4. **Error codes** — Each error type has a unique EXXX code for documentation and tooling.
5. **Arabic-first** — Messages are in Arabic. English is secondary.

---

## 2. Diagnostic Types

### 2.1 ADT Definition

```
نوع مستوى_تشخيص {
    خطأ,        // Error — code is invalid
    تحذير,      // Warning — code is valid but suspicious
    ملاحظة,     // Note — additional context for a primary diagnostic
    تلميح,      // Hint — suggestion for fixing
}

هيكل تشخيص {
    المستوى: مستوى_تشخيص,
    الرمز: نص,                  // error code: "E001", "W001"
    الرسالة: نص,                // primary message in Arabic
    النطاق: نطاق,               // source location (0,0,0,0 if unknown)
    مساعدة: [نص],               // optional help suggestions
    التابع: عدد,                 // index of parent diagnostic (-1 = root)
}
```

### 2.2 Collection

```
هيكل مجمع_تشخيصات {
    جميع: [تشخيص],
    عدد_الأخطاء: عدد,
    عدد_التحذيرات: عدد,
}

دالة جديد() -> مجمع_تشخيصات { ... }
دالة أضف(م: &مجمع_تشخيصات, تش: تشخيص) { ... }
دالة هل_هناك_خطأ(م: &مجمع_تشخيصات) -> منطقي { ... }
دالة أخطاء_فقط(م: &مجمع_تشخيصات) -> [تشخيص] { ... }
```

---

## 3. Error Code Table

### 3.1 Lexer Errors (E1XX)

| Code | Name | Severity | Cause | Recovery |
|------|------|----------|-------|----------|
| E100 | `رمز غير معروف` | Error | Character does not match any token pattern | Emit `Illegal` token and continue |
| E101 | `نص غير مغلق` | Error | String literal reaches newline or EOF before closing `"` | Emit partial string content |
| E102 | `تسلسل هروب غير صالح` | Error | `\` followed by unrecognized character outside string | Emit raw char |
| E103 | `تعليق كتلة غير مغلق` | Error | `/*` reaches EOF without `*/` | Emit EOF |
| E104 | `هروب يونيكود غير صالح` | Error | `\u{...}` has malformed hex content | Skip sequence |

### 3.2 Parser Errors (E2XX)

| Code | Name | Severity | Cause | Recovery |
|------|------|----------|-------|----------|
| E200 | `تعبير متوقع` | Error | Token cannot start an expression (no NUD handler) | Skip to next `;`, `)`, `}` |
| E201 | `مفردة متوقعة` | Error | Expected specific token but found something else | Skip until expected token or recovery point |
| E202 | `قوس غير مغلق` | Error | `(`, `[`, or `{` reaches EOF without closing | Insert synthetic close token |
| E203 | `فاصلة متوقعة` | Error | Missing `,` in list (e.g., function params) | Continue to next element |
| E204 | `نقطتان متوقعتان` | Error | Expected `:` after identifier in struct field or type annotation | Skip to next `,` or `}` |
| E205 | `معامل متوقع` | Error | Empty parameter list when params expected | Continue |
| E206 | `جسم دالة متوقع` | Error | Function declaration missing body `{...}` | Skip to next `دالة` or EOF |
| E207 | `نمط غير صالح` | Error | Pattern in match arm is not valid | Skip to next `=>` |
| E208 | `=> متوقعة` | Error | Match arm missing `=>` between pattern and expression | Skip to next `,` or `}` |
| E209 | `نوع غير صالح` | Error | Type signature is malformed | Insert `ErrorType` |
| E210 | `عمق التحليل تجاوز الحد` | Fatal | Recursion depth > 2000 (internal limit) | Abort parsing |
| E211 | `غير_اذا خارج اذا` | Error | `غير_اذا` without preceding `اذا` | Treat as identifier |
| E212 | `غير خارج اذا` | Error | `غير` without preceding `اذا` | Treat as identifier |
| E213 | `التقاط بدون جرب` | Error | `التقط` without preceding `جرب` | Treat as identifier |
| E214 | `استيراد غير صالح` | Error | Import path is empty or malformed | Skip import statement |
| E215 | `هيكل بدون حقول` | Error | `هيكل اسم {}` with no fields (warning in some dialects) | Continue with empty struct |

### 3.3 Semantic Errors (E3XX)

| Code | Name | Severity | Cause | Recovery |
|------|------|----------|-------|----------|
| E300 | `متغير غير معروف` | Error | Using a variable that has not been declared in scope | Treat as error node |
| E301 | `اسم مكرر` | Error | Declaring a variable/function/type with a name that already exists in current scope | Keep first definition |
| E302 | `عدم تطابق الأنواع` | Error | Expression type does not match expected type | Continue with expected type |
| E303 | `عملية غير صالحة` | Error | Operator applied to incompatible types | Continue |
| E304 | `وسيط غير صالح` | Error | Wrong number or type of arguments in function call | Skip extra args or pad missing |
| E305 | `ارجع خارج دالة` | Error | Return statement used outside any function | Treat as statement |
| E306 | `كسر خارج حلقة` | Error | Break used outside a loop | Treat as statement |
| E307 | `استمر خارج حلقة` | Error | Continue used outside a loop | Treat as statement |
| E308 | `خطأ ملكية` | Error | Ownership/borrowing violation | Continue |
| E309 | `لا يمكن فك الاستعارة` | Error | Dereference `*` on a non-pointer type | Treat as no-op |
| E310 | `تحويل نوع غير صالح` | Error | Cast between incompatible types | Skip cast |
| E311 | `فك Optional مطلوب` | Error | Using Optional value without unwrapping | Continue |
| E312 | `فهرس غير صالح` | Error | Index expression on non-indexable type | Continue |
| E313 | `خارج حدود المصفوفة` | Error | Index out of bounds (static analysis only) | Continue |
| E314 | `قسمة على صفر` | Error | Constant division by zero | Treat as zero |
| E315 | `استدعاء غير صالح` | Error | Calling a non-function expression | Continue |
| E316 | `حقل غير معروف` | Error | Accessing a field that does not exist on type | Continue |
| E317 | `دالة غير معروفة` | Error | Calling a function that has not been declared | Continue |
| E318 | `هيكل غير معروف` | Error | Using a struct type that has not been declared | Continue with placeholder |
| E319 | `نوع غير معروف` | Error | Type name does not match any declared type | Continue with error type |
| E320 | `متغير غير قابل للتعديل` | Error | Assigning to a non-mut variable or immutable reference | Skip assignment |
| E321 | `استعارة متضاربة` | Error | Mutable borrow conflicts with existing borrow | Continue |
| E322 | `استخدام بعد النقل` | Error | Using a value after it has been moved | Continue |

### 3.4 Warnings (WXXX)

| Code | Name | Severity | Cause |
|------|------|----------|-------|
| W001 | `متغير غير مستخدم` | Warning | Variable is declared but never used |
| W002 | `قيمة غير مستخدمة` | Warning | Expression result is discarded (e.g., `س + 1` as statement) |
| W003 | `دالة غير مستخدمة` | Warning | Function is defined but never called |
| W004 | `ظل متغير` | Warning | Variable declaration shadows an outer scope variable |
| W005 | `نوع مستنتج` | Warning | Variable type is inferred (not explicit) — informational |
| W006 | `شرط ثابت` | Warning | If/while condition is always true or always false |
| W007 | `قسمة أعداد صحيحة` | Warning | Integer division truncates; use `عائم` for float division |
| W008 | `هيكل بدون حقول` | Warning | Struct with no fields might be a code smell |

---

## 4. Diagnostic Formatting

### 4.1 Single Error Output

```
خطأ[E001]: متغير غير معروف
  --> tests/example.sha:3:5
   |
 3 |     س = 5
   |     ^
   |
مساعدة: استخدم 'متغير' لتعريف المتغير قبل استخدامه
مساعدة: مثال: متغير س = 5
```

### 4.2 Multi-line Error

```
خطأ[E302]: عدم تطابق الأنواع
  --> tests/example.sha:5:10
   |
 5 |     دالة جمع(أ: عدد, ب: نص) { ارجع أ + ب }
   |                     ^^^
   |                     نوع متوقع: عدد
   |
ملاحظة: المعامل الثاني يتوقع 'عدد' لكن تم تمرير 'نص'
تلميح: استخدم تحويل النوع: كـ_عدد(ب)
```

### 4.3 With Parent Diagnostic

```
خطأ[E301]: اسم مكرر
  --> tests/example.sha:5:1
   |
 5 |     دالة جمع(أ, ب) { }
   |     ^^^^^^^^^^^^^^^^
   |
ملاحظة: التعريف السابق هنا:
  --> tests/example.sha:3:1
   |
 3 |     دالة جمع(أ, ب) { }
   |     ^^^^^^^^^^^^^^^^
```

---

## 5. Error Recovery in Phases

### 5.1 Lexer Recovery

**Strategy:** The lexer always produces a token. Unrecognized characters become `غير_قانوني` tokens. The parser handles these like any other token. The lexer never stops.

```
// Input: let x = @ 5
// Tokens: Identifier("let"), Identifier("x"), Assign, Illegal('@'), Number(5)
// Parser: Recovers at Number(5) after seeing Illegal
```

### 5.2 Parser Recovery

**Strategy:** On parse error, skip tokens until a "sync point":
1. `;` — full statement boundary
2. `}` — block boundary (also consumes `}`)
3. Specific expected tokens (e.g., if expecting `)` skip to `)` or `}`)
4. Newline (when at statement level)

```
function recover_to_sync_point(stream: &TokenStream, sync_tokens: [TokenKind]):
    depth = 0
    while not stream.is_at_end():
        tok = stream.peek()
        if tok in sync_tokens and depth == 0:
            return  // stop before consuming sync token
        if tok == '{': depth += 1
        if tok == '}': 
            depth -= 1
            if depth < 0: return  // bail at unmatched '}'
        stream.advance()
```

### 5.3 Semantic Recovery

**Strategy:** The semantic analyzer records errors but continues processing. Unknown types/variables get a default/placeholder type. The MIR generator handles error nodes by treating them as no-ops or zero values.

---

## 6. Diagnostic in the Pipeline

```
Lexer ──► TokenStream ──► Parser ──► AST ──► Semantic ──► MIR
 │           │              │          │         │          │
 └── E1XX ───┘              └── E2XX ──┘         └── E3XX ─┘
                                                            │
                                                            ▼
                                                     [has_errors?]
                                                       /        \
                                                     Yes         No
                                                      │           │
                                                      ▼           ▼
                                                Print all     Continue
                                                diagnostics   to codegen
```

Each phase:
1. Runs independently
2. Collects its own diagnostics
3. Passes partial results to the next phase
4. Next phase may produce additional diagnostics

If Phase 2 (Parser) fails, Phase 3 (Semantic) still runs — it may produce additional useful errors.

---

## 7. Diagnostic ADT in Shahin (`diagnostic.sha`)

The full `diagnostic.sha` file:

```
// ============================================================
//  diagnostic.sha — نظام التشخيصات (Diagnostic System)
//  Self-Hosting Compiler Frontend
// ============================================================

استورد "compiler/span"

// مستويات التشخيص
نوع مستوى_تشخيص {
    خطأ,
    تحذير,
    ملاحظة,
    تلميح,
}

// تشخيص واحد
هيكل تشخيص {
    المستوى: مستوى_تشخيص,
    الرمز: نص,           // error code: "E001"
    الرسالة: نص,         // primary Arabic message
    النطاق: نطاق,        // source location (use new_نطاق(0,0,0,0) for unknown)
}

// مجمع التشخيصات
هيكل مجمع_تشخيصات {
    جميع: [تشخيص],
}

// دوال مساعدة
عام دالة مجمع_جديد() -> مجمع_تشخيصات { ... }
عام دالة أضف_خطأ(م: &مجمع_تشخيصات, رمز: نص, رسالة: نص, نط: نطاق) { ... }
عام دالة أضف_تحذير(م: &مجمع_تشخيصات, رمز: نص, رسالة: نص, نط: نطاق) { ... }
عام دالة أضف_ملاحظة(م: &مجمع_تشخيصات, رسالة: نص, نط: نطاق) { ... }
عام دالة أضف_تلميح(م: &مجمع_تشخيصات, رسالة: نص, نط: نطاق) { ... }
عام دالة هل_هناك_خطأ(م: &مجمع_تشخيصات) -> منطقي { ... }
عام دالة عدد_الأخطاء(م: &مجمع_تشخيصات) -> عدد { ... }
عام دالة عدد_التحذيرات(م: &مجمع_تشخيصات) -> عدد { ... }
عام دالة اطبع_التشخيصات(م: &مجمع_تشخيصات, المصدر: نص) { ... }
```

---

## 8. Implementation Notes

### 8.1 Error Code Format

```
E001      — 3 digits, zero-padded
W001      — W prefix for warnings
```

### 8.2 Unicode Safety

All diagnostic messages use Arabic UTF-8. The error reporter formats lines accounting for:
- Arabic right-to-left rendering (when displayed in compatible terminals)
- Mixed Arabic/ASCII in the same line
- Tab expansion to 4 spaces for column alignment

### 8.3 Testing Diagnostics

```
// Test that a specific error code is generated
متغير diagnostics = مجمع_جديد()
parse_source(code, &diagnostics)
تأكد(هل_هناك_خطأ(&diagnostics))
تأكد(يحتوي_على_خطأ(&diagnostics, "E001"))
```
