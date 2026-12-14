# Shahin Arabic Editing Audit
## P0 — Arabic RTL / Bidirectional Source Editing on Windows

> **تاريخ:** 2026-08-10
> **الحالة:** تحليل أولي — ينتظر اختبارات ميدانية
> **الأولوية:** P0 — يجب معالجتها قبل اعتبار IDE/LSP صالحًا للاستخدام

---

## 1. المشكلة الحالية على Windows

### 1.1 Source Code بطبيعته Mixed-Direction

كود شاهين يحتوي على:

```
Arabic keywords    ← RTL (دالة، متغير، اذا، ارجع)
Arabic identifiers ← RTL (س، العمر، اسم_المستخدم)
ASCII operators    ← Neutral (+, -, *, /, =, ==, !=)
Numbers            ← LTR (10, 3.14, 0xFF)
Brackets           ← Neutral ({, }, (, ), [, ])
English strings    ← LTR ("Hello World")
Arabic strings     ← RTL ("مرحبا بالعالم")
File paths         ← LTR ("src/main.sha")
Comments           ← Mixed (// Arabic + English)
```

### 1.2 Unicode Bidi Algorithm

Windows text engines (DirectWrite in VS Code/Electron) apply the Unicode Bidirectional Algorithm (UBA) to each line:
1. Each character gets a **bidi class** (L, R, AL, EN, AN, etc.)
2. Lines are split into **runs** of same-direction text
3. Runs are **reordered visually** while maintaining logical order in memory

**The source file always stores logical order** — this is correct and must never change.

---

## 2. Root Cause Analysis

### 2.1 Where Does Each Problem Live?

| المشكلة | الطبقة المسؤولة | تفاصيل |
|---------|----------------|--------|
| Cursor jumps unexpectedly | **Editor/Text Engine** | VS Code uses UBA for visual cursor movement |
| Selection feels wrong | **Editor/Text Engine** | Bidi selection is inherently complex |
| Wrong diagnostic underline position | **LSP + Source Spans** | If byte→UTF-16 conversion is wrong |
| Wrong definition location | **LSP + Source Spans** | Same byte→UTF-16 issue |
| Wrong completion replacement | **LSP + Source Spans** | Same byte→UTF-16 issue |
| Text renders right-to-left | **Editor/Text Engine** | VS Code detects paragraph direction per-line |
| Characters parsed incorrectly | **Compiler/Lexer** | UTF-8 byte handling |
| Mixed direction in one line | **Editor/Text Engine** | UBA run reordering |
| Operators appear in wrong position | **Editor/Text Engine** | Neutral characters + strong directional context |

### 2.2 Key Insight

> **الأغلب من مشاكل العرض البصري هي مسؤولية المحرر (VS Code/Monaco).**
> مسؤولية الـ LSP هي فقط إرسال **logical ranges صحيحة**.

---

## 3. Cursor Behavior

### 3.1 Expected Behavior

```
متغير س: عدد = 10
```

- **Arrow Right**: يتحرك في الاتجاه المنطقي (يمين → يسار في Arabic text)
- **Arrow Left**: يتحرك عكس الاتجاه المنطقي
- **Home**: يذهب إلى بداية السطر المنطقية
- **End**: يذهب إلى نهاية السطر المنطقية

### 3.2 Potential Issues

| السيناريو | ما قد يحدث | السبب |
|----------|-----------|-------|
| Cursor at Arabic→Number boundary | قفزة بصرية | UBA direction change |
| Cursor at Arabic→Operator boundary | قفزة بصرية | Neutral char between RTL runs |
| Ctrl+Arrow over Arabic word | قد لا يتعرف على حدود الكلمة | Word boundary algorithm |
| Ctrl+Backspace | قد يحذف حرف واحد بدل كلمة | Same word boundary issue |

### 3.3 Assessment

هذه مشاكل **المحرر** وليست الـ compiler أو LSP. VS Code يتعامل معها عبر إعدادات:
- `editor.unicodeHighlight.ambiguousCharacters`
- `editor.cursorSurroundingLines`

---

## 4. Selection Behavior

### 4.1 Logical vs Visual Selection

عند تحديد نص في سطر يحتوي على Arabic + operators + numbers:

```
متغير س: عدد = 10 + 20
```

- **Logical selection**: bytes 0-N in the source
- **Visual selection**: may show as multiple highlighted regions due to bidi reordering

### 4.2 Assessment

VS Code handles this via its text buffer model. **لا تدخل من LSP مطلوب.**

---

## 5. Mixed RTL/LTR

### 5.1 Scenarios

```
// Scenario A: Arabic keyword + Arabic identifier + operator + number
متغير العمر: عدد = 25

// Scenario B: Arabic + English identifier
متغير userName: نص = "Ali"

// Scenario C: Arabic + English in string
متغير رسالة: نص = "Hello مرحبا 123"

// Scenario D: Function call with mixed args
اطبع("Result: " + نتيجة)
```

### 5.2 Visual Rendering

كل سطر يُعرض حسب خوارزمية UBA. الترتيب البصري قد يختلف عن المنطقي، لكن:
- **Source file** = always logical order ✅
- **Compiler** = reads logical order ✅
- **LSP** = sends logical ranges ✅
- **Editor** = responsible for visual rendering ✅

---

## 6. Brackets and Operators

### 6.1 Issue

```
دالة اختبار(س: عدد) -> عدد {
    ارجع (س + 10)
}
```

Brackets `(`, `)`, `{`, `}` are **neutral** characters in Unicode.
Their visual position depends on the surrounding directional context.

### 6.2 Potential Problems

| المشكلة | التفاصيل |
|---------|----------|
| `(` appears before or after `اختبار` | Depends on paragraph direction |
| `{` appears on wrong side of `->` | Neutral character in bidi context |
| `=` and `:` position may shift | Type annotation display |

### 6.3 Mitigation

VS Code has specific bidi handling for source code. The extension can set:
```json
{
  "editor.language.unicodeBidi": "plaintext",
  "editor.language.colorizedBracketPairs": true
}
```

---

## 7. Diagnostics Ranges

### 7.1 Critical Issue: BytePos → UTF-16

```
متغير س: عدد = "abc"
```

Compiler span for `"abc"`: `BytePos(21)` to `BytePos(26)` (hypothetical)

LSP needs: `{ line: 0, character: X }` where X is in **UTF-16 code units**

Arabic characters:
- `م` = 2 bytes UTF-8, 1 code unit UTF-16
- `ت` = 2 bytes UTF-8, 1 code unit UTF-16
- `غ` = 2 bytes UTF-8, 1 code unit UTF-16
- etc.

**If we send byte offsets as column numbers, the diagnostic underline will appear SHIFTED to the right by ~1 character per Arabic character before it.**

### 7.2 Required Fix

```rust
fn source_span_to_lsp_range(
    span: SourceSpan,
    source: &str,
    source_file: &SourceFile,
) -> lsp_types::Range {
    let start_lc = source_file.line_col(span.start).unwrap();
    let end_lc = source_file.line_col(span.end).unwrap();

    let start_line = &source[line_start_byte..span.start.as_usize()];
    let end_line = &source[line_start_byte..span.end.as_usize()];

    lsp_types::Range {
        start: Position {
            line: start_lc.line - 1,  // 0-based
            character: start_line.encode_utf16().count() as u32,
        },
        end: Position {
            line: end_lc.line - 1,
            character: end_line.encode_utf16().count() as u32,
        },
    }
}
```

### 7.3 Test Cases

```
"س"        → 1 byte UTF-8?  No! → 2 bytes UTF-8, 1 UTF-16 unit
"العمر"    → 10 bytes UTF-8, 5 UTF-16 units
"abc"      → 3 bytes = 3 UTF-16 units (ASCII match)
"Hello"    → 5 bytes = 5 UTF-16 units (ASCII match)
"مرحبا123" → 8+3 = 11 bytes UTF-8, 5+3 = 8 UTF-16 units
```

---

## 8. Completion

### 8.1 Completion Inside Arabic Identifiers

```
متغير ال|  ← cursor here, user types more Arabic
```

LSP `textDocument/completion` sends:
- `position: { line, character }` — in UTF-16 units
- Server must convert to byte offset to find AST context

### 8.2 Completion After Dot

```
كائن.|  ← cursor after dot
```

The dot `.` is a neutral character. LSP must correctly identify:
1. The expression before the dot (`كائن`)
2. The type of that expression
3. Available fields/methods

### 8.3 Replacement Range

When completing `ال` → `العمر`, the replacement range must be:
- Start: position of `ا` (first char of prefix)
- End: current cursor position
- Both in **UTF-16 code units**

---

## 9. Rename

### 9.1 Rename Arabic Identifiers

```
متغير قيمة: عدد = 10
اطبع_عدد(قيمة)

// Rename: قيمة → مجموع
```

LSP `textDocument/rename`:
1. Find all occurrences of `قيمة` — logical string search ✅
2. Send replacement `TextEdit`s with correct ranges — **must be UTF-16** ⚠️
3. Apply edits — editor handles visual reordering ✅

### 9.2 Risk

If ranges are in byte offsets instead of UTF-16:
- First occurrence `قيمة` at correct position ✅
- Second occurrence `قيمة` shifted by accumulated Arabic chars before it ❌

---

## 10. Proposed Solutions

### 10.1 LSP Layer: UTF-16 Column Adapter (P0)

```rust
pub struct Utf16Converter<'a> {
    source: &'a str,
    line_byte_starts: &'a [BytePos],
}

impl<'a> Utf16Converter<'a> {
    /// BytePos → LSP Position (UTF-16 columns)
    pub fn to_lsp_position(&self, pos: BytePos) -> lsp_types::Position { ... }

    /// LSP Position → BytePos (for incoming requests)
    pub fn from_lsp_position(&self, pos: lsp_types::Position) -> BytePos { ... }
}
```

### 10.2 Editor Configuration (P1)

VS Code extension should set:
```json
{
  "editor.unicodeBidi": "off",
  "[shahin]": {
    "editor.renderWhitespace": "all"
  }
}
```

Do **NOT** set `direction: rtl` for the entire file.

### 10.3 Syntax Highlighting (P1)

TextMate grammar must use **logical token positions**, not visual.
This is the default behavior — no special handling needed as long as token ranges are correct.

### 10.4 Test Matrix (P0)

Create comprehensive Arabic editing test fixtures — see Section 11.

---

## 11. Required Test Fixtures

### Directory: `tests/fixtures/arabic_editor/`

| الملف | المحتوى | يختبر |
|-------|---------|-------|
| `arabic_identifiers.sha` | Arabic variable/function names | Basic Arabic parsing |
| `arabic_numbers.sha` | Arabic + number combinations | Bidi at Arabic↔digit boundary |
| `arabic_operators.sha` | Arabic + operators | Neutral char positioning |
| `arabic_brackets.sha` | Arabic + brackets/parens | Bracket matching in bidi |
| `arabic_strings.sha` | Arabic string literals | String boundary detection |
| `arabic_comments.sha` | Arabic + English comments | Comment parsing with mixed text |
| `arabic_english_mixed.sha` | Mixed Arabic/English identifiers | Full bidi complexity |
| `arabic_diagnostics.sha` | Code with intentional errors | Diagnostic range accuracy |
| `arabic_symbols.sha` | Functions, structs, enums | Symbol extraction accuracy |
| `arabic_completion.sha` | Partial identifiers for completion | Completion prefix matching |
| `arabic_rename.sha` | Identifiers used in multiple places | Rename range accuracy |

### Test Categories

For each fixture, test:

1. **Lexer**: All tokens have correct byte offsets
2. **Parser**: AST nodes have correct spans
3. **Diagnostics**: Error underlines appear under correct text
4. **Symbols**: Function/struct/variable names extracted correctly
5. **Definition**: Go-to-definition lands on correct line/column
6. **Completion**: Replacement range is correct
7. **Formatting**: Formatter doesn't corrupt Arabic text

---

## 12. Responsibility Matrix

```
┌────────────────────────────┬──────────────┐
│ Problem                    │ Owner        │
├────────────────────────────┼──────────────┤
│ Cursor movement            │ Editor       │
│ Selection display          │ Editor       │
│ Bidi visual reordering     │ Editor       │
│ Keyboard navigation        │ Editor       │
│ Font rendering             │ Editor       │
│ Wrong source range (span)  │ LSP/Compiler │
│ Wrong diagnostic underline │ LSP          │
│ Wrong definition location  │ LSP          │
│ Wrong completion range     │ LSP          │
│ Wrong rename edit          │ LSP          │
│ Incorrect character parse  │ Compiler     │
│ Broken Arabic token        │ Lexer        │
│ Corrupted source file      │ Filesystem   │
└────────────────────────────┴──────────────┘
```

---

## 13. Definition of Done

| Criterion | Required |
|-----------|----------|
| Arabic identifiers lex correctly | ✅ |
| Arabic keywords lex correctly | ✅ |
| Arabic strings lex correctly | ✅ |
| Arabic comments lex correctly | ✅ |
| Arabic + numbers: correct spans | ✅ |
| Arabic + operators: correct spans | ✅ |
| Arabic + brackets: correct spans | ✅ |
| Arabic + English: correct spans | ✅ |
| Diagnostic ranges: UTF-16 correct | ✅ |
| Definition ranges: UTF-16 correct | ✅ |
| Completion ranges: UTF-16 correct | ✅ |
| Rename: UTF-16 correct | ✅ |
| Test fixtures exist and pass | ✅ |
| Windows testing done | ✅ |

> [!CAUTION]
> لا تنتقل إلى "IDE جميل" قبل أن يثبت أن:
> **كتابة كود شاهين بالعربية مريحة، مستقرة، ولا تجعل المؤشر أو التحديد أو الـ diagnostics يتصرفون بشكل غريب.**
