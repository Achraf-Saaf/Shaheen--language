# Pratt Parser Specification — Shahin Programming Language

## 1. Overview

The Shahin parser uses a **Pratt parser** (top-down operator precedence) for expressions with **recursive descent** for statements and declarations. This design is chosen for:

1. **Clean separation**: Each token defines its own NUD (prefix) and LED (infix) behavior
2. **Extensibility**: Adding new operators requires only adding a NUD/LED entry
3. **No grammar conflicts**: Pratt parsing avoids LALR shift/reduce and reduce/reduce conflicts
4. **Error recovery**: Natural integration of recovery at each parsing level

---

## 2. Core Algorithm

### 2.1 Expression Parsing Loop

```
function parse_expression(min_bp: int) -> Expression:
    tok = peek()
    if tok has no NUD handler:
        error("expected expression")
        return ErrorExpression
    
    left = tok.nud()           // call the prefix handler
    advance()
    
    while min_bp < binding_power(peek()):
        tok = peek()
        if tok has no LED handler:
            break
        left = tok.led(left)   // call the infix/postfix handler
        advance()
    
    return left
```

### 2.2 Statement Parsing

Each statement type has its own parse function, selected by the current token:

```
function parse_statement() -> Statement:
    tok = peek()
    switch tok:
        case متغير:    return parse_var_decl()
        case دالة:     return parse_function_decl()
        case اذا:      return parse_if_stmt()
        case بينما:    return parse_while_stmt()
        case لكل:      return parse_for_stmt()
        case ارجع:    return parse_return_stmt()
        case اطبع:    return parse_print_stmt()
        case هيكل:    return parse_struct_decl()
        case نوع:     return parse_enum_decl()
        case اختر:    return parse_switch_stmt()
        case طابق:    return parse_match_stmt()
        case جرب:     return parse_try_catch()
        case كرر:     return parse_repeat()
        case اكسر:    return BreakStmt
        case اكمل:    return ContinueStmt
        case "{" :    return parse_block()
        case خارجي:  return parse_extern()
        case عام:    return parse_public_mod()
        case استورد:  return parse_import()
        case غير_امن: return parse_unsafe_block()
        case تزامني:  return parse_async_func()
        case implements: return parse_impl_block()
        case تطبيق:  return parse_impl_trait()
        case صفة:    return parse_trait_decl()
        case صنف:    return parse_type_alias()
        case ثابت:   return parse_const_decl()
        case ...:    return parse_expression_stmt()  // fallback
```

---

## 3. Binding Power Table

Binding power = integer. Higher values = tighter binding. Standard Pratt:

| Level | Name | BP Value | Tokens | Assoc | Notes |
|-------|------|----------|--------|-------|-------|
| 0 | `Statement` | 0 | newline, EOF, `;`, `}` | — | Break point: no expression crosses |
| 1 | `Assignment` | 10 | `=` | Right | `a = b = c` → `a = (b = c)` |
| 2 | `Or` | 20 | `أو` | Left | Logical OR |
| 3 | `And` | 30 | `و` | Left | Logical AND |
| 4 | `BitOr` | 40 | `\|` | Left | Bitwise OR |
| 5 | `BitXor` | 50 | `^` | Left | Bitwise XOR |
| 6 | `BitAnd` | 60 | `&` | Left | Bitwise AND |
| 7 | `Equals` | 70 | `==`, `!=` | Left | Equality comparison |
| 8 | `Compare` | 80 | `<`, `>`, `<=`, `>=` | Left | Relational comparison |
| 9 | `Shift` | 90 | `<<`, `>>` | Left | Bitwise shift |
| 10 | `Sum` | 100 | `+`, `-` | Left | Addition/subtraction |
| 11 | `Product` | 110 | `*`, `/`, `%` | Left | Multiplication/division |
| 12 | `Prefix` | 120 | `-`, `!`, `ليس`, `~`, `*`, `&`, `&mut` | Right (NUD) | Unary prefix ops |
| 13 | `Call` | 130 | `(`, `{`, `[` | Left | Function call, struct literal, index |
| 14 | `Cast` | 140 | `كـ`, `كـ_غير_آمن` | Left | Type coercion |
| 15 | `Postfix` | 150 | `?` | Left | Error propagation, member access |
| 16 | `Field` | 160 | `.`, `::` | Left | Field/method access, enum variant |
| 17 | `Primary` | 170 | identifier, literal, `(`, `{` | — | Atomic expressions (no led) |

### 3.1 Computing Binding Power

```
function binding_power_left(token) -> int:
    /// BP used for left-hand side when parsing the right operand
    switch token:
        case يساوي:    return 10    // assignment: right-assoc → use BP, not BP+1
        case او:       return 20
        case و:        return 30
        case خط_عامودي: return 40
        case اكسه:     return 50
        case علامة_و:  return 60
        case يساوي_يساوي, لا_يساوي: return 70
        case اصغر, اكبر, اصغر_او_يساوي, اكبر_او_يساوي: return 80
        case ازاحة_يسار, ازاحة_يمين: return 90
        case جمع, طرح:  return 100
        case ضرب, قسمة, باقي: return 110
        case كـ, كـ_غير_آمن: return 140
        case علامة_استفهام: return 150
        case نقطة:     return 160
        case نقطتان_مزدوجتان: return 160
        default:       return 0     // statement level

function binding_power_right(token) -> int:
    /// BP used when parsing the right operand (for right-assoc = BP, for left-assoc = BP+1)
    switch token:
        case يساوي:    return 10    // right-assoc: use same BP
        default:       return binding_power_left(token) + 1  // left-assoc: tighter
```

### 3.2 `in_condition` Special Case

When parsing conditions for `اذا`, `بينما`, `لكل`, `كرر`, the binding power of `{` (LBrace) is temporarily set to `0` (Statement) to prevent the parser from consuming `{` as a struct literal. After the condition is parsed, `{` returns to BP 130 (Call).

---

## 4. NUD Table (Prefix Parse Functions)

Each token defines what expression it starts when appearing in prefix position.

| Token | NUD Handler | Produces AST Node | Notes |
|-------|-------------|-------------------|-------|
| `معرف(name)` | `parse_identifier_nud` | `Identifier` | Returns identifier node |
| `رقم(val)` | `parse_number_nud` | `IntegerLiteral` | Integer constant |
| `رقم_عائم(val)` | `parse_float_nud` | `FloatLiteral` | Float constant |
| `نص(val)` | `parse_string_nud` | `StringLiteral` | String constant |
| `مفردة_صحيح` | `parse_bool_nud` | `BooleanLiteral(true)` | True literal |
| `مفردة_كاذب` | `parse_bool_nud` | `BooleanLiteral(false)` | False literal |
| `مفردة_فارغ` | `parse_null_nud` | `NullLiteral` | Null literal |
| `قوس_دائري_فتح` | `parse_grouped_nud` | — | `(expr)` — parse inner expr |
| `قوس_مربع_فتح` | `parse_array_nud` | `ArrayLiteral` | `[expr, ...]` |
| `طرح` | `parse_prefix_op_nud` | `UnaryOp("-")` | Negation |
| `علامة_تعجب` | `parse_prefix_op_nud` | `UnaryOp("!")` | Logical NOT |
| `ليس` | `parse_prefix_op_nud` | `UnaryOp("!")` | Logical NOT (keyword) |
| `تيلدا` | `parse_prefix_op_nud` | `UnaryOp("~")` | Bitwise NOT |
| `ضرب` | `parse_deref_nud` | `Dereference` | Pointer dereference |
| `علامة_و` | `parse_ref_nud` | `Reference(false)` | Shared reference |
| `مرجع_متحرك` | `parse_ref_nud` | `Reference(true)` | Mutable reference |
| `مفردة_بعض` | `parse_some_nud` | `SomeLiteral` | `بعض(expr)` |
| `مفردة_لا_شئ` | `parse_none_nud` | `NoneLiteral` | `لا_شئ` |
| `مفردة_اذا` | `parse_if_nud` | `IfExpr` | If expression |
| `مفردة_اذا_دع` | `parse_if_let_nud` | `IfLetExpr` | If-let |
| `مفردة_بينما` | `parse_while_nud` | `WhileExpr` | While expression |
| `مفردة_بينما_دع` | `parse_while_let_nud` | `WhileLetExpr` | While-let |
| `مفردة_كرر` | `parse_repeat_nud` | `RepeatExpr` | Repeat expression |
| `مفردة_لكل` | `parse_for_nud` | `ForExpr` | For expression |
| `مفردة_طابق` | `parse_match_nud` | `MatchExpr` | Match expression |
| `مفردة_جرب` | `parse_try_nud` | `TryExpr` | Try-catch expression |
| `مفردة_رم` | `parse_throw_nud` | `ThrowExpr` | Throw expression |
| `مفردة_دالة` | `parse_func_literal_nud` | `FuncLiteral` | Anonymous function literal |
| `مفردة_غلاق` | `parse_closure_nud` | `ClosureLiteral` | Closure literal |
| `مفردة_نقل` | `parse_move_closure_nud` | `ClosureLiteral(move)` | Move closure |
| `مفردة_غير_امن` | `parse_unsafe_nud` | `UnsafeBlock` | Unsafe block expression |
| `خط_عامودي` | `parse_closure_nud` | `ClosureLiteral` | Pipe-start closure: `\|params\|` |
| `مفردة_انتظر` | `parse_await_nud` | `AwaitExpr` | Await expression |
| `قوس_فتح` | `parse_block_nud` | `BlockExpr` | Block `{...}` as expression |

### 4.1 NUD Handler Details

**`parse_identifier_nud`:**
1. If current token is `معرف` and peek is `<` with next being `>` or `,`: parse as generic instantiation.
2. If current token is a keyword that is also allowed as identifier (`اطبع`, `ارجع`, `ادخل`, `و`, `او`, `ليس`, type names, etc.): treat as `Identifier`.
3. Otherwise: emit `Identifier(name)`.

**`parse_grouped_nud`:**
1. Advance past `(`.
2. Parse expression with BP 0.
3. Expect `)` — if missing, emit diagnostic and recover.

**`parse_prefix_op_nud`:**
1. Advance past operator token.
2. Parse expression with BP `Prefix` (120).
3. Emit `UnaryOp(operator)`.

**`parse_deref_nud`:**
1. Advance past `*`.
2. Parse expression with BP `Prefix` (120).
3. Emit `Dereference`.

**`parse_ref_nud`:**
1. Advance past `&` or `&mut`.
2. Parse expression with BP `Prefix` (120).
3. Emit `Reference(is_mut)`.

**`parse_if_nud`:**
1. Advance past `اذا`.
2. Set `in_condition = true`.
3. Parse condition expression with BP 0.
4. Set `in_condition = false`.
5. Parse block `{...}`.
6. If peek is `غير_اذا`: parse else-if chain.
7. If peek is `غير`: parse else block.
8. Emit `IfExpr { condition, then_block, else_if_chain, else_block }`.

**`parse_closure_nud`:**
1. If start with `|`, advance and parse pipe-delimited params.
2. If start with `غلاق`, advance and parse params until `=>`.
3. If start with `نقل`, advance and parse as move closure.
4. Parse body (block `{...}` or single expression).
5. Emit `ClosureLiteral { params, body, is_move }`.

---

## 5. LED Table (Infix/Postfix Parse Functions)

Each token defines how it combines a left expression with a right expression (infix or postfix).

| Token | LED Handler | Left BP | Produces AST Node |
|-------|-------------|---------|-------------------|
| `يساوي` | `parse_assign_led` | 10 (right) | `Assignment(target, value)` |
| `او` | `parse_binary_led` | 20 | `BinaryOp("او", left, right)` |
| `و` | `parse_binary_led` | 30 | `BinaryOp("و", left, right)` |
| `خط_عامودي` | `parse_binary_led` | 40 | `BinaryOp("\|", left, right)` |
| `اكسه` | `parse_binary_led` | 50 | `BinaryOp("^", left, right)` |
| `علامة_و` | `parse_binary_led` | 60 | `BinaryOp("&", left, right)` |
| `يساوي_يساوي` | `parse_binary_led` | 70 | `BinaryOp("==", left, right)` |
| `لا_يساوي` | `parse_binary_led` | 70 | `BinaryOp("!=", left, right)` |
| `اصغر` | `parse_binary_led` | 80 | `BinaryOp("<", left, right)` |
| `اكبر` | `parse_binary_led` | 80 | `BinaryOp(">", left, right)` |
| `اصغر_او_يساوي` | `parse_binary_led` | 80 | `BinaryOp("<=", left, right)` |
| `اكبر_او_يساوي` | `parse_binary_led` | 80 | `BinaryOp(">=", left, right)` |
| `ازاحة_يسار` | `parse_binary_led` | 90 | `BinaryOp("<<", left, right)` |
| `ازاحة_يمين` | `parse_binary_led` | 90 | `BinaryOp(">>", left, right)` |
| `جمع` | `parse_binary_led` | 100 | `BinaryOp("+", left, right)` |
| `طرح` | `parse_binary_led` | 100 | `BinaryOp("-", left, right)` |
| `ضرب` | `parse_binary_led` | 110 | `BinaryOp("*", left, right)` |
| `قسمة` | `parse_binary_led` | 110 | `BinaryOp("/", left, right)` |
| `باقي` | `parse_binary_led` | 110 | `BinaryOp("%", left, right)` |
| `قوس_دائري_فتح` | `parse_call_led` | 130 | `Call(callee, args)` |
| `قوس_فتح` | `parse_struct_literal_led` | 130 | `StructLiteral(type_name, fields)` |
| `قوس_مربع_فتح` | `parse_index_led` | 130 | `Index(target, index)` |
| `كـ` | `parse_cast_led` | 140 | `Cast(expr, target_type, false)` |
| `كـ_غير_آمن` | `parse_cast_led` | 140 | `Cast(expr, target_type, true)` |
| `علامة_استفهام` | `parse_question_led` | 150 | `QuestionOp(expr)` |
| `نقطة` | `parse_dot_led` | 160 | `FieldAccess(obj, field)` or `MethodCall(obj, method, args)` |
| `نقطتان_مزدوجتان` | `parse_double_colon_led` | 160 | `EnumAccess(type_name, variant)` or `EnumConstruct(type, variant, args)` |

### 5.1 LED Handler Details

**`parse_assign_led`:**
1. Advance past `=`.
2. If `in_condition` is true and next is `{`, treat as If-Let (compatibility). Otherwise:
3. Parse right side with BP 10 (right-assoc: same BP, not BP+1).
4. Emit `Assignment(target, value)`.

Note: Assignment reuses `=`. In `متغير س = 5` the `=` is part of `VarDecl`, not an expression. The assignment expression appears only in:
- `س = 5` (expression statement)
- `س = ص = 10` (chained)
- `*ptr = val` (deref assignment)

**`parse_call_led`:**
1. Advance past `(`.
2. Parse argument list: expressions separated by `,`.
3. Expect `)` — if missing, emit diagnostic, recover at `)` or `;` or `}`.
4. Emit `Call(callee, args)`.

**`parse_struct_literal_led`:**
1. Only if: left expression is `Identifier` and `in_condition` is false.
2. Advance past `{`.
3. Parse field list: `field_name: expr, ...`
4. Expect `}`.
5. Emit `StructLiteral(type_name, fields)`.

**`parse_dot_led`:**
1. Advance past `.`.
2. Expect `معرف` as field/method name.
3. If peek is `(`, parse as method call (advance past `(`, parse args, expect `)`).
4. Emit `FieldAccess` or `MethodCall`.

**`parse_double_colon_led`:**
1. Advance past `::`.
2. Expect `معرف` as variant name.
3. If peek is `(`, parse as enum constructor with args.
4. Emit `EnumAccess` or `EnumConstruct`.

**`parse_index_led`:**
1. Advance past `[`.
2. Parse index expression with BP 0.
3. Expect `]`.
4. If index is `::`, parse as slice: `list[::]` → full slice, `list[1::]` → from.
5. Emit `Index` or `Slice`.

---

## 6. Statement Parsing Details

### 6.1 Variable Declaration

```
parse_var_decl():
    advance()                    // consume `متغير`
    name = expect_identifier()  // mandatory name
    if peek == `:`:
        advance()
        type_sig = parse_type_sig()
    expect(`=`)
    value = parse_expression(0)
    return VarDecl { name, type_sig, value }
```

### 6.2 Function Declaration

```
parse_function_decl():
    advance()                   // consume `دالة`
    type_params = optional_generics()  // <T, U>
    name = expect_identifier()
    type_params2 = optional_generics() // second generic position
    expect(`(`)
    params = parse_func_params()
    expect(`)`)
    return_type = optional(parse_type_annotation()) // كـ or ->
    body = parse_block()
    return FunctionDecl { name, type_params, params, return_type, body }
```

### 6.3 If Statement

```
parse_if_stmt():
    advance()
    in_condition = true
    condition = parse_expression(0)
    in_condition = false
    then_block = parse_block()
    
    else_ifs = []
    while peek == `غير_اذا`:
        advance()
        in_condition = true
        elseif_cond = parse_expression(0)
        in_condition = false
        elseif_block = parse_block()
        else_ifs.push({ elseif_cond, elseif_block })
    
    else_block = null
    if peek == `غير`:
        advance()
        else_block = parse_block()
    
    return IfStmt { condition, then_block, else_ifs, else_block }
```

### 6.4 While Statement

```
parse_while_stmt():
    advance()
    in_condition = true
    condition = parse_expression(0)
    in_condition = false
    body = parse_block()
    return WhileStmt { condition, body }
```

### 6.5 For Statement

Two variants detected by lookahead:

```
parse_for_stmt():
    advance()  // consume `لكل`
    
    if peek == `(`:
        // C-style for: لكل (init; cond; update) { }
        advance()
        init = parse_opt_var_decl_or_expr()
        expect(`;`)
        condition = parse_opt_expression()
        expect(`;`)
        update = parse_opt_expression()
        expect(`)`)
        body = parse_block()
        return CForStmt { init, condition, update, body }
    else:
        // Range for: لكل var من from الى to { }
        var_name = expect_identifier()
        expect(`من`)
        from = parse_expression(0)
        expect(`الى`)
        to = parse_expression(0)
        body = parse_block()
        return ForRangeStmt { var_name, from, to, body }
```

### 6.6 Struct Declaration

```
parse_struct_decl():
    advance()  // consume `هيكل`
    name = expect_identifier()
    type_params = optional_generics()
    expect(`{`)
    fields = []
    methods = []
    while peek != `}`:
        if peek == `دالة`:
            methods.push(parse_method_decl())
        else:
            field_name = expect_identifier()
            expect(`:`)
            field_type = parse_type_sig()
            fields.push({ field_name, field_type })
            skip_optional_comma()
    expect(`}`)
    return StructDecl { name, type_params, fields, methods }
```

### 6.7 Match Statement

```
parse_match_stmt():
    advance()  // consume `طابق`
    expr = parse_expression(0)
    expect(`{`)
    arms = []
    while peek != `}`:
        if peek == `|`: advance()
        pattern = parse_pattern()
        if peek == `|`: advance()
        expect(`=>`)
        arm_expr = parse_expression(0)
        arms.push({ pattern, arm_expr })
        skip_optional_comma_or_newline()
    expect(`}`)
    return MatchStmt { expr, arms }
```

### 6.8 Patterns (for Match)

```
parse_pattern() -> Pattern:
    switch peek:
        case `_`:
            advance()
            return WildcardPattern
        case رقم/نص/مفردة_صحيح/مفردة_كاذب:
            advance()
            return LiteralPattern(token)
        case معرف when peek == `::`:
            // Enum pattern: Type::Variant(bindings)
            type_name = identifier
            advance()  // ::
            variant = identifier
            if peek == `(`:
                bindings = parse_binding_list()
            return EnumPattern { type_name, variant, bindings }
        case معرف when peek == `(`:
            // Variant(bindings)
            variant = identifier
            bindings = parse_binding_list()
            return EnumPattern { variant, bindings }
        default:
            return BindingPattern(identifier)
```

---

## 7. Type Signature Parsing

```
parse_type_sig() -> TypeSig:
    is_ref = false
    is_mut = false
    if peek == `&`:
        is_ref = true
        advance()
        if peek == `مرجع_متحرك`:
            is_mut = true
            advance()
    elif peek == `مرجع_متحرك`:
        is_ref = true
        is_mut = true
        advance()
    
    base = parse_base_type()
    
    if is_ref:
        return ReferenceType { base, is_mut }
    return base

parse_base_type() -> BaseType:
    switch peek:
        case معرف:
            name = identifier
            if peek == `<`:
                // Generic type: name<T, U>
                type_args = parse_generic_args()
                return GenericType { name, type_args }
            return NamedType(name)
        case قوس_دائري_فتح:
            // Tuple type: (T, U)
            advance()
            types = [parse_type_sig()]
            while peek == `,`:
                advance()
                types.push(parse_type_sig())
            expect(`)`)
            return TupleType(types)
        case نوع_عدد, نوع_نص, نوع_منطقي, نوع_فراغ, نوع_عائم:
            advance()
            return BuiltinType(token)
        default:
            error("expected type")
            return ErrorType
```

---

## 8. Error Recovery Strategy

### 8.1 Recovery Points

When a parse error occurs, the parser attempts to recover at these boundaries (in order):

1. `;` — statement terminator
2. `}` — block end
3. Newline (when at statement level)
4. EOF

### 8.2 Specific Recovery Rules

| Context | Error | Recovery Action |
|---------|-------|-----------------|
| Expression expected | Unexpected token | Skip tokens until next `;`, `)`, `}` or operator; insert `ErrorExpr` |
| `)` expected | Missing `)` | Emit diagnostic; continue at `;` or `}` |
| `}` expected | Missing `}` | Emit diagnostic; continue at EOF |
| `,` expected in list | Missing `,` | Emit diagnostic; continue parsing next element |
| Identifier expected | Keyword or symbol | Emit diagnostic; if allowed-as-identifier, treat as identifier |
| Type expected | Expression token | Emit diagnostic; insert `ErrorType` |

### 8.3 Bail-out Condition

If 20 consecutive errors occur with no token consumed, the parser enters panic mode and skips to the next `}` or EOF.

---

## 9. Parser Data Structures

### 9.1 TokenStream

The parser reads tokens from a `TokenStream` (see `TOKEN_STREAM.md`):

```
struct TokenStream {
    tokens: Vec<Token>,      // all tokens from lexer
    spans: Vec<Span>,        // parallel array of source spans
    pos: usize,              // current read position
    snapshot_stack: Vec<usize> // for backtracking
}
```

Key methods:
- `peek(n=0) -> Token` — look ahead n tokens
- `peek_span(n=0) -> Span` — get span of peeked token
- `advance() -> Token` — consume and return current token
- `expect(token_kind) -> Result<Token>` — check and consume
- `check(token_kind) -> bool` — peek without consuming
- `snapshot() -> usize` — save position
- `restore(pos)` — go back to saved position
- `is_at_end() -> bool` — check for EOF

### 9.2 Parser State

```
struct Parser {
    stream: TokenStream,
    diagnostics: Vec<Diagnostic>,
    in_condition: bool,
    newline_between: bool,  // set from lexer, breaks at BP 0
}
```

### 9.3 Diagnostic Collection

Errors are collected as `Diagnostic` objects; parsing always continues when possible.
The final compilation result is determined by `diagnostics.is_empty()`.

---

## 10. Special Cases and Edge Cases

### 10.1 `&` Ambiguity: Bitwise AND vs Reference

When `&` appears in **prefix position** (NUD), it is always a reference:
- `&x` → reference to x
- `&mut x` → mutable reference to x

When `&` appears in **infix position** (LED), it is bitwise AND:
- `a & b` → bitwise AND of a and b

The lexer also produces `مرجع_متحرك` for `&mut`, which only has a NUD handler (reference).

### 10.2 `*` Ambiguity: Multiplication vs Dereference

When `*` appears in **prefix position** (NUD), it is dereference:
- `*ptr` → dereference ptr

When `*` appears in **infix position** (LED), it is multiplication:
- `a * b` → multiply a and b

### 10.3 `-` Ambiguity: Negation vs Subtraction

When `-` appears in **prefix position** (NUD), it is negation:
- `-x` → negate x

When `-` appears in **infix position** (LED), it is subtraction:
- `a - b` → subtract b from a

### 10.4 `>` and `<` Ambiguity: Comparison vs Generics

When `<` follows an identifier that is a type name, look ahead past matching `<>` to determine:
- If next token after `>` is `::`, `{`, or `(` → generic instantiation
- Otherwise → comparison operator

Implementation: use `snapshot()` on the token stream, scan forward, and `restore()`.

### 10.5 Block `{...}` Ambiguity

```
if expr { }       // { is condition scope block
TypeName { }      // { is struct literal (only when in_condition == false)
{ stmt; }         // { is block expression

if true { x: 1 }  // ERROR: { not struct literal in condition
```

The `in_condition` flag prevents `{` from being consumed as a struct literal inside conditions.

### 10.6 `=` Ambiguity: Assignment vs Declaration

```
متغير س = 5      // = is part of VarDecl (statement parser)
س = 5             // = is assignment expression
اذا س = 5 { }     // = is part of If-Let (اذا_دع pattern)
```

In the statement parser, `متغير` expects `=` as part of declaration.
In expression parser, `=` is always infix assignment (BP 10).
`اذا_دع` is a separate keyword (or `اذا` + identifier + `=` detected as if-let).

### 10.7 Comment Inside Expressions

Comments are handled by the lexer and stripped before the parser sees them.
This includes single-line `//` and block `/* */` comments.

### 10.8 Keywords Usable as Identifiers

Some keywords can also be used as identifier/function names:

| Keyword | Usable as Identifier |
|---------|---------------------|
| اطبع | Yes (function name) |
| ارجع | Yes |
| ادخل | Yes (function name) |
| و | Yes (can be identifier in some contexts) |
| او | Yes |
| ليس | Yes |
| كـ | Yes |
| كـ_غير_آمن | Yes |
| صحيح | Yes |
| خطأ | Yes |
| عدد, نص, منطقي, فراغ | Yes (type names in expression context) |

When these appear in statement start position after a keyword-declaration (e.g., after `دالة`), they are treated as identifiers.
