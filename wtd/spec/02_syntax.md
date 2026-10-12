# 02 Syntax

## 2.1 Program Structure

```
program          ::= statement*
statement        ::= function_decl
                   | struct_decl
                   | enum_decl
                   | trait_decl
                   | impl_block
                   | import_stmt
                   | var_decl
                   | expr_stmt
                   | return_stmt
                   | if_stmt
                   | while_stmt
                   | for_stmt
                   | block
```

## 2.2 Functions

```
function_decl    ::= 'دالة' IDENTIFIER generic_params? '(' param_list? ')' return_type? block
param_list       ::= param (',' param)*
param            ::= IDENTIFIER ':' type
return_type      ::= '->' type
generic_params   ::= '<' generic_param (',' generic_param)* '>'
generic_param    ::= IDENTIFIER (':' bound)?
bound            ::= IDENTIFIER
```

## 2.3 Structs

```
struct_decl      ::= 'ص' IDENTIFIER generic_params? '{' field_decl* '}'
field_decl       ::= IDENTIFIER ':' type
```

## 2.4 Enums

```
enum_decl        ::= 'نوع' IDENTIFIER generic_params? '{' variant_decl* '}'
variant_decl     ::= IDENTIFIER ( '(' field_list ')' )? ( '=' INTEGER )?
field_list       ::= field_decl (',' field_decl)*
```

## 2.5 Traits

```
trait_decl       ::= 'صفة' IDENTIFIER generic_params? '{' trait_method* '}'
trait_method     ::= function_decl (';' | block)
```

## 2.6 Impl Blocks

```
impl_block       ::= 'تطبيق' IDENTIFIER ('for' IDENTIFIER)? '{' impl_item* '}'
impl_item        ::= function_decl
```

## 2.7 Control Flow

```
if_stmt          ::= 'إذا' '(' expr ')' block ( 'وإلا' if_stmt | 'وإلا' block )?
while_stmt       ::= 'طالما' '(' expr ')' block
for_stmt         ::= 'لكل' IDENTIFIER 'من' expr 'إلى' expr block    // numeric range (canonical)
c_for_stmt       ::= 'لكل' '(' [ init_stmt ] ';' [ expr ] ';' [ expr ] ')' block
return_stmt      ::= 'ارجع' expr?
```

> **AO-POST-AUDIT-01 — قرار عقد `for`:** الصيغة المعتمدة هي النطاق العددي
> `لكل IDENT من expr إلى expr block` (تصاعدي، الحد الأعلى **شامل / inclusive**)،
> مع صيغة C-style. الصيغة الجمعية التاريخية `لكل IDENTIFIER 'في' expr block`
> كانت **مسودة تصميم غير مدعومة**: لا يوجد لها توكن في الـlexer ولا تنفيذ في
> الـparser. تُوثَّق هنا كمؤجلة / غير مدعومة، ولا تُحذف من تاريخ التصميم بصمت.

## 2.8 Expressions

```
expr             ::= assignment_expr
assignment_expr  ::= or_expr ( '=' or_expr )*
or_expr          ::= and_expr ( '||' and_expr )*
and_expr         ::= equality_expr ( '&&' equality_expr )*
equality_expr    ::= relational_expr ( ( '==' | '!=' ) relational_expr )*
relational_expr  ::= additive_expr ( ( '<' | '>' | '<=' | '>=' ) additive_expr )*
additive_expr    ::= multiplicative_expr ( ( '+' | '-' ) multiplicative_expr )*
multiplicative_expr ::= unary_expr ( ( '*' | '/' | '%' ) unary_expr )*
unary_expr       ::= ( '!' | '-' ) unary_expr | postfix_expr
postfix_expr     ::= primary_expr ( '.' IDENTIFIER | '[' expr ']' | '(' arg_list? ')' | '?' )*
primary_expr     ::= literal
                   | IDENTIFIER
                   | IDENTIFIER '::' IDENTIFIER
                   | '(' expr ')'
                   | block_expr
                   | if_expr
                   | lambda_expr
```

## 2.9 Blocks

```
block            ::= '{' statement* '}'
block_expr       ::= '{' statement* expr? '}'
```

## 2.10 Imports

```
import_stmt      ::= 'يستورد' IDENTIFIER ('من' IDENTIFIER)? ';'
```

## 2.11 Invariants

- INV-05: Every `دالة` has a body
- INV-06: Every `ص` has at least one field
- INV-07: Every `نوع` variant has a discriminant if explicitly assigned
- INV-08: No statement can appear outside a function body
