# Shahin Language Grammar (EBNF)

## 1. Program Structure

```
program         = { statement }
statement       = var_stmt | return_stmt | break_stmt | continue_stmt
                | print_stmt | input_stmt | function_decl | block_stmt
                | struct_decl | enum_decl | impl_block | impl_trait
                | trait_decl | type_alias | extern_decl | import_stmt
                | switch_stmt | for_stmt | while_stmt | repeat_stmt
                | try_catch | throw_stmt | match_expr
                | if_expr | closure_expr
                | expression_stmt
                | public_mod_stmt | unsafe_block
                | async_mod_stmt
                ;

public_mod_stmt = "عام" , statement ;
async_mod_stmt  = "تزامني" , function_decl ;
unsafe_block    = "غير_امن" , block_stmt ;
```

Note: `"عام"` can prefix `function_decl`, `struct_decl`, `enum_decl`, `trait_decl`, `type_alias`.

## 2. Statements

### 2.1 Variable Declaration
```
var_stmt        = "متغير" , identifier , [ ":" , type_sig ] , "=" , expression ;
```

### 2.2 Return
```
return_stmt     = "ارجع" , [ expression ] ;
```

### 2.3 Break / Continue
```
break_stmt      = "اكسر" ;
continue_stmt   = "أكمل" ;
```

### 2.4 Print
```
print_stmt      = "اطبع" , "(" , expression , ")" ;
```

### 2.5 Input
```
input_stmt      = "ادخل" , "(" , identifier , ")" ;
```

### 2.6 Import
```
import_stmt     = "استورد" , string_literal ;
```

### 2.7 Extern
```
extern_decl     = "خارجي" , [ "دالة" ] , identifier , "(" , [ extern_params ] , ")"
                , [ "->" , type_sig ]
                ;
extern_params   = extern_param , { "," , extern_param } ;
extern_param    = identifier , [ ":" , type_sig ] ;
```

## 3. Function Declaration

```
function_decl   = [ "عام" ] , [ "تزامني" ] , "دالة"
                , [ "<" , type_params , ">" ]
                , identifier
                , [ "<" , type_params , ">" ]
                , "(" , [ func_params ] , ")"
                , [ return_type_annotation ]
                , block_stmt
                ;

return_type_annotation = ( "كـ" | "->" ) , type_sig ;

type_params     = type_param , { "," , type_param } ;
type_param      = identifier , [ ":" , trait_bound_list ] ;
trait_bound_list = identifier , { "+" , identifier } ;

func_params     = func_param , { "," , func_param } ;
func_param      = [ "&" | "&mut" ] , identifier , [ ":" , type_sig ] ;
```

> **ملاحظة (ADR-009 Amendment 01 / D3 / F5):** فاصل القيود المتعددة هو `+` فقط. قراءة الـ parser السابقة لقائمة القيود بـ `,` (في `parse_type_params_list`) = **Bug** — الـ Grammar هي المرجع ويُصلَح الـ parser تبعًا لها في المرحلة 3.

### 3.1 Anonymous Function (Lambda)
```
function_literal = "دالة" , "(" , [ func_params ] , ")" , [ return_type_annotation ]
                 , block_stmt
                 ;
```

## 4. Block

```
block_stmt      = "{" , { statement } , "}" ;
```

## 5. Import (Preprocessor)

```
import_stmt     = "استورد" , string_literal ;
```

Semantics: replaced inline at the tokenizer/preprocessor level before parsing.

## 6. Type Signature

```
type_sig        = [ "&" | "&mut" ] , base_type ;
base_type       = identifier , [ "[" , type_sig , { "," , type_sig } , "]" ]
                | "(" , type_sig , { "," , type_sig } , ")"
                | "فارغ"
                | builtin_type
                ;

builtin_type    = "عدد" | "نص" | "منطقي" | "فراغ" | "عائم" ;
```

> **ملاحظة (ADR-009 Amendment 01 / F4):** التطبيق النوعي للأنواع المركبة يُكتب بأقواس مربعة `[]` — `مصفوفة[عدد, 4]` — وهو ما يطبّقه الـ parser فعليًا (وكان التوثيق يعرض `<>` خطأً). `<>` مخصصة لمعاملات **الإعلانات** (الدوال/الهياكل/الصفات/التطبيقات)، بينما `[]` للـ instantiation في الـ type_sig.

## 7. Expressions (Pratt Parsing)

### 7.1 Precedence Table (lowest to highest)

| Level | Associativity | Operators |
|-------|---------------|-----------|
| 1 (Lowest) | — | statement boundary |
| 2 | Right | `=` (assignment) |
| 3 | Left | `أو` (or) |
| 4 | Left | `و` (and) |
| 5 | Left | `\|` (bitwise or) |
| 6 | Left | `^` (bitwise xor) |
| 7 | Left | `&` (bitwise and) |
| 8 | Left | `==` , `!=` |
| 9 | Left | `<` , `>` , `<=` , `>=` |
| 10 | Left | `<<` , `>>` |
| 11 | Left | `+` , `-` |
| 12 | Left | `*` , `/` , `%` |
| 13 (Prefix) | Right | `-` , `!` , `ليس` , `~` , `*` (deref) |
| 14 (Call) | Left | `(` `)` function call |
| 15 (Cast) | Left | `كـ` , `كـ_غير_آمن` |
| 16 (Index) | Left | `[` `]` indexing |
| 17 (Dot) | Left | `.` field/method access |
| 18 (DoubleColon) | Left | `::` enum variant |

### 7.2 Expression Rules

```
expression         = or_expr ;
or_expr            = and_expr , { "أو" , and_expr } ;
and_expr           = bitwise_or_expr , { "و" , bitwise_or_expr } ;
bitwise_or_expr    = bitwise_xor_expr , { "|" , bitwise_xor_expr } ;
bitwise_xor_expr   = bitwise_and_expr , { "^" , bitwise_and_expr } ;
bitwise_and_expr   = equality_expr , { "&" , equality_expr } ;
equality_expr      = compare_expr , { ("==" | "!=") , compare_expr } ;
compare_expr       = shift_expr , { ("<" | ">" | "<=" | ">=") , shift_expr } ;
shift_expr         = sum_expr , { ("<<" | ">>") , sum_expr } ;
sum_expr           = product_expr , { ("+" | "-") , product_expr } ;
product_expr       = prefix_expr , { ("*" | "/" | "%") , prefix_expr } ;
prefix_expr        = ("-" | "!" | "ليس" | "~" | "*") , prefix_expr
                   | postfix_expr
                   ;
postfix_expr       = primary_expr , { postfix_op } ;
postfix_op         = "(" , [ expression , { "," , expression } ] , ")"
                   | "[" , expression , "]"
                   | "." , identifier , [ "(" , [ expression , { "," , expression } ] , ")" ]
                   | "::" , identifier , [ "(" , [ expression , { "," , expression } ] , ")" ]
                   | "?"  (question/propagation)
                   | "كـ" , type_sig
                   | "كـ_غير_آمن" , type_sig
                   ;
```

### 7.3 Primary Expressions

```
primary_expr      = integer_literal
                  | float_literal
                  | string_literal
                  | boolean_literal
                  | null_literal
                  | identifier
                  | "(" , expression , ")"
                  | if_expr
                  | while_expr
                  | while_let_expr
                  | repeat_expr
                  | for_expr
                  | match_expr
                  | closure_expr
                  | try_catch_expr
                  | throw_expr
                  | struct_literal
                  | array_literal
                  | reference_expr
                  | some_expr
                  | none_expr
                  ;

integer_literal   = digit , { digit } ;       (* ASCII 0-9 or Arabic-Indic ٠-٩ *)
float_literal     = digit , { digit } , "." , digit , { digit } ;
string_literal    = '"' , { char | escape_seq } , '"' ;
boolean_literal   = "صحيح" | "خطأ" ;
null_literal      = "فارغ" ;
identifier        = (letter | "_" | Arabic_letter) , { letter | digit | "_" | Arabic_letter | diacritic } ;
```

### 7.4 If Expression

```
if_expr           = "اذا" , expression , block_stmt
                  , { "غير_اذا" , expression , block_stmt }
                  , [ "غير" , block_stmt ]
                  ;
if_let_expr       = "اذا_دع" , identifier , "=" , expression , block_stmt
                  , [ "غير" , block_stmt ]
                  ;
```

### 7.5 While

```
while_expr        = "بينما" , expression , block_stmt ;
while_let_expr    = "بينما_دع" , identifier , "=" , expression , block_stmt ;
```

### 7.6 Repeat
```
repeat_expr       = "كرر" , expression , block_stmt ;
```

### 7.7 For
```
for_expr          = range_for | c_for ;
range_for         = "لكل" , identifier , "من" , expression , "الى" , expression , block_stmt ;
c_for             = "لكل" , "(" , [ init_stmt ] , ";" , [ expression ] , ";" , [ expression ] , ")" , block_stmt ;
init_stmt         = var_stmt | expression ;
```

### 7.8 Switch
```
switch_stmt       = "اختر" , "(" , expression , ")" , "{" , { switch_arm | switch_default } , "}" ;
switch_arm        = "حالة" , expression , block_stmt ;
switch_default    = "افتراضي" , block_stmt ;
```

### 7.9 Match
```
match_expr        = ("طابق" | "مطابقه") , expression , "{" , { match_arm } , "}" ;
match_arm         = [ "|" ] , pattern , [ "|" ] , "=>" , expression ;
pattern           = wildcard_pattern | literal_pattern | binding_pattern | enum_pattern ;
wildcard_pattern  = "_" ;
literal_pattern   = integer_literal | string_literal | boolean_literal ;
binding_pattern   = identifier ;
enum_pattern      = identifier , "::" , identifier , [ "(" , binding_list , ")" ]
                  | identifier , "(" , binding_list , ")"  ;
binding_list      = identifier , { "," , identifier } ;
```

### 7.10 Closures
```
closure_expr      = pipe_closure | keyword_closure | move_closure ;
pipe_closure      = "|" , [ closure_params ] , "|" , [ "=>" ] , ( expression | block_stmt ) ;
keyword_closure   = "غلاق" , closure_params , "=>" , ( expression | block_stmt ) ;
move_closure      = "نقل" , pipe_closure | keyword_closure ;
closure_params    = closure_param , { "," , closure_param } ;
closure_param     = [ "&" | "&mut" ] , identifier , [ ":" , type_sig ]
                  | type_sig   (* type-only param, no binding *)
                  ;
```

### 7.11 Try/Catch
```
try_catch_expr    = "جرب" , block_stmt , "التقط" , "(" , identifier , ")" , block_stmt ;
throw_expr        = "رمّ" , expression ;
```

### 7.12 Reference / Dereference
```
reference_expr    = "&" , expression
                  | "&mut" , expression
                  ;
deref_expr        = "*" , expression ;   (* prefix at precedence Prefix *)
```

### 7.13 Struct Literal
```
struct_literal    = identifier , "{" , [ struct_fields ] , "}" ;
struct_fields     = struct_field , { "," , struct_field } ;
struct_field      = identifier , ":" , expression ;
```

### 7.14 Array Literal
```
array_literal     = "[" , [ expression , { "," , expression } ] , "]" ;
```

### 7.15 Some / None
```
some_expr         = "بعض" , "(" , expression , ")" ;
none_expr         = "لا_شئ" ;
```

### 7.16 Assignment
```
assignment        = expression , "=" , expression ;   (* parsed as infix, precedence 2 *)
```

Note: Assignment is not a statement; it is an expression parsed at precedence level 2 (Equals). `a = b = c` parses as `a = (b = c)`.

## 8. Struct Declaration

```
struct_decl       = [ "عام" ] , "هيكل" , identifier , [ "<" , type_params , ">" ]
                  , "{" , { struct_member } , "}"
                  ;
struct_member     = struct_field_decl | method_decl ;
struct_field_decl = identifier , ":" , type_sig , [ "," ] ;
method_decl       = "دالة" , identifier , "(" , [ receiver , "," ] , method_params , ")"
                  , [ return_type_annotation ]
                  , block_stmt
                  ;
receiver          = ( "ذات" | "self" | "أنا" | "this" | "me" )
                  | "&" , "ذات"
                  | "&mut" , "ذات"
                  ;
method_params     = method_param , { "," , method_param } ;
method_param      = identifier , ":" , type_sig ;
```

If no explicit receiver is given, `Receiver::SelfValue` is implicitly added.

## 9. Enum Declaration

```
enum_decl         = [ "عام" ] , "نوع" , identifier , [ "<" , type_params , ">" ]
                  , "{" , { enum_variant , [ "," ] } , "}"
                  ;
enum_variant      = identifier
                  | identifier , "(" , [ enum_fields ] , ")"
                  | identifier , "=" , integer_literal
                  ;
enum_fields       = enum_field , { "," , enum_field } ;
enum_field        = type_sig
                  | identifier , ":" , type_sig    (* named field *)
                  ;
```

## 10. Impl Block

```
impl_block        = "implements" , type_sig , "{" , { function_decl } , "}" ;
impl_trait        = "تطبيق" , [ "<" , type_params , ">" ] , identifier
                  , ( "لـ" | "لِ" )
                  , type_sig , "{" , { function_decl } , "}"
                  ;
                   (* تطبيق [<type_params>] <trait_name> لـ <impl_target> { ... }
                      type_params = المعاملات النوعية الصريحة (D1/I9.3)
                      impl_target = type_sig (نمط عام: معرّف ملموس، متغير نوعي، أو مركّب مثل مصفوفة[ت]) *)
```

> **ADR-009 Amendment 01 (I9.3):**
> - **D1**: معاملات impl صريحة إلزاميًا داخل `<>` بإعادة استخدام قاعدة `type_params` (§3) — لا استنتاج ضمني.
> - **D3**: فاصل القيود المتعددة هو `+` فقط (`trait_bound_list = identifier , { "+" , identifier }`). قراءة الـ parser السابقة لـ `,` = **Bug**، والـ Grammar هي المرجع.
> - **D4**: Associated Types (`صنف`) خارج نطاق I9.3 — لا Projection في الأهداف.
> - `لـ` (أو `لِ`) فاصل إلزامي بين اسم السمة وهدف التطبيق — كما يطبّقه الـ parser فعليًا.

## 11. Trait Declaration

```
trait_decl        = [ "عام" ] , [ "تزامني" ] , "صفة" , identifier , "{" , { trait_method } , "}" ;
trait_method      = [ "تزامني" ] , "دالة" , identifier , "(" , [ func_params ] , ")"
                  , [ return_type_annotation ]
                  ;  (* no body in trait definition *)
```

## 12. Type Alias

```
type_alias        = [ "عام" ] , "صنف" , identifier , "=" , identifier ;
```

## 13. Concurrency

```
thread_spawn      = "خيط" , "(" , expression , ")" ;     (* spawn thread with closure *)
thread_join       = identifier , "انضم" ;                (* join a thread handle *)
mutex_lock        = identifier , "اقفل" ;
mutex_unlock      = identifier , "افتح" ;
channel_send      = identifier , "أرسل" , "(" , expression , ")" ;
channel_receive   = identifier , "استقبل" , "(" , ")" ;
async_decl        = "تزامني" , function_decl ;            (* async function *)
await_expr        = "انتظر" , expression ;                (* await on future *)
```

## 14. Null Safety

```
some_expr         = "بعض" , "(" , expression , ")" ;
none_expr         = "لا_شئ" ;
null_literal      = "فارغ" ;    (* null pointer literal *)
```

## 15. Macros

```
macro_decl        = "ماكرو" , identifier , "{" , { macro_rule } , "}" ;
macro_rule        = "قاعدة" , "(" , [ macro_param_list ] , ")" , "=>" , "{" , ... , "}" ;
```

## 16. Comments

```
comment           = single_line_comment | block_comment ;
single_line_comment = "//" , { char } , newline ;
block_comment     = "/*" , { char } , "*/" ;
```

Comments are stripped by the lexer and do not appear in the token stream.

## 17. Lexical Tokens (Summary)

```
keyword           = "دالة" | "وظيفة" | "متغير" | "ثابت" | "خارجي" | "عام"
                  | "اطبع" | "ادخل" | "ارجع" | "اذا" | "غير" | "غير_اذا"
                  | "بينما" | "لكل" | "من" | "الى" | "كرر"
                  | "اكسر" | "اكمل" | "هيكل" | "نوع" | "طابق" | "اختر" | "حالة" | "افتراضي"
                  | "تنفيذ" | "تطبيق" | "صفة" | "صنف"
                  | "صحيح" | "خطأ" | "فارغ" | "لا_شئ" | "بعض"
                  | "و" | "أو" | "ليس"
                  | "جرب" | "التقط" | "رمّ"
                  | "كـ" | "كـ_غير_آمن"
                  | "تزامني" | "انتظر"
                  | "غلاق" | "نقل"
                  | "دع" | "اذا_دع" | "بينما_دع"
                  | "استورد" | "غير_امن"
                  | "خيط" | "انشئ_خيط" | "انتظر_الخيط"
                  | "اقفل" | "افتح" | "قناة" | "أرسل" | "استقبل"
                  | "ماكرو" | "قاعدة"
                  ;

operator          = "+" | "-" | "*" | "/" | "%"
                  | "==" | "!=" | "<" | ">" | "<=" | ">="
                  | "=" | "!" | "&" | "|" | "^" | "~" | "<<" | ">>"
                  | "." | "::" | "->" | "=>" | "?" | "&mut"
                  ;

delimiter         = "(" | ")" | "{" | "}" | "[" | "]"
                  | "," | ";" | ":" 
                  ;

literal           = integer_literal | float_literal | string_literal ;
integer_literal   = digit , { digit } ;       (* 42 or ٤٢ *)
float_literal     = digit , { digit } , "." , digit , { digit } ;
string_literal    = '"' , { char | "\n" | "\t" | "\r" | "\\" | "\"" } , '"' ;
identifier        = (letter | "_" | Arabic_letter) , { letter | digit | "_" | Arabic_letter | diacritic } ;
```

## 18. Keyword Aliases

Each keyword may have multiple spellings that map to the same token:

| Token | Primary | Aliases |
|-------|---------|---------|
| Function | دالة | وظيفة |
| Return | ارجع | رجع, أعد, إرجع |
| If | اذا | إذا |
| Else | غير | والا, وإلا |
| While | بينما | طالما |
| True | صحيح | صح, نعم |
| False | خطأ | خطا, كاذب, لا |
| And | و | — |
| Or | أو | او |
| Not | ليس | — |
| Match | طابق | مطابقه |
| Switch | اختر | حسب |
| Closure | غلاق | closure |
| Move | نقل | move |
| Self | ذات | self, أنا, this, me |
| Type | — | عدد, نص, منطقي, فراغ, عائم |

## 19. Identifier Normalization

Arabic letters are normalized before keyword comparison:

| Codepoint(s) | Normalized |
|-------------|------------|
| أ (1571), إ (1573), آ (1570) | ا (1575) |
| ة (1577) | ه (1607) |
| ى (1740) | ي (1610) |

This ensures variant spellings like `الى` and `إلى` both match the keyword `الى`.
