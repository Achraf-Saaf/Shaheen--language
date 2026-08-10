# 01 Lexical Grammar

## 1.1 Character Set

Shahin source code is UTF-8 encoded.
The following Unicode categories are permitted in identifiers:

- U+0600–U+06FF (Arabic)
- U+0750–U+077F (Arabic Supplement)
- U+08A0–U+08FF (Arabic Extended-A)
- U+FB50–U+FDFF (Arabic Presentation Forms-A)
- U+FE70–U+FEFF (Arabic Presentation Forms-B)
- U+0041–U+005A, U+0061–U+007A (ASCII letters)
- U+0030–U+0039 (ASCII digits, not as first character)
- U+005F (underscore, not as first character)

## 1.2 Tokens

```
IDENTIFIER   ::= (LETTER | '_')(LETTER | DIGIT | '_')*
LETTER       ::= Unicode categories above
DIGIT        ::= '0'..'9'
INTEGER      ::= DIGIT+
FLOAT        ::= DIGIT+ '.' DIGIT*
STRING       ::= '"' (.* ) '"'
CHAR         ::= ''' (.* ) '''
```

## 1.3 Keywords

The following tokens are reserved and MUST NOT be used as identifiers:

| Keyword | Meaning |
|---------|---------|
| دالة | function |
| متغير | variable |
| نوع | type/enum |
| صفة | trait |
| تطبيق | impl |
| إذا | if |
| وإلا | else |
| طالما | while |
| لكل | for |
| ارجع | return |
| صحيح | integer |
| كـ | as |
| ذات | self |
| جديد | new |
| ص | struct |
| يستورد | import |
| من | from |

## 1.4 Operators

| Operator | Meaning |
|----------|---------|
| + | addition |
| - | subtraction |
| * | multiplication |
| / | division |
| % | modulo |
| == | equality |
| != | inequality |
| < | less than |
| > | greater than |
| <= | less than or equal |
| >= | greater than or equal |
| && | logical and |
| \|\| | logical or |
| ! | logical not |
| = | assignment |
| += | add assign |
| -= | subtract assign |
| :: | path separator |
| -> | return type |
| . | field access |
| ? | optional chaining |

## 1.5 Comments

```
LINE_COMMENT ::= '//' (.* ) '\n'?
BLOCK_COMMENT ::= '/*' (.* ) '*/'
```

Comments are stripped during lexing and MUST NOT appear in the token stream.

## 1.6 Whitespace

Whitespace characters (space, tab, newline, carriage return) are ignored between tokens.

## 1.7 Invariants

- INV-01: Every identifier token contains only valid Unicode identifier characters
- INV-02: No keyword token is lexed as an identifier
- INV-03: String literals preserve all Unicode characters verbatim
- INV-04: Integer literals are non-negative at lex time
