# AST Specification — Shahin Programming Language

## 1. Design Principles

1. **Flat ADT structure** — Single `نوع` (enum) per category: one for expressions, one for statements, one for types, one for patterns. No deep trait-object hierarchies.
2. **No visitor pattern** — The self-hosted compiler uses `طابق` (match) directly. Simpler, faster, no boilerplate.
3. **Optional spans** — Each node carries an optional `نطاق` (Span) for error reporting, but it's not required for internal nodes.
4. **No RefCell or interior mutability** — Semantic analysis happens in a separate pass; the AST is immutable after parsing.
5. **Separate files** — `ast.sha` defines only the AST types. Parser constructs these types directly.

---

## 2. AST Module (`ast.sha`)

### 2.1 Span (from `span.sha`)

```
// مستورد من ملف span.sha
هيكل نطاق {
    سطر_بداية: عدد,
    عمود_بداية: عدد,
    سطر_نهاية: عدد,
    عمود_نهاية: عدد,
}
```

### 2.2 Program

```
نوع برنامج {
    الجمل: [جملة],       // top-level statements
}
```

The `برنامج` is the root node. Top-level statements include function declarations, struct declarations, enum declarations, imports, externs, and global variable declarations.

---

### 2.3 Statement Type (`جملة`)

```
نوع جملة {
    // === Declarations ===
    إعلان_دالة(د: إعلان_دالة),
    إعلان_متغير(م: إعلان_متغير),
    إعلان_ثابت(م: إعلان_متغير),        // ثابت is same structure as متغير
    إعلان_هيكل(ه: إعلان_هيكل),
    إعلان_نوع_معدود(ن: إعلان_نوع_معدود),   // enum
    إعلان_خارجي(خ: إعلان_خارجي),
    إعلان_استيراد(م: نص),              // استورد "path"
    إعلان_صفة(ص: إعلان_صفة),            // trait
    إعلان_تطبيق(ت: إعلان_تطبيق),         // impl Trait for Type
    إعلان_صنف(ص: إعلان_صنف),            // type alias
    إعلان_عام(ج: &جملة),               // عام prefix (reference to wrapped statement)

    // === Control Flow ===
    جملة_اذا(ش: جملة_اذا),
    جملة_بينما(ب: جملة_بينما),
    جملة_لكل(ل: جملة_لكل),
    جملة_كرر(ك: جملة_كرر),
    جملة_اطابق(م: جملة_اطابق),          // match
    جملة_اختر(خ: جملة_اختر),            // switch
    جملة_جرب_و_التقط(ج: جملة_جرب),

    // === Jumps ===
    جملة_ارجاع(ق: تعبير),              // optional return value
    جملة_اكسر,
    جملة_اكمل,

    // === Blocks & Expressions ===
    جملة_كتلة(ب: [جملة]),
    جملة_تعبير(ت: تعبير),

    // === Error Recovery ===
    جملة_خطأ(رسالة: نص),               // parse error placeholder
}
```

### 2.4 Function Declaration

```
هيكل إعلان_دالة {
    عام: منطقي,
    تزامني: منطقي,
    اسم: نص,
    معاملات_نوع: [معامل_نوع],           // generic type params <T, U>
    المعاملات: [معامل_دالة],
    نوع_الارجاع: نوع_توقيع,
    الجسم: [جملة],                      // function body
}

هيكل معامل_دالة {
    الاسم: نص,
    النوع: نوع_توقيع,
    مرجع: منطقي,                        // & reference
    مرجع_متحرك: منطقي,                  // &mut reference
}

هيكل معامل_نوع {
    الاسم: نص,
    الحدود: [نص],                       // trait bounds (optional)
}
```

### 2.5 Variable Declaration

```
هيكل إعلان_متغير {
    الاسم: نص,
    النوع: نوع_توقيع,                    // may be NullType if inferred
    القيمة: تعبير,
}
```

### 2.6 Struct Declaration

```
هيكل إعلان_هيكل {
    عام: منطقي,
    الاسم: نص,
    معاملات_نوع: [معامل_نوع],
    الحقول: [حقل_هيكل],
    الدوال: [دالة_هيكل],
}

هيكل حقل_هيكل {
    الاسم: نص,
    النوع: نوع_توقيع,
}

هيكل دالة_هيكل {
    الاسم: نص,
    المستقبل: مستقبل_دالة,               // self/&self/&mut self
    المعاملات: [معامل_دالة],
    نوع_الارجاع: نوع_توقيع,
    الجسم: [جملة],
}

نوع مستقبل_دالة {
    ذات,                                 // self (by value)
    مرجع_ذات,                            // &self
    مرجع_متحرك_ذات,                      // &mut self
}
```

### 2.7 Enum Declaration

```
هيكل إعلان_نوع_معدود {
    عام: منطقي,
    الاسم: نص,
    معاملات_نوع: [معامل_نوع],
    المتغيرات: [متغير_نوع_معدود],
}

نوع متغير_نوع_معدود {
    وحدة(الاسم: نص),                    // Color::Red
    معرف(الاسم: نص, قيمة: عدد),         // explicit discriminant: Red = 1
    محتوى(الاسم: نص, حقول: [حقل_نوع_معدود]),  // Option::Some(value)
}

هيكل حقل_نوع_معدود {
    الاسم: نص,                           // may be empty for positional fields
    النوع: نوع_توقيع,
}
```

### 2.8 Extern Declaration

```
هيكل إعلان_خارجي {
    الاسم: نص,
    المعاملات: [معامل_دالة],
    نوع_الارجاع: نوع_توقيع,
}
```

### 2.9 Trait Declaration

```
هيكل إعلان_صفة {
    عام: منطقي,
    الاسم: نص,
    الدوال: [دالة_صفة],
}

هيكل دالة_صفة {
    الاسم: نص,
    المعاملات: [معامل_دالة],
    نوع_الارجاع: نوع_توقيع,             // method with no body in trait
}
```

### 2.10 Impl Trait

```
هيكل إعلان_تطبيق {
    اسم_الصفة: نص,
    اسم_النوع: نص,                    (* impl_target: نمط عام أو نوع ملموس *)
    المعاملات_النوعية: [معامل_نوعي],  (* I9.3 D1 — صريحة داخل <> فقط *)
    الدوال: [إعلان_دالة],
}

هيكل معامل_نوعي {
    الاسم: نص,
    القيود: [نص],                     (* I9.3 D3 — مفصولة بـ + *)
    ثابت: منطقي,                      (* I9.3 — يدعم معاملات const مثل الدوال *)
}
```

> **ADR-009 Amendment 01 (I9.3):** `المعاملات_النوعية` اختيارية (قاعدة §3 `type_params`). لا استنتاج ضمني — أي معرّف في `اسم_النوع` غير معلن في `المعاملات_النوعية` = خطأ Semantic `متغير نوع غير معلن`.

### 2.11 Type Alias

```
هيكل إعلان_صنف {
    عام: منطقي,
    الاسم: نص,
    النوع_الأصلي: نوع_توقيع,
}
```

### 2.12 Control Flow Statements

```
هيكل جملة_اذا {
    الشرط: تعبير,
    ثم: [جملة],
    غير_اذا: [زوج_شرط_كتلة],             // else-if chain
    غير: [جملة],                          // optional else block
}

هيكل زوج_شرط_كتلة {
    الشرط: تعبير,
    الكتلة: [جملة],
}

هيكل جملة_بينما {
    الشرط: تعبير,
    الجسم: [جملة],
}

// جملة_لكل (range for) — الصيغة المعتمدة: لكل IDENT من expr إلى expr block
هيكل جملة_لكل {
    المتغير: نص,                          // loop variable name
    البداية: تعبير,                        // start: expr after من (lower bound)
    النهاية: تعبير,                        // end: expr after إلى (upper bound, inclusive)
    الجسم: [جملة],
}

// جملة_لكل_نمط_سي (C-style for) — لكل ( init ; cond ; update ) block
هيكل جملة_لكل_نمط_سي {
    التهيئة: تعبير?,                       // optional init statement
    الشرط: تعبير?,                         // optional condition
    التحديث: تعبير?,                       // optional update expression
    الجسم: [جملة],
}

هيكل جملة_كرر {
    العدد: تعبير,                          // repeat count
    الجسم: [جملة],
}

هيكل جملة_اطابق {
    التعبير: تعبير,
    الأذرع: [ذراع_مطابقة],
}

هيكل ذراع_مطابقة {
    النمط: نمط,
    التعبير: تعبير,
}

هيكل جملة_اختر {
    التعبير: تعبير,
    الحالات: [حالة_اختيار],
    الافتراضي: [جملة],                     // optional default
}

هيكل حالة_اختيار {
    القيمة: تعبير,
    الجسم: [جملة],
}

هيكل جملة_جرب {
    الجرب: [جملة],
    المتغير: نص,                           // catch variable name
    الالتقاط: [جملة],                      // catch block
}
```

---

### 2.13 Expression Type (`تعبير`)

```
نوع تعبير {
    // === Literals ===
    عدد_صحيح(قيمة: عدد),
    عدد_عائم(قيمة: عائم),
    نص_حرفي(قيمة: نص),
    منطقي(قيمة: منطقي),
    فارغ,                                 // null
    بعض(تعبير),                            // some(expr)
    لا_شئ,                                 // none

    // === Identifiers ===
    معرف(اسم: نص),

    // === Unary Operations ===
    أحادي(ع: أحادي),

    // === Binary Operations ===
    ثنائي(ع: ثنائي),

    // === Assignment ===
    تعيين(هدف: &تعبير, قيمة: &تعبير),

    // === Call & Access ===
    استدعاء(م: استدعاء),
    فهرس(م: فهرس),
    حقل(ح: حقل),

    // === Type Operations ===
    تحويل_نوع(ت: تحويل_نوع),
    مرجع(م: مرجع),
    إلغاء_مرجع(تعبير),

    // === Enums ===
    وصول_نوع_معدود(و: وصول_نوع_معدود),
    إنشاء_نوع_معدود(ا: إنشاء_نوع_معدود),

    // === Structs ===
    حرفية_هيكل(ح: حرفية_هيكل),

    // === Arrays ===
    مصفوفة_حرفية(ع: [تعبير]),

    // === Function Literals ===
    دالة_حرفية(د: إعلان_دالة),              // anonymous function

    // === Closures ===
    غلاق(غ: غلاق),

    // === Blocks ===
    كتلة_تعبير(ج: [جملة]),                  // { ... } as expression

    // === Question Operator ===
    علامة_استفهام(تعبير),                    // expr?

    // === Conditional ===
    شرط_تعبير(ش: جملة_اذا),                // if/else as expression

    // === Error Propagation ===
    رم(تعبير),                              // throw expr
}
```

### 2.14 Unary Operation

```
هيكل أحادي {
    المعامل: نص,     // "-", "!", "~"
    التعبير: تعبير,
}
```

### 2.15 Binary Operation

```
هيكل ثنائي {
    اليسار: تعبير,
    المعامل: نص,     // "+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=",
                     // "<<", ">>", "&", "|", "^", "و", "او"
    اليمين: تعبير,
}
```

### 2.16 Call

```
هيكل استدعاء {
    المُستَدعى: تعبير,           // function or method expression
    الوسائط: [تعبير],
}
```

### 2.17 Index

```
هيكل فهرس {
    المُفَهرَس: تعبير,
    المؤشر: تعبير,
}
```

### 2.18 Field Access

```
هيكل حقل {
    الكائن: تعبير,
    الحقل: نص,                   // field or method name
    استدعاء: [تعبير],            // if method call, the args; empty for field access
}
```

### 2.19 Type Cast

```
هيكل تحويل_نوع {
    التعبير: تعبير,
    النوع_الهدف: نوع_توقيع,
    غير_آمن: منطقي,
}
```

### 2.20 Reference

```
هيكل مرجع {
    التعبير: تعبير,
    متحرك: منطقي,                 // false = &, true = &mut
}
```

### 2.21 Enum Access

```
هيكل وصول_نوع_معدود {
    النوع: نص,                    // Option
    المتغير: نص,                  // Some
}

هيكل إنشاء_نوع_معدود {
    النوع: نص,
    المتغير: نص,
    الوسائط: [تعبير],
}
```

### 2.22 Struct Literal

```
هيكل حرفية_هيكل {
    الاسم: نص,
    الحقول: [حقل_قيمة],
}

هيكل حقل_قيمة {
    الاسم: نص,
    القيمة: تعبير,
}
```

### 2.23 Closure

```
هيكل غلاق {
    المعاملات: [معامل_غلاق],
    نوع_الارجاع: نوع_توقيع,
    الجسم: [جملة],                 // closure body (always block)
    منقول: منطقي,                  // move closure?
}

هيكل معامل_غلاق {
    الاسم: نص,
    النوع: نوع_توقيع,
}
```

---

### 2.24 Pattern Type (`نمط`)

Used in match arms and if-let/while-let.

```
نوع نمط {
    نمط_بدل,                       // _ wildcard
    نمط_حرفي_عدد(قيمة: عدد),
    نمط_حرفي_نص(قيمة: نص),
    نمط_منطقي(قيمة: منطقي),
    نمط_ربط(اسم: نص),              // identifier binding
    نمط_نوع_معدود(ن: نمط_نوع_معدود),
}

هيكل نمط_نوع_معدود {
    النوع: نص,                      // Option
    المتغير: نص,                    // Some
    الروابط: [نص],                  // bound variables: Some(x, y)
}
```

---

### 2.25 Type Signature (`نوع_توقيع`)

```
نوع نوع_توقيع {
    اسمي(اسم: نص),                       // عدد, نص, منطقي, شخص, etc.
    مرجعي(ن: &نوع_توقيع, متحرك: منطقي),  // &T or &mut T
    عام(ن: نص, حدود: [نص]),              // T: Display
    معمم(اساسي: نص, وسائط: [نوع_توقيع]),  // قائمة[عدد], مصفوفة[عدد, 4]
    فارغ,                                 // void/null type
    خطأ_نوع,                              // error placeholder
}
```

---

## 3. AST Construction Patterns

### 3.1 Program Construction

```
// Approach: parser creates nodes directly as it parses
متغير البرنامج = برنامج { الجمل: [] }
البرنامج.الجمل.أضف(إعلان_دالة { ... })
```

### 3.2 Span Attachment

Each AST node should carry span information where useful for error reporting. For the self-hosted compiler, spans are attached as an optional field:

```
// Variant 1: Separate span array
هيكل برنامج {
    الجمل: [جملة],
    النطاقات: {عدد: نطاق},  // index → span mapping
}

// Variant 2: Span in each node (simpler for self-hosting)
// Each AST struct includes an optional span:
هيكل إعلان_دالة {
    النطاق: نطاق,
    ...
}
```

**Recommendation:** Variant 2 (span in each node). Simpler to implement and error messages are easier to generate.

---

## 4. AST Construction from Parser

The parser functions in `parser.sha` return these AST types directly. Example:

```
دالة parse_expression(س: &محلل) -> تعبير {
    // NUD handler
    متغير البداية = س.التيار.تطلع()
    متغير اليسار = match البداية {
        مفردة::رقم(ق) => تعبير::عدد_صحيح(ق),
        مفردة::معرف(اسم) => تعبير::معرف(اسم),
        مفردة::قوس_دائري_فتح => parse_grouped(س),
        مفردة::طرح => parse_prefix_op(س, "-"),
        // ...
    }
    س.التيار.تقدم()
    
    // LED loop
    بينما binding_power_يسار(س.التيار.تطلع()) > س.الحد_الأدنى {
        متغير المعامل = س.التيار.تطلع()
        س.التيار.تقدم()
        اليسار = match المعامل {
            مفردة::جمع => parse_binary_right(س, اليسار, "+", 100),
            مفردة::يساوي => parse_assign_right(س, اليسار),
            // ...
        }
    }
    
    رجع اليسار
}
```

---

## 5. AST Traversal

Since the self-hosted compiler does not use a visitor pattern, traversal is done with match expressions:

```
// Example: counting function declarations
دالة count_functions(جمل: [جملة]) -> عدد {
    متغير العدد = 0
    لكل جملة في جمل {
        العدد = العدد + match جملة {
            جملة::إعلان_دالة(_) => 1,
            جملة::جملة_كتلة(ب) => count_functions(ب),
            _ => 0
        }
    }
    رجع العدد
}
```

---

## 6. AST vs Parser Relationship

```
parser.sha
    │
    ▼  constructs AST nodes directly
ast.sha  (types only — no logic)
    │
    ▼  consumed by
semantic.sha  →  ast_to_mir.sha  →  mir.sha  →  mir_to_ir (Rust backend)
```

The AST is the **boundary** between the frontend (parser) and the middle-end (semantic + MIR). Once the parser produces a valid AST, the rest of the pipeline operates on it without needing to know about tokens or parsing state.

---

## 7. Complete File: `ast.sha`

The complete `ast.sha` file will contain all types listed above, in this order:

| Section | Types |
|---------|-------|
| 1 | استورد "compiler/nطاق" (Span import) |
| 2 | Expression types: `تعبير`, `أحادي`, `ثنائي`, `استدعاء`, `فهرس`, `حقل`, `تحويل_نوع`, `مرجع`, `حرفية_هيكل`, `وصول_نوع_معدود`, `إنشاء_نوع_معدود`, `غلاق` |
| 3 | Pattern types: `نمط`, `نمط_نوع_معدود` |
| 4 | Type signature: `نوع_توقيع` |
| 5 | Declaration structs: `إعلان_دالة`, `معامل_دالة`, `معامل_نوع`, `إعلان_متغير`, `إعلان_هيكل`, `حقل_هيكل`, `دالة_هيكل`, `مستقبل_دالة`, `إعلان_نوع_معدود`, `متغير_نوع_معدود`, `إعلان_خارجي`, `إعلان_صفة`, `دالة_صفة`, `إعلان_تطبيق`, `إعلان_صنف` |
| 6 | Control flow structs: `جملة_اذا`, `زوج_شرط_كتلة`, `جملة_بينما`, `جملة_لكل`, `جملة_كرر`, `جملة_اطابق`, `ذراع_مطابقة`, `جملة_اختر`, `حالة_اختيار`, `جملة_جرب` |
| 7 | Statement enum: `جملة` |
| 8 | Program: `برنامج` |
| 9 | Field value: `حقل_قيمة` |
| 10 | Closure param: `معامل_غلاق` |
