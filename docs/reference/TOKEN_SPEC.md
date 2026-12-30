# Token Specification — Shahin Programming Language

## 1. Token Categories

Tokens are divided into 7 categories:
1. **Literals** — carry runtime values: identifiers, numbers, strings, booleans
2. **Keywords** — reserved words with fixed meaning
3. **Type Keywords** — built-in type names
4. **Operators** — arithmetic, comparison, logical, bitwise
5. **Delimiters** — braces, parens, brackets, commas, semicolons
6. **Arrows** — `->`, `=>`, `::`
7. **Special** — EOF, Illegal

---

## 2. Literal Tokens

### 2.1 Identifier (`معرف`)

| Property | Value |
|----------|-------|
| **ADT definition** | `معرف(اسم: نص)` |
| **Data** | Normalized text of the identifier |
| **Regex** | `[A-Za-z_\u{0621}-\u{064A}\u{0671}-\u{06D3}\u{0750}-\u{077F}][A-Za-z0-9_\u{0621}-\u{064A}\u{0671}-\u{06D3}\u{0750}-\u{077F}\u{0660}-\u{0669}\u{064B}-\u{065F}]*` |
| **Start chars** | Latin letters (A-Z, a-z), Arabic letters (ء-ي \u{0621}-\u{064A}, extended \u{0671}-\u{06D3}, \u{0750}-\u{077F}), underscore `_`, kashida `ـ` |
| **Continuation** | All start chars + ASCII digits (0-9) + Arabic-Indic digits (٠-٩ \u{0660}-\u{0669}) + Arabic diacritics (\u{064B}-\u{065F}) |
| **Normalization** | أ/إ/آ → ا, ة → ه, ى → ي |
| **Diacritics** | Stripped during reading (not stored in normalized form) |
| **Priority** | Checked after reading: if matches keyword → emit keyword; else → emit Identifier |
| **Examples** | `س`, `_count`, `دالة_جمع`, `متحرك`, `نتيجة`, `hello` |

### 2.2 Integer Number (`رقم`)

| Property | Value |
|----------|-------|
| **ADT definition** | `رقم(قيمة: عدد)` |
| **Data** | 64-bit signed integer value |
| **Regex** | `[0-9\u{0660}-\u{0669}]+` |
| **Allowed** | ASCII digits (0-9) + Arabic-Indic digits (٠-١٢٣٤٥٦٧٨٩) |
| **Mixing** | Digits of different sets can be mixed: `١2٣` → 123 |
| **Leading zeros** | Allowed: `00123` → 123 |
| **No sign** | The `-` prefix is parsed as a separate operator token |
| **Conversion** | Arabic-Indic digits: subtract \u{0660} (1632) from codepoint to get value |
| **No separator** | Underscores `_` are NOT allowed inside numbers |
| **Examples** | `42`, `١٠٠`, `0`, `١2٣`, `9999999999999` |
| **Range check** | The downstream compiler must handle overflow; the lexer passes raw i64 |

### 2.3 Float Number (`رقم_عائم`)

| Property | Value |
|----------|-------|
| **ADT definition** | `رقم_عائم(قيمة: عائم)` |
| **Data** | 64-bit floating point value (f64 equivalent) |
| **Regex** | `[0-9\u{0660}-\u{0669}]+\.[0-9\u{0660}-\u{0669}]+` |
| **Required** | Must have at least one digit on each side of `.` |
| **No trailing dot** | `42.` is NOT a float; it produces Integer `42` + Dot `.` |
| **No leading dot** | `.5` is NOT a float; it produces Dot `.` + Integer `5` |
| **Mixing** | Arabic-Indic digits allowed: `٣.١٤` → 3.14 |
| **Precedence** | Must be checked before integer; if `.` is found mid-number → float |
| **Examples** | `3.14`, `٠.٥`, `100.0` |

### 2.4 String Literal (`نص`)

| Property | Value |
|----------|-------|
| **ADT definition** | `نص(قيمة: نص)` |
| **Data** | Content string with escape sequences resolved |
| **Delimiter** | `"` (U+0022) on both ends |
| **Escape sequences** | `\n` → newline, `\t` → tab, `\r` → CR, `\"` → `"`, `\\` → `\` |
| **Unicode escapes** | `\u{HEXDIGITS}` → Unicode codepoint (hex digits, 1-6) |
| **Multi-line** | Raw newlines inside string are NOT allowed (use `\n`) |
| **Unterminated** | If EOF or newline reached before closing `"`, emit partial content as data + error diagnostic |
| **Examples** | `"مرحبا"`, `"خط\nجديد"`, `"\\u{1F600}"` → `😀` |

---

## 3. Keyword Tokens

All keywords are **reserved**. After reading an identifier, the lexer normalizes it and checks against the keyword table. A match produces the keyword token; no match produces `معرف`.

### 3.1 Function & Variable Declarations

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Function` | `مفردة_دالة` | دالة, وظيفة, عمل, وظيفه, وظايف, داله, وظيه | 1 |
| `Var` | `مفردة_متغير` | متغير | 1 |
| `Const` | `مفردة_ثابت` | ثابت | 1 |
| `Extern` | `مفردة_خارجي` | خارجي | 1 |
| `Public` | `مفردة_عام` | عام | 1 |
| `Import` | `مفردة_استورد` | استورد | 1 |

### 3.2 Print & Input

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Print` | `مفردة_اطبع` | اطبع | 1 |
| `Input` | `مفردة_ادخل` | ادخل | 1 |

### 3.3 Control Flow

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `If` | `مفردة_اذا` | اذا, إذا | 1 |
| `Else` | `مفردة_غير` | غير, والا, وإلا | 2 |
| `ElseIf` | `مفردة_غير_اذا` | غير_اذا, غير_إذا | 1 |
| `IfLet` | `مفردة_اذا_دع` | اذا_دع, إذا_دع | 1 |
| `WhileLet` | `مفردة_بينما_دع` | بينما_دع | 1 |

### 3.4 Loops

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `While` | `مفردة_بينما` | بينما, طالما | 1 |
| `Repeat` | `مفردة_كرر` | كرر | 1 |
| `For` | `مفردة_لكل` | لكل, لِ | 1 |
| `From` | `مفردة_من` | من | 1 |
| `To` | `مفردة_الى` | الى, إلى, الي, إلي, الی | 1 |

### 3.5 Jump

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Return` | `مفردة_ارجع` | ارجع, رجع, أعد, اعد | 1 |
| `Break` | `مفردة_اكسر` | اكسر | 1 |
| `Continue` | `مفردة_اكمل` | أكمل, اكمل | 1 |

### 3.6 Types & Structures

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Struct` | `مفردة_هيكل` | هيكل, هيكلة, هيكله, هياكل | 1 |
| `Enum` | `مفردة_نوع` | نوع | 1 |
| `Match` | `مفردة_طابق` | طابق, مطابقه | 1 |
| `Switch` | `مفردة_اختر` | اختر, حسب, switch | 1 |
| `Case` | `مفردة_حالة` | حالة, حاله, case | 2 |
| `Default` | `مفردة_افتراضي` | افتراضي, default | 2 |
| `Impl` | `مفردة_تنفيذ` | تنفيذ, implements | 1 |
| `ImplTrait` | `مفردة_تطبيق` | تطبيق | 1 |
| `Trait` | `مفردة_صفة` | صفة, صفه, واجهة, واجهه | 1 |
| `TypeAlias` | `مفردة_صنف` | صنف | 1 |

### 3.7 Boolean & Null

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `True` | `مفردة_صحيح` | صحيح, صح, نعم | 1 |
| `False` | `مفردة_كاذب` | خطأ, خطا, كاذب, لا | 2 |
| `Null` | `مفردة_فارغ` | فارغ | 1 |
| `Some` | `مفردة_بعض` | بعض, some | 1 |
| `None` | `مفردة_لا_شئ` | لا_شئ, none | 1 |

### 3.8 Logical Operators

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `And` | `مفردة_و` | و | 1 |
| `Or` | `مفردة_او` | أو, او | 1 |
| `Not` | `مفردة_ليس` | ليس | 1 |

### 3.9 Error Handling

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Try` | `مفردة_جرب` | جرب | 1 |
| `Catch` | `مفردة_التقط` | التقط | 1 |
| `Throw` | `مفردة_رم` | رم, رمّ | 1 |

### 3.10 Type Coercion

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `As` | `مفردة_ك` | ك, كـ, as | 1 |
| `AsUnsafe` | `مفردة_ك_غير_امن` | كـ_غير_آمن | 1 |

### 3.11 Concurrency

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Async` | `مفردة_تزامني` | تزامني, تزامن | 1 |
| `Await` | `مفردة_انتظر` | انتظر | 1 |

### 3.12 Closures

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Closure` | `مفردة_غلاق` | غلاق, closure, fn | 1 |
| `Move` | `مفردة_نقل` | نقل, move | 1 |
| `Let` | `مفردة_دع` | دع, لنفترض | 1 |

### 3.13 Macros

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Macro` | `مفردة_ماكرو` | ماكرو | 1 |
| `MacroRule` | `مفردة_قاعدة` | قاعدة | 1 |

### 3.14 Unsafe

| Token (Rust) | Token (Arabic) | Shahin Spellings | Priority |
|-------------|----------------|------------------|----------|
| `Unsafe` | `مفردة_غير_امن` | غير_امن, مباشر | 1 |

---

## 4. Type Keyword Tokens

These are treated syntactically as identifiers in expression context but as type references in type context.

| Token Value | Spellings | Mapping |
|------------|-----------|---------|
| `عدد` | عدد, عدد_صحيح, رقم | Integer type |
| `نص` | نص | String type |
| `منطقي` | منطقي | Boolean type |
| `فراغ` | فراغ | Void/unit type |
| `عائم` | عائم | Float type |
| `فارغ` | فارغ_نوع | Null type |
| `حرف` | حرف | Character type |
| `بايت` | بايت | Byte type |
| `نتيجة` | نتيجة | Result type (generic) |

---

## 5. Operator & Symbol Tokens

### 5.1 Single-Character Symbols

| Char | Token (Arabic) | Code Point | Notes |
|------|----------------|-----------|-------|
| `{` | `قوس_فتح` | U+007B | Block start, struct literal |
| `}` | `قوس_غلق` | U+007D | Block end |
| `(` | `قوس_دائري_فتح` | U+0028 | Grouping, call, parameters |
| `)` | `قوس_دائري_غلق` | U+0029 | Close paren |
| `[` | `قوس_مربع_فتح` | U+005B | Array literal, indexing |
| `]` | `قوس_مربع_غلق` | U+005D | Close bracket |
| `=` | `يساوي` | U+003D | Assignment (NOT comparison) |
| `,` | `فاصلة` | U+002C | Separator |
| `;` | `فاصلة_منقوطة` | U+003B | Statement terminator (optional) |
| `:` | `نقطتان` | U+003A | Type annotation, slice |
| `.` | `نقطة` | U+002E | Field access, method call |
| `+` | `جمع` | U+002B | Addition |
| `-` | `طرح` | U+002D | Subtraction, negation |
| `*` | `ضرب` | U+002A | Multiplication, dereference |
| `/` | `قسمة` | U+002F | Division (also starts comments) |
| `%` | `باقي` | U+0025 | Modulo |
| `&` | `علامة_و` | U+0026 | Bitwise AND (NOT reference — see MutRef) |
| `\|` | `خط_عامودي` | U+007C | Bitwise OR, closure params |
| `^` | `اكسه` | U+005E | Bitwise XOR |
| `~` | `تيلدا` | U+007E | Bitwise NOT |
| `<` | `اصغر` | U+003C | Less than (also generic <) |
| `>` | `اكبر` | U+003E | Greater than (also generic >) |
| `!` | `علامة_تعجب` | U+0021 | Logical NOT |
| `?` | `علامة_استفهام` | U+003F | Error propagation |

### 5.2 Multi-Character Symbols

| Pattern | Token (Arabic) | Lexer Priority | Notes |
|---------|----------------|----------------|-------|
| `==` | `يساوي_يساوي` | 1 (before `=`) | Equality comparison |
| `!=` | `لا_يساوي` | 1 (before `!`) | Not equal |
| `>=` | `اكبر_او_يساوي` | 1 (before `>`) | Greater or equal |
| `<=` | `اصغر_او_يساوي` | 1 (before `<`) | Less or equal |
| `<<` | `ازاحة_يسار` | 1 (before `<`) | Left shift |
| `>>` | `ازاحة_يمين` | 1 (before `>`) | Right shift |
| `->` | `سهم` | 1 (before `-`) | Return type |
| `=>` | `سهم_سمين` | 1 (before `=`) | Match arm, closure |
| `::` | `نقطتان_مزدوجتان` | 1 (before `:`) | Enum variant, path |
| `&mut` | `مرجع_متحرك` | 1 (before `&`) | Mutable reference |
| `//` | (comment) | checked at `/` | Single-line comment — skip |
| `/*` | (comment) | checked at `/` | Block comment — skip |

### 5.3 Lexer Multi-Char Priority Rules

The lexer must check multi-character sequences BEFORE single characters:

1. If current char is `/`, peek next: if `/` → single-line comment; if `*` → block comment; else → `/` operator
2. If current char is `&`, peek next: if `m` → check for `&mut`; else → `&` operator
3. For all other operators: check 2-char sequence first, fall back to 1-char

---

## 6. Special Tokens

| Token (Arabic) | Definition | Notes |
|----------------|------------|-------|
| `نهاية` | `نهاية` | EOF — no more tokens |
| `غير_قانوني(حرف: حرف)` | `غير_قانوني(حرف)` | Unrecognized character; lexer continues |

---

## 7. Keyword Lookup Algorithm

```
function classify_word(raw_text) -> Token:
    normalized = normalize(raw_text)
    if normalized in keyword_table:
        return keyword_table[normalized]
    else:
        return Identifier(normalized)
```

**Normalization steps:**
1. أ/إ/آ → ا (U+0623/U+0625/U+0622 → U+0627)
2. ة → ه (U+0629 → U+0647)
3. ى → ي (U+0649 → U+064A)
4. All other characters unchanged

**Keyword conflict resolution:**
- Single-letter keywords `و` (and), `كـ` (as) are checked first
- Before single-letter check, verify the next character is NOT an identifier continuation character
- This prevents `و` inside `وظيفة` from matching the keyword `و`

---

## 8. Lexer Token Output Order

For a given input, the lexer produces tokens in this order by trying each case:

1. Skip whitespace, newlines, comments, diacritics
2. If EOF → `نهاية`
3. If identifier-start char → read identifier, classify as keyword or `معرف`
4. If digit (ASCII or Arabic-Indic) → read number (if `.` found → float, else integer)
5. If `"` → read string literal
6. If multi-char symbol (see 5.2) → emit that token
7. If single-char symbol (see 5.1) → emit that token
8. Otherwise → `غير_قانوني`
