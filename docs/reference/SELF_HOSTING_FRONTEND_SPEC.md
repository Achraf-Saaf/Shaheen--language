# Shahin Self-Hosting Compiler Frontend — Architectural Specification

## 1. Overview

The self-hosted compiler frontend is a complete reimplementation of the Shahin compiler's frontend written **in Shahin itself**. It replaces the existing Rust-based frontend (`src/lexer.rs`, `src/parser.rs`, `src/ast.rs`, `src/token.rs`, `src/semantic.rs`, `src/ast_to_mir.rs`) with equivalent `.sha` files.

The backend (MIR → LLVM IR → `llc.exe` → `gcc.exe`) remains unchanged and is reused as an external library.

## 2. Module Architecture & File Order

Each file must be implemented in strict dependency order. A file may only depend on files listed above it. The compiler's `استورد` mechanism (`import "compiler/token"`) handles cross-file references.

| # | File | Dependencies | Responsibility |
|---|------|-------------|----------------|
| 1 | `token.sha` | (none) | Defines the `مفردة` (Token) ADT — all token kinds for the Shahin language |
| 2 | `span.sha` | (none) | Defines `نطاق` (Span) — source location tracking (start/end line+column) |
| 3 | `diagnostic.sha` | `span.sha` | Defines `تشخيص` (Diagnostic) — error/warning structs with severity, message, span |
| 4 | `lexer_state.sha` | (none) | Defines `حالة_محلل` (LexerState) — position tracking: `input`, `pos`, `line`, `col` |
| 5 | `token_stream.sha` | `token.sha`, `span.sha` | Defines `تيار_مفردات` (TokenStream) — a peekable, indexed token buffer built from lexer output |
| 6 | `lexer.sha` | `token.sha`, `lexer_state.sha`, `span.sha` | Lexer: source text → sequence of tokens with spans |
| 7 | `parser.sha` | `token.sha`, `token_stream.sha`, `span.sha`, `diagnostic.sha` | Parser: token stream → AST (Pratt/recursive-descent hybrid) |

## 3. Compilation Lifecycle (Frontend Only)

```
Source Text (.sha)
     │
     ▼
┌─────────────────┐
│    Lexer         │  lexer.sha  (text → Vec<(Token, Span)>)
│    محلل_مفردات   │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│  TokenStream     │  token_stream.sha  (wraps Vec, provides peek/consume/backtrack)
│  تيار_مفردات     │
└────────┬────────┘
         │
         ▼
┌─────────────────┐
│    Parser        │  parser.sha  (token stream → AST)
│    محلل_نحوي     │
└────────┬────────┘
         │
         ▼
┌─────────────────────┐
│   Semantic Analyzer │  (future: semantic.sha)
│   محلل_دلالي        │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│   AST → MIR Lowering│  (future: ast_to_mir.sha)
│   تحويل_إلى_MIR     │
└──────────┬──────────┘
           │
           ▼
     [MIR Functions]  ──→  Rust backend (mir_to_ir → llc → gcc → .exe)
```

The scope of *this* frontend project ends at the AST. Semantic analysis and MIR lowering are Phase 2.

## 4. Key Data Structures

### 4.1 Token (`مفردة`)

Defined in `token.sha`. An ADT (Shahin `نوع`) with variants for every keyword, symbol, and literal. Based on the canonical Rust `Token` enum in `src/token.rs` but with Arabic variant names. Key variants:

- **Literals**: `معرف(اسم: نص)`, `رقم(قيمة: عدد)`, `نص(قيمة: نص)`
- **Keywords** (prefix `مفردة_`): `مفردة_دالة`, `مفردة_متغير`, `مفردة_ارجع`, `مفردة_اذا`, `مفردة_بينما`, etc.
- **Types**: `نوع_عدد`, `نوع_نص`, `نوع_منطقي`, `نوع_فراغ`
- **Symbols**: `جمع`, `طرح`, `ضرب`, `قسمة`, `يساوي`, `يساوي_يساوي`, `سهم`, `سهم_سمين`, etc.
- **Braces**: `قوس_فتح`, `قوس_غلق`, `قوس_دائري_فتح`, `قوس_دائري_غلق`, `قوس_مربع_فتح`, `قوس_مربع_غلق`
- **EOF**: `نهاية`
- **Error**: `غير_قانوني(حرف: حرف)`

### 4.2 Span (`نطاق`)

Tracks source location for error reporting:
```
هيكل نطاق {
    سطر_البداية: عدد,
    عمود_البداية: عدد,
    سطر_النهاية: عدد,
    عمود_النهاية: عدد,
}
```

### 4.3 LexerState (`حالة_محلل`)

Pure functional state passed through lexer functions:
```
هيكل حالة_محلل {
    المدخل: نص,    // full source text
    الموقع: عدد,   // current byte position
    السطر: عدد,    // current line (1-based)
    العمود: عدد,   // current column (1-based)
}
```

### 4.4 TokenStream (`تيار_مفردات`)

Wraps an array of tokens for parser consumption:
```
هيكل تيار_مفردات {
    المفردات: [مفردة],  // array of tokens
    النطاقات: [نطاق],  // parallel array of spans
    الموقع: عدد,        // current read position
}
```
Key methods: `التالي` (consume), `تطلع` (peek), `تطلع_خلف` (peek nth ahead), `تراجع` (backtrack snapshot), `هل_انتهى` (is at EOF).

### 4.5 Diagnostic (`تشخيص`)

For error/warning reporting:
```
هيكل تشخيص {
    المستوى: مستوى_تشخيص,  // خطأ, تحذير, ملاحظة
    الرسالة: نص,
    النطاق: نطاق,
}
نوع مستوى_تشخيص { خطأ, تحذير, ملاحظة }
```

### 4.6 AST (defined inline in `parser.sha`)

The parser builds AST nodes inline without a dedicated `ast.sha` (at least initially). Key node types:

- **Program**: `برنامج { جمل: [جملة] }`
- **Statements** (`جملة`): `جملة_تعبير`, `جملة_متغير`, `جملة_ارجاع`, `جملة_اذا`, `جملة_بينما`, `جملة_لكل`, `جملة_اطبع`, `جملة_كتلة`
- **Expressions** (`تعبير`): `تعبير_حرفي_عدد`, `تعبير_حرفي_نص`, `تعبير_منطقي`, `تعبير_معرف`, `تعبير_ثنائي`, `تعبير_أحادي`, `تعبير_دالة`, `تعبير_استدعاء`, `تعبير_هيكل`, `تعبير_حقل`
- **Function Declaration**: `إعلان_دالة { الاسم, المعاملات, نوع_الارجاع, الجسم }`
- **Parameter**: `معامل { الاسم, النوع }`

## 5. Lexer Design

### 5.1 API

```
عام دالة مفردة_التالية(س: حالة_محلل) -> نتيجة_تحليل
// Returns: نتيجة_تحليل { المفردة: مفردة, الحالة: حالة_محلل }

عام دالة تحليل_النص(مدخل: نص) -> نتيجة_تحليل_كامل
// Returns all tokens + diagnostics in one pass
```

### 5.2 Character Classification

- `هل_فراغ(ح: حرف) -> منطقي`: space(32), tab(9), newline(10), CR(13), BOM(0xFEFF)
- `هل_رقم(ح: حرف) -> منطقي`: ASCII 0-9 OR Arabic-Indic ٠-٩ (1632-1641)
- `هل_بداية_معرف(ح: حرف) -> منطقي`: Latin letters, Arabic letters (1569-1610, 1649-1740), underscore
- `هل_حرف_معرف(ح: حرف) -> منطقي`: `هل_بداية_معرف` + digits + diacritics (1611-1618, 1648)
- `طبيع(ح: حرف) -> حرف`: normalize Alef variants → ا, Teh Marbuta → ه, Alif Maqsura → ي

### 5.3 Tokenization Rules

1. **Identifiers/Keywords**: Read while `هل_حرف_معرف`, normalize each char, then match against keyword table. If no keyword match, return `مفردة::معرف(name)`.
2. **Numbers**: Read while `هل_رقم` (mixing ASCII and Arabic-Indic allowed); compute value.
3. **Strings**: Read between `"` marks, handle escape sequences (`\n`, `\t`, `\r`, `\"`, `\\`).
4. **Comments**: `//` → skip to newline; `/* */` → skip to `*/`.
5. **Multi-char operators**: `==`, `!=`, `>=`, `<=`, `->`, `=>`, `::`, `<<`, `>>`.
6. **Single-char symbols**: `{`, `}`, `(`, `)`, `[`, `]`, `,`, `;`, `.`, `:`, `+`, `-`, `*`, `/`, `%`, `=`, `!`, `>`, `<`, `&`, `|`, `^`, `~`, `?`.
7. **Invalid**: Any unrecognized character → `غير_قانوني`.

### 5.4 Error Recovery

The lexer never panics. Unrecognized characters produce `غير_قانوني` tokens and continue. Unterminated strings produce a diagnostic and return the partial content.

## 6. Parser Design

### 6.1 Approach

Pratt parsing (precedence climbing) for expressions, recursive descent for statements. This matches the existing Rust parser's design.

### 6.2 Precedence Levels (lowest to highest)

| Level | Name | Operators | Associativity |
|-------|------|-----------|---------------|
| 1 | `أدنى` (Lowest) | Statement boundary | — |
| 2 | `يساوي` (Assign) | `=` | Right |
| 3 | `او` (Or) | `أو` | Left |
| 4 | `و` (And) | `و` | Left |
| 5 | `يساوي_يساوي` (Equals) | `==`, `!=` | Left |
| 6 | `مقارنة` (Compare) | `<`, `>`, `<=`, `>=` | Left |
| 7 | `جمع` (Sum) | `+`, `-` | Left |
| 8 | `ضرب` (Product) | `*`, `/`, `%` | Left |
| 9 | `أحادي` (Prefix) | `-`, `!`, `ليس`, `&`, `*` | — |
| 10 | `استدعاء` (Call) | `()`, `[]`, `.`, `::` | Left |

### 6.3 Statement Parsing

```
parse_program() → برنامج
    while not EOF:
        if token == استورد:
            parse_import()
        elif token == خارجي:
            parse_extern()
        elif token == عام:
            parse_public()
        elif token == دالة:
            parse_function_decl()
        elif token == هيكل:
            parse_struct_decl()
        elif token == نوع:
            parse_enum_decl()
        elif ... (other declarations)
        else:
            parse_statement()

parse_statement() → جملة
    switch token:
        كرر  → parse_repeat()
        لكل  → parse_for_in()
        لِ   → parse_c_for()
        بينما → parse_while()
        اذا  → parse_if()
        ارجع → parse_return()
        اطبع → parse_print()
        اكسر → parse_break()
        اكمل → parse_continue()
        طابق → parse_match()
        اختر → parse_switch()
        جرب  → parse_try()
        متغير → parse_var_decl()
        ثابت  → parse_const_decl()
        قوس_فتح → parse_block()
        *    → parse_expression_statement()
```

### 6.4 Expression Parsing (Pratt)

```
parse_expression(precedence) → تعبير
    prefix = get_prefix_fn(current_token)
    left = prefix()
    
    while precedence < get_precedence(peek_token):
        infix = get_infix_fn(peek_token)
        if infix is null: break
        advance()
        left = infix(left)

Prefix functions:
    معرف      → parse_identifier()
    رقم       → parse_number_literal()
    نص        → parse_string_literal()
    صحيح/كاذب → parse_bool_literal()
    فارغ      → parse_null_literal()
    قوس_دائري_فتح → parse_grouped_expr()
    قوس_فتح   → parse_block_expr()
    طرح       → parse_prefix_op("-")
    علامة_تعجب → parse_prefix_op("!")
    ليس       → parse_prefix_op("!")
    ضرب       → parse_deref("*")
    علامة_و   → parse_ref("&")
    مرجع_متحرك → parse_ref_mut("&mut")
    سهم       → parse_return_type()

Infix functions:
    يساوي     → parse_assignment(left)
    يساوي_يساوي, لا_يساوي → parse_binary(left)
    اكبر, اصغر, ... → parse_binary(left)
    جمع, طرح  → parse_binary(left)
    ضرب, قسمة, باقي → parse_binary(left)
    قوس_دائري_فتح → parse_call(left)
    قوس_مربع_فتح → parse_index(left)
    نقطة      → parse_field_access(left)
    نقطتان_مزدوجتان → parse_enum_variant(left)
    و, أو     → parse_binary(left)
    ك         → parse_type_cast(left)
    سهم_سمين  → (reserved for match arms)
```

### 6.5 Error Recovery

- On parse error, the parser skips to the next statement boundary (`;`, `}`, or newline in appropriate contexts)
- Errors are collected as `تشخيص` objects; parsing continues
- Missing `{` after `دالة`/`اذا`/`بينما` produces a diagnostic but continues at next `{` or newline
- Missing `(` in function call produces a diagnostic; parser tries to recover at `)` or `;`

## 7. Keyword Normalization

The lexer normalizes Arabic letters before keyword matching to handle variant forms:

| Variant | Normalized | Examples |
|---------|-----------|----------|
| أ إ آ | ا | `الى`, `الى` both match `الى` |
| ة | ه | (used in identifiers) |
| ى | ي | (used in identifiers) |

Keywords may have multiple spellings (e.g. `دالة`/`وظيفة`, `ارجع`/`رجع`). The keyword table maps each spelling to the same token variant.

## 8. External (خارجي) Declarations

The self-hosted compiler declares extern functions for runtime support. These are used similarly to Rust's `extern "C"`:

```
خارجي دالة اطبع_رقم(قيمة: عدد)
خارجي دالة اطبع_نص(قيمة: نص)
خارجي دالة اطبع_خط_جديد()
خارجي دالة طول_نص(ن: نص) -> عدد
خارجي دالة حرف_في_موضع(ن: نص, م: عدد) -> حرف
خارجي دالة مقارنة_نصوص(أ: نص, ب: نص) -> منطقي
خارجي دالة ربط_نصوص(أ: نص, ب: نص) -> نص
خارجي دالة نص_فرعي(ن: نص, بداية: عدد, نهاية: عدد) -> نص
خارجي دالة حرف_إلى_نص(ح: حرف) -> نص
خارجي دالة نص_فارغ(ن: نص) -> منطقي
خارجي دالة مصفوفة_جديدة(سعة: عدد) -> مصفوفة
خارجي دالة مصفوفة_أضف(م: مصفوفة, قيمة: عدد) -> مصفوفة
خارجي دالة مصفوفة_احصل(م: مصفوفة, مؤشر: عدد) -> عدد
خارجي دالة مصفوفة_طول(م: مصفوفة) -> عدد
خارجي دالة مصفوفة_تعيين(م: مصفوفة, مؤشر: عدد, قيمة: عدد) -> مصفوفة
```

These map to the Rust stdlib runtime in `src/stdlib_runtime.rs`.

## 9. Import (`استورد`) Mechanism

```
استورد "compiler/token"
استورد "compiler/lexer_state"
```

The `استورد` directive works at the **tokenizer/preprocessor** level, not at the semantic level. It:
1. Reads the target `.sha` file
2. Inserts its contents inline at the import point
3. Resolves relative paths based on the project root

Implementation: the `combined_self_host.sha` or `combined.sha` file is generated by concatenating files in dependency order. The Rust `stdlib_loader` currently handles this; the self-hosted compiler will need an equivalent mechanism.

## 10. Future Phases

| Phase | Files | Description |
|-------|-------|-------------|
| 0 | `token.sha`, `span.sha`, `diagnostic.sha`, `lexer_state.sha`, `token_stream.sha`, `lexer.sha`, `parser.sha` | Lexer + Parser frontend |
| 1 | `semantic.sha` | Symbol table, scope resolution, type checking |
| 2 | `ast_to_mir.sha` | AST → MIR lowering |
| 3 | `mir.sha`, `mir_optimize.sha` | MIR definition and optimization passes |
| 4 | Self-hosted main driver | Replace `main.rs` with `الرئيسية().sha` |

## 11. Testing Strategy

Each file module is tested independently by the Rust-hosted compiler before being used:
1. Write the `.sha` file in `compiler/`
2. Append it to `combined_self_host.sha`
3. Run `test_compiler_self_host_pipeline` or `cargo test -- test_compiler_self_host_pipeline`
4. The test runs full lex → parse → semantic → MIR pipeline using the Rust compiler as host

## 12. Naming Conventions

- **Files**: lowercase with underscores: `lexer_state.sha`, `token_stream.sha`
- **Types**: Arabic descriptive names: `مفردة`, `نطاق`, `تشخيص`, `حالة_محلل`, `تيار_مفردات`, `برنامج`
- **Functions**: Arabic verb phrases: `المفردة_التالية`, `تحليل_النص`, `حالة_جديدة`, `تقدم`, `تطلع`
- **Struct fields**: Arabic nouns: `المدخل`, `الموقع`, `السطر`, `العمود`
- **Enum variants**: Prefix `مفردة_` for keywords, standard names for others
- **Imports**: Use `استورد` with relative path from project root
