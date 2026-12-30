# Lexer FSM — Shahin Programming Language

## 1. Finite State Machine Overview

The lexer is a **deterministic finite automaton (DFA)** with 14 states. It reads one character at a time and transitions between states based on character classification. When a token is complete, the FSM emits it and returns to `Start`.

### State Transition Diagram

```
                  ┌──────────────────────────────────────────────────┐
                  │                                                  │
                  ▼                                                  │
┌───────┐  non-id │  ┌────────────┐  digit      ┌───────────┐       │
│ Start ├─────────┼──► ReadIdent ├──────────────►│ Keywords  │       │
│       │         │  │            │  (if match)   │  Emit     │       │
└───┬───┘         │  └───────┬────┘              └───────────┘       │
    │             │          │ (no keyword match)                    │
    │             │          ▼                                        │
    │             │  ┌──────────────┐                                 │
    │             └──► EmitIdent   ├────► emit Token::Identifier ────┤
    │                └──────────────┘                                 │
    │ digit                                                            │
    ├──────────────────────────────────────┐                         │
    │  ┌──────────┐        ┌───────────┐   │                         │
    ├──► ReadNum  ├──.───► │ ReadFloat ├───┼──► emit Token::Number ──┤
    │  └────┬─────┘  digit │           │   │       or Token::Float   │
    │       │              └───────────┘   │                         │
    │       │ non-digit                    │                         │
    │       └──► emit Token::Number ───────┤                         │
    │                                      │                         │
    │ '"'                                  │                         │
    ├──────────────────┐                   │                         │
    │  ┌────────────┐  │                   │                         │
    └──► ReadString │  ├──► emit Token::String ──────────────────────┤
       └─────┬──────┘  │                                             │
             │ EOF/\n  │                                             │
             └──► emit Token::String (partial) ──────────────────────┤
    │                                                                 │
    │ '/'                                                             │
    ├──────────────────┐                   │                         │
    │  ┌────────────┐  │                   │                         │
    └──► CheckComment│  ├── '/' ──► SkipLine  ───────────────────────┤
       └─────┬──────┘  │                                             │
             │ '*'     │                                             │
             └──► SkipBlock ──► '*/' ────────────────────────────────┤
             │                                                       │
             │ not '/*'                                              │
             └──► emit Token::Slash ──────────────────────────────────┤
    │                                                                 │
    │ multi-char symbol candidate                                     │
    ├──────────────────┐                   │                         │
    │  ┌────────────┐  │                   │                         │
    └──► PeekSecond ├──┤──► emit multi-char token ───────────────────┤
       └─────┬──────┘  │                                             │
             │ no match│                                             │
             └──► emit single-char token ────────────────────────────┤
    │                                                                 │
    │ invalid char                                                    │
    └──► emit Token::Illegal ─────────────────────────────────────────┘
                                                                      │
                                                                      │
                        ┌──────┐                                     │
             EOF ───────► Done ◄──────────────────────────────────────┘
                        └──────┘
```

---

## 2. State Definitions

### State 0: `Start`

The initial state. On each call, the lexer is positioned at the next unread character.

**Pre-actions:** Skip whitespace (spaces, tabs, newlines, CR, BOM) and diacritics.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| End of input | `Done` | Emit `Token::EOF` |
| Identifier-start char | `ReadIdent` | Begin collecting identifier chars |
| ASCII digit (0-9) | `ReadNum` | Begin collecting digits |
| Arabic-Indic digit (٠-٩) | `ReadNum` | Begin collecting digits |
| `"` (U+0022) | `ReadString` | Begin collecting string content |
| `&` (U+0026) | `PeekMutRef` | Check for `&mut` |
| `/` (U+002F) | `CheckComment` | Check for `//` or `/*` |
| First char of 2-char symbol | `PeekSecond` | Check for `==`, `!=`, etc. |
| `{`, `}`, `(`, `)`, `[`, `]`, `+`, `-`, `*`, `%`, `,`, `;`, `.`, `:`, `=`, `!`, `<`, `>`, `\|`, `^`, `~`, `?` | `Emit` | Emit corresponding single-char token |
| Any other char | `EmitIllegal` | Emit `Token::Illegal(c)` |

---

### State 1: `ReadIdent`

Collects characters while `is_ident_continue(char)` is true. Normalizes Arabic letters.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| Ident-continuation char | `ReadIdent` | Append (normalized) to buffer |
| Any other char | `ClassifyKeyword` | End of identifier; push back this char |

**Character classification:**
- `is_ident_start(char)`: Latin letters A-Z/a-z, Arabic letters (ء-ي \u{0621}-\u{064A}, extended \u{0671}-\u{06D3}, \u{0750}-\u{077F}), underscore `_`, kashida `ـ`
- `is_ident_continue(char)`: All start chars + ASCII digits 0-9 + Arabic-Indic digits ٠-٩ (\u{0660}-\u{0669}) + Arabic diacritics (\u{064B}-\u{065F})
- Diacritics are consumed but NOT stored in the normalized buffer
- `normalize(char)`: أ/إ/آ → ا, ة → ه, ى → ي; other chars unchanged

---

### State 2: `ClassifyKeyword`

Looks up the normalized identifier string in the keyword table.

| Condition | Next State | Action |
|-----------|-----------|--------|
| Keyword match found | `Emit` | Emit the matching keyword token |
| No keyword match | `EmitIdent` | Emit `Token::Identifier(normalized_name)` |

---

### State 3: `ReadNum`

Collects digit characters (ASCII and Arabic-Indic). If a `.` is encountered, transitions to `ReadFloat`.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| ASCII digit | `ReadNum` | Append to buffer |
| Arabic-Indic digit | `ReadNum` | Convert to ASCII digit and append |
| `.` (U+002E) | `ReadFloat` | Append `.` to buffer |
| First char of `e`/`E` for scientific? | `ReadFloat` | *(future: scientific notation)* |
| Any other char | `EmitNum` | Push back; emit `Token::Number(value)` |

**Note on `.` ambiguity:** If the digit after `.` is not found (end of input or non-digit), the `.` is NOT consumed. Instead, the integer token is emitted and `.` is left for the next lexer call.

---

### State 4: `ReadFloat`

Continuation of number reading after decimal point.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| ASCII digit | `ReadFloat` | Append to buffer |
| Arabic-Indic digit | `ReadFloat` | Convert and append |
| Any other char | `EmitFloat` | Push back; emit `Token::Float(value)` |

---

### State 5: `ReadString`

Collects string content between `"` delimiters.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `\` (U+005C) | `ReadEscape` | Next char is escape sequence |
| `"` (U+0022) | `EmitString` | String closed; emit `Token::String(content)` |
| Newline (`\n`) | `EmitString` | Unterminated string; emit partial content + error |
| End of input | `EmitString` | Unterminated string; emit partial content + error |
| Any other char | `ReadString` | Append to content buffer |

---

### State 6: `ReadEscape`

Handles escape sequences inside string literals.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `n` | `ReadString` | Append `\n` (U+000A) |
| `t` | `ReadString` | Append `\t` (U+0009) |
| `r` | `ReadString` | Append `\r` (U+000D) |
| `"` | `ReadString` | Append `"` (U+0022) |
| `\` | `ReadString` | Append `\` (U+005C) |
| `u` | `ReadUnicode` | Begin reading `{HEX}` |
| Any other char | `ReadString` | Append the char as-is |

---

### State 7: `ReadUnicode`

Handles `\u{HEXDIGITS}` unicode escape.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `{` (U+007B) | `ReadUnicodeHex` | Begin collecting hex digits |
| Any other char | `EmitString` | Error: append `u` + char to content |

### State 8: `ReadUnicodeHex`

Collects hex digits inside `\u{...}`.

| Condition | Next State | Action |
|-----------|-----------|--------|
| `}` (U+007D) with 1-6 hex digits collected | `ReadString` | Convert hex → codepoint, append to content |
| `}` with no/too many digits | `EmitString` | Error: append raw sequence |
| Hex digit (0-9, a-f, A-F) | `ReadUnicodeHex` | Collect |
| Any other char | `EmitString` | Error: append raw sequence |

---

### State 9: `CheckComment`

After seeing `/`, check if it's a comment or division.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `/` (U+002F) | `SkipLine` | Single-line comment; skip to end of line |
| `*` (U+002A) | `SkipBlock` | Block comment; skip to `*/` |
| Any other char | `Emit` | Emit `Token::Slash` (division operator) |

---

### State 10: `SkipLine`

Skips characters until newline.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `\n` (U+000A) | `Start` | Comment done; return to Start |
| `\r` (U+000D) | `SkipLine` | Skip CR |
| End of input | `Done` | Emit EOF |
| Any other char | `SkipLine` | Skip |

---

### State 11: `SkipBlock`

Skips characters until `*/`.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `*` (U+002A) | `SkipBlockClose` | Possible end of comment |
| End of input | `Emit` | Error: unterminated block comment; emit EOF |
| Any other char | `SkipBlock` | Skip |

### State 12: `SkipBlockClose`

Checks if `*` is followed by `/`.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `/` (U+002F) | `Start` | Block comment closed; return to Start |
| Any other char | `SkipBlock` | Not `*/`; continue skipping |

---

### State 13: `PeekMutRef`

After seeing `&`, check if followed by `mut`.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `m` | `ReadMutRef` | Possible `&mut` |
| Any other char | `Emit` | Emit `Token::Ampersand` |

### State 14: `ReadMutRef`

Continues checking for `&mut`.

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `u` | `ReadMutRef2` | Continue |
| Any other char | `Emit` | Emit `Token::Ampersand`; push back `m` + this char |

### State 15: `ReadMutRef2`

| Input Class | Next State | Action |
|-------------|-----------|--------|
| `t` | `Emit` | Emit `Token::MutRef` |
| Any other char | `Emit` | Emit `Token::Ampersand`; push back `mu` + this char |

---

### State 16: `PeekSecond`

After seeing the first char of a possible 2-char operator, peek the next character.

| First Char | Expected Second | Token Emitted |
|-----------|----------------|---------------|
| `=` | `=` | `Eq` (`==`) |
| `!` | `=` | `NotEq` (`!=`) |
| `>` | `=` | `GtEq` (`>=`) |
| `<` | `=` | `LtEq` (`<=`) |
| `<` | `<` | `Shl` (`<<`) |
| `>` | `>` | `Shr` (`>>`) |
| `-` | `>` | `Arrow` (`->`) |
| `=` | `>` | `FatArrow` (`=>`) |
| `:` | `:` | `DoubleColon` (`::`) |
| No match | — | Emit first char as single-char token |

---

## 3. Transition Table

| State | Input Class | Next State | Side Effect |
|-------|-------------|-----------|-------------|
| Start | EOF | Done | Emit EOF |
| Start | Whitespace | Start | Advance, skip |
| Start | Diacritic | Start | Advance, skip |
| Start | is_ident_start | ReadIdent | Collect |
| Start | is_ascii_digit | ReadNum | Collect |
| Start | is_arabic_digit | ReadNum | Convert + collect |
| Start | `"` | ReadString | Advance, skip `"` |
| Start | `&` | PeekMutRef | Look ahead |
| Start | `/` | CheckComment | Look ahead |
| Start | 2-char candidate | PeekSecond | Look ahead |
| Start | 1-char symbol | Start | Emit token |
| Start | other | Start | Emit Illegal |
| ReadIdent | is_ident_continue | ReadIdent | Normalize + collect |
| ReadIdent | else | ClassifyKeyword | Pushback |
| ClassifyKeyword | match | Start | Emit keyword token |
| ClassifyKeyword | no match | Start | Emit Identifier |
| ReadNum | digit | ReadNum | Collect |
| ReadNum | `.` | ReadFloat | Collect `.` |
| ReadNum | else | Start | Emit Number; pushback |
| ReadFloat | digit | ReadFloat | Collect |
| ReadFloat | else | Start | Emit Float; pushback |
| ReadString | `\` | ReadEscape | |
| ReadString | `"` | Start | Emit String |
| ReadString | newline/EOF | Start | Emit String (partial) + error |
| ReadString | else | ReadString | Collect |
| ReadEscape | n/t/r/"`/`\` | ReadString | Append escaped char |
| ReadEscape | `u` | ReadUnicode | |
| ReadEscape | else | ReadString | Append char as-is |
| ReadUnicode | `{` | ReadUnicodeHex | |
| ReadUnicode | else | ReadString | Error, append |
| ReadUnicodeHex | `}` (1-6 hex digits) | ReadString | Convert + append |
| ReadUnicodeHex | hex digit | ReadUnicodeHex | Collect |
| ReadUnicodeHex | else | ReadString | Error, append |
| CheckComment | `/` | SkipLine | |
| CheckComment | `*` | SkipBlock | |
| CheckComment | else | Start | Emit Slash |
| SkipLine | `\n` | Start | |
| SkipLine | else | SkipLine | |
| SkipBlock | `*` | SkipBlockClose | |
| SkipBlock | EOF | Start | Error: unterminated comment |
| SkipBlock | else | SkipBlock | |
| SkipBlockClose | `/` | Start | |
| SkipBlockClose | else | SkipBlock | |
| PeekMutRef | `m` | ReadMutRef | |
| PeekMutRef | else | Start | Emit Ampersand |
| ReadMutRef | `u` | ReadMutRef2 | |
| ReadMutRef | else | Start | Emit Ampersand; pushback |
| ReadMutRef2 | `t` | Start | Emit MutRef |
| ReadMutRef2 | else | Start | Emit Ampersand; pushback |
| PeekSecond | matches | Start | Emit 2-char token |
| PeekSecond | no match | Start | Emit 1-char token |

---

## 4. Additional Rules

### 4.1 Whitespace Handling

The lexer collects all whitespace before each token. Whitespace characters:

| Character | Code Point | Action |
|-----------|-----------|--------|
| Space | U+0020 | Skip |
| Tab | U+0009 | Skip |
| Newline | U+000A | Skip; set `newline_between = true` |
| CR | U+000D | Skip |
| BOM | U+FEFF | Skip |

### 4.2 Comment Nesting

Block comments (`/* ... */`) do NOT nest. The first `*/` terminates the comment.

### 4.3 Diacritics (Harakat)

Arabic diacritics (\u{064B}-\u{065F}) and sukun (\u{065F}) are skipped as whitespace.
They are also consumed during identifier reading but NOT stored.

### 4.4 Lookahead Buffer

The lexer uses one-character pushback. When a character is read that does not belong to the current token, it is stored in a pushback buffer and becomes the first character of the next token.
