# SH-SYNTAX-01-R2 — النحو الرسمي (EBNF) وعلاقته بقواعد التخطيط

**الغرض:** تنفيذ البنود B.2، B.3، B.4، B.5 وF.1 وF.2 من أمر القيادة. هذا الملف هو المرجع الوحيد للإنتاجات؛ `SH-SYNTAX-01-R2.md` يذكر القرارات و`DECISION-REGISTER.md` يستوفي الحقول الثمانية.
**الحالة:** ورقي فقط. لا إنتاج هنا نُفِّذ؛ وكل إنتاج موسوم `[جديد]` لا يعني إذناً بتنفيذه.
**قيد إلزامي (DEC-B5):** لا إنتاج بلا عقدة AST موجودة أو محجوزة بنصّها، ولا إنتاج يحتاج نظرة أمامية أعمق من توكن واحد (`src/parser.rs:476-486`: `peek_nth_is(_, n>1) = false`). الإنتاج الذي لا يجد عقدة ولا قاعدة تخطيط **حُذف** من هذه المواصفة، لا «أجِّل» — المحذوف مذكور في §7 صراحةً.

---

## 1. الاصطلاحات والميتاشيفط

`()` تجميع · `[]` اختياري · `{}` تكرار صفر فأكثر · `|` بديل · `-` فرق (A - B) · اللفظ بين `'` هو **نص التوكن**؛ وأسماء التوكنات الحقيقية بين `«»` تُقصد بها حالات `enum Token` كما هي في `src/token.rs`.

### 1.1 العقد المعجمي للفاصل (DEC-B2 — بديل `WS`)
لا يوجد توكن فراغ؛ الـLexer يبتلعه. التعريف المحكوم مأخوذ **حرفاً** من `skip_whitespace` (`src/lexer.rs:495-541`):

```
SEP        ::= ( ' ' | '\t' | U+FEFF | HARAKA )        -- محرف واحد يبتلعه الـLexer
sep1+      ::= تسلسل غير خالٍ من SEP، بلا '\n' ولا '\r'
HARAKA     ::= U+064B .. U+065F                        -- is_haraka (src/lexer.rs:582-584)
NEWLINE    ::= ('\r'? '\n')                             -- يُبتلع في skip_whitespace ويضبط newline_between (:500)
COMMENT    ::= '//' … إلى '\n'  |  '/*' … '*/'          -- :505-531 (قد يعبر أسطراً)
SAME_LINE(a,b) ≡ a.line == b.line                       -- خطّان من PlacedToken.line، لا من newline_before
```

**الحكم:** حيثما كتبت مواصفات سابقة `WS` فهي الآن `sep1+` مقيّدة بـ`SAME_LINE`. وسبب العدول عن `newline_before` معطوف DEC-A4 (تعليق متعدد الأسطر يُنتج سطراً جديداً براية مطفأة).
**مثال:** `اللاعب.هاجم العدو` = `Identifier Identifier sep1+ Identifier` وكلها `SAME_LINE` ⇒ `bare_call`. لو جاء `العدو` في السطر التالي فليس `bare_call`؛ حكمه SEMI-4/`E10007` أو عبارة مستقلة.

### 1.2 جدول التوكنات المستعملة (المرجع الحقيقي)
| اسم في EBNF | `Token` | نصّه |
|---|---|---|
| `LBrace RBrace LParen RParen LBracket RBracket` | بنفس الاسم | `{ } ( ) [ ]` |
| `Comma` | `Comma` | `,` أو `،` |
| `Semi` | `Semicolon` | `;` أو `؛` |
| `Assign` | `Assign` | `=` أو `←` |
| `Eq` | `Eq` | `==` |
| `Arrow FatArrow` | `Arrow` `FatArrow` | `->` `=>` |
| `ColonColon` | `DoubleColon` | `::` |
| `Number Float StringLit Ident` | `Number(i64)` `Float(f64)` `StringLiteral(String)` `Identifier(String)` | — |
| `True False` | `True` `False` | `صحيح` `خطأ` **و`لا`** (المقيس: `keywords.insert("لا", Token::False)` — `src/lexer.rs:343`) |
| `Null Some` | `Null` `Some` | `فارغ` `بعض` |
| `Question` | `Question` | `?` |
| `Ampersand Pipe Caret Tilde Shl Shr` | بنفس الاسم | `&` `\|` `^` `~` `<<` `>>` — **بلا** `&&`/`\|\|` (DEC-F3) |
| `MutRef` | `MutRef` | `&mut` `&متحرك` `&م` |
| رؤوس الكلمات | `Function Import Var Const Let Public Struct Enum Trait ImplTrait TypeAlias For From To While If ElseIf Else Return Break Continue Print Match Switch Case Default Try Catch Throw As Not And Or Extern Unsafe Repeat Null Some EOF Illegal` | الأسماء المطبَّعة في جدول الـLexer (`:305-415`): `دالة/وظيفة` `هيكل` `نوع` `صفة/واجهة` `تطبيق` `صنف` `لكل` `من` `إلى` `طالما/بينما` `إذا` `غير إذا` `غير/وإلا` `ارجع/أعد` `اكسر` `أكمل` `اطبع` `طابق/مطابقه` `اختر` `حالة` `افتراضي` `جرب` `التقط` `كـ/ك` `ليس` `و` `او/أو` `خارجي` `عام` `استورد` … |

---

## 2. النحو

```
program        ::= item*

item           ::= use_stmt | fn_decl | struct_decl | enum_decl | trait_decl
                 | impl_block | const_decl | type_alias | extern_decl | stmt

;; ---------- الوحدة ----------
use_stmt       ::= «Import» module_path [«As» Ident] [Semi]
module_path    ::= Ident {«ColonColon» Ident}
extern_decl    ::= [«Unsafe»] «Extern» [«Extern» …] fn_decl_bodyless
fn_decl_bodyless ::= «Function» Ident '(' [param {Comma param}] ')' [ret] [Semi]

;; ---------- الدوال ----------
fn_decl        ::= [«Public»] («Function»|«عمل») Ident params ret block
params         ::= '(' [param {Comma param}] ')'                    ; القديمة (1,318/1,318 مقيس)
                 | sep1+ typed_bare_param {sep1+ typed_bare_param}   ; المختصرة [جديد] DEC-B3 — SAME_LINE إلزامي
typed_bare_param ::= Ident ':' type                                  ; النوع إلزامي؛ بلا نوع = E10016
param          ::= Ident [':' type] | «ذات» [':' type]
ret            ::= (Arrow | «As») type

;; ---------- الهياكل ----------
struct_decl    ::= («Struct»|«هياكل») Ident [generics] mixed_struct_block
mixed_struct_block ::= '{' struct_item* '}'
                     | NL INDENT struct_item* DEDENT
struct_item    ::= field_decl | fn_decl | sig
field_decl     ::= Ident ':' type [Assign expr]                     ; [جديد] قيمة افتراضية
                 | Ident Assign literal                             ; [جديد] نوع مستنتج + حرف ثابت فقط
sig            ::= «Function» Ident '(' [param {Comma param}] ')' ret   ; تصريح (لا يقبل ترويسة مختصرة)

enum_decl      ::= «Enum» Ident [generics] '{' variant {Comma variant} '}'   ; الأقواس إلزامية (LAY-5)
variant        ::= Ident [ '(' (Ident ':' type)? {Comma (Ident ':' type)} ')' ] [Assign Number]

trait_decl     ::= («Trait»|«واجهة») Ident [generics] '{' trait_item* '}'
trait_item     ::= fn_decl | sig
impl_block     ::= «ImplTrait» type [«له»|«for»]? type '{' fn_decl* '}'      ; لا ترويسة مختصرة داخله (E10005)
type_alias     ::= «TypeAlias» Ident Assign type
const_decl     ::= «Const» Ident [':' type] Assign expr [Semi]

;; ---------- الكتل (DEC-F1: ثلاث كتلات لا واحدة) ----------
stmt_block     ::= '{' stmt* '}'  |  NL INDENT stmt* DEDENT
field_block    ::= '{' field_decl {Comma field_decl} [Comma] '}'
                 | NL INDENT field_decl {NEWLINE} DEDENT
block          ::= stmt_block                                    ; الاسم الافتراضي في بقية الإنتاجات

;; ---------- العبارات ----------
stmt           ::= decl_stmt | assign_stmt | call_stmt | return_stmt
                 | if_stmt | while_stmt | for_stmt | match_stmt | switch_stmt
                 | try_stmt | break_stmt | continue_stmt | throw_stmt
                 | expr_stmt | stmt_block | Semi

decl_stmt      ::= («Var»|«Let»|«Const») Ident [':' type] Assign expr [Semi]
assign_stmt    ::= lvalue (Assign | comp_op) expr                 ; comp_op محكوم بـDEC-C2/C3
comp_op        ::= '+=' | '-=' | '*=' | '/=' | '%='               ; [محجوز — DEC-C5: لا يُفعَّل قبل برهان B]
lvalue         ::= postfix - trailing_call
call_stmt      ::= call | bare_call
call           ::= postfix '(' [args] ')'                          ; trailing_call في postfix
bare_call      ::= callee_head {sep1+ compact_arg}                 ; DEC-B1: شكل+موضع فقط، SAME_LINE
callee_head    ::= Ident { '.' Ident | '[' expr ']' } - trailing_call   ; لا ينتهي بنداء
compact_arg    ::= Number | Float | StringLit | True | False | «Null» | «Some» expr
                 | Ident {postfix_suffix}
                 | '(' expr ')' | '-' Number
                 | «Not» compact_arg                               ; بلا «و/او» وبلا bare_call داخلي
postfix_suffix ::= '.' Ident | '[' expr ']'
print_stmt     ::= «Print» ( '(' [args] ')' | expr )               ; يولّد عقدة Call بقاعدة ندء «اطبع»
return_stmt    ::= («Return»|«أعد») expr?
if_stmt        ::= «If» cond stmt_block (ElseIf cond stmt_block)* else_tail?
else_tail      ::= «Else» stmt_block | «Else» if_stmt | «وإلا» stmt_block
cond           ::= expr | '(' expr ')'                             ; الاثنتان قائمتان (999 مقابل 281 مقيس)
while_stmt     ::= («While»|«طالما») cond stmt_block
for_stmt       ::= «For» Ident («From»|«من») expr «To» expr stmt_block
                 | «For» '(' [stmt] Semi [expr] Semi [expr] ')' stmt_block
                 ; «لكل س في قائمة» مؤجَّل بنصّه — رفض بـE10020 (قرار 4)
match_stmt     ::= «Match» expr '{' arm {Comma arm} '}'            ; الأقواس إلزامية
arm            ::= pattern FatArrow (expr | stmt_block)
switch_stmt    ::= «Switch» expr '{' case* [«Default» [Semi] stmt*] '}'
case           ::= «Case» pattern [Semi] stmt*
try_stmt       ::= «Try» stmt_block «Catch» Ident stmt_block
break_stmt     ::= «Break»        continue_stmt ::= «Continue»
throw_stmt     ::= «Throw» expr
expr_stmt      ::= expr [Semi]

;; ---------- التعبيرات (أسبقية spec/02 §2.8 بلا تغيير — OP-1) ----------
expr           ::= assign_expr
assign_expr    ::= or_expr [Assign or_expr]                        ; يمين-أساسي؛ لا سلسلة
or_expr        ::= and_expr {OrTok and_expr}                        ; OrTok ::= «Or» | Pipe
and_expr       ::= eq_expr {AndTok eq_expr}                         ; AndTok ::= «And» | Ampersand
eq_expr        ::= rel_expr {('=='|'!=') rel_expr}
rel_expr       ::= add_expr {('<'|'>'|'<='|'>='|'<<'|'>>') add_expr}
add_expr       ::= mul_expr {('+'|'-') mul_expr}
mul_expr       ::= unary_expr {('*'|'/'|'%') unary_expr}
unary_expr     ::= ('!'|'-'|'&'|«Not») unary_expr | postfix
postfix        ::= primary {trailing_call | '.' Ident | '[' expr ']' | Question}
trailing_call  ::= '(' [args] ')'
primary        ::= Number | Float | StringLit | True | False | «Null» | «Some» expr
                 | Ident | '(' expr ')' | struct_lit | array_lit | dict_lit
struct_lit     ::= Ident '{' [field_init {Comma field_init}] '}'
                 | Ident NL INDENT field_init {NEWLINE} DEDENT      ; [جديد] R-LIT-1 — حسم بـINDENT لا بالاسم
field_init     ::= Ident ':' expr | Ident                           ; بلا قيمة ⇒ SEM يقرر E10011 أو الافتراضي
array_lit      ::= '[' [expr {Comma expr}] ']'
dict_lit       ::= '{' [dict_pair {Comma dict_pair}] '}'
dict_pair      ::= (StringLit|Ident) ':' expr
args           ::= expr {Comma expr}
type           ::= Ident [ '<' type {Comma type} '>' ] | '[' type ';' Number ']' | '&' type | MutRef type
generics       ::= '<' Ident {Comma Ident} '>'
pattern        ::= Ident | Literal | «Some» '(' pattern ')' | '_' | variant_pattern
variant_pattern::= Ident ['(' [pattern {Comma pattern}] ')'] | Ident '{' [Ident ':' pattern] '}'
literal        ::= Number | Float | StringLit | True | False | «Null»
```

### 2.1 لمَ كل إنتاج قابل للتنفيذ بنافذة = 1
ثلاثة مواضع فقط تحتاج قراراً أمامياً، وكلها بنظرة واحدة: `block` بعد رأس كتلة (LAY-5)، `params` المختصرة (ما دام التوكن الحالي `Ident` والسطر لم ينتهِ فهو وسيط — و`':'` يقرّر النوع)، و`bare_call` مقابل `expr_stmt` (هل بعد `Ident` فاصل intra-line ثم قيمة؟ نظرة واحدة على `peek`). **لا** `peek_nth_is(_, 2)` في أي مكان أعلاه؛ وإن ظهر أثناء التنفيذ فذلك عيب تصميم يُغلق بتضييق القاعدة (ARC-3)، لا بتوسيع النظر.

### 2.2 مواضع «السطر المنطقي» في الإنتاجات أعلاه
`NL`/`INDENT`/`DEDENT` توكنات يولّدها FLAY بحسب §3.4 و§4؛ `NEWLINE` داخل `field_block` و`struct_lit` التخطيطي يعني فاصل سطر منطقي واحد (SEMI-1)، لا فاصل فارغ (LAY-8: الأسطر الفارغة والتعليقات الصرف لا تُصدر شيئاً).

---

## 3. جدول رؤوس الكتل (DEC-F1 — البديل المحكوم لعبارة «رأس كتلة»)

لكل رأس: أي كتلة يقبل، ومن أي توكن تُغلَق، ورمز الرفض. **هذا الجدول هو قائمة مواضع `set_demand(BlockExpected)`** (DEC-A3) — لا أكثر ولا أقل.

| # | الرأس | الكتلة | الصيغ المقبولة | الإغلاق | إن لم تأتِ كتلة | نوع الكتلة | إذن FLAY |
|---|---|---|---|---|---|---|---|
| 1 | `fn_decl` بترويسة كاملة | جسد | `{` أو `NL INDENT` | `}` / `DEDENT` | `E10005` | stmt_block | نعم |
| 2 | `fn_decl_bodyless` (داخل `صفة`) | — | بلا كتلة | — | لو جاء `{` أو INDENT ⇒ `E10005` | — | **لا** |
| 3 | `struct_decl` | جسم مختلط | `{` أو `NL INDENT` | كما فوق | `E10005` | mixed_struct_block | نعم |
| 4 | `enum_decl` | أصناف | `{` **فقط** | `}` | `E10005` | — (قوائم مفصولة بفواصل) | **لا** |
| 5 | `trait_decl` | عناصر | `{` فقط | `}` | `E10005` | — | **لا** |
| 6 | `impl_block` | دوال | `{` فقط | `}` | `E10005` | — | **لا** |
| 7 | `if_stmt` بعد الشرط | ذيل | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 8 | `else_tail` (`غير` + كتلة) | ذيل | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 9 | `غير إذا` (`ElseIf`) | — الرأس هو `إذا` اللاحقة | كما في 7 | | | stmt_block | **لا على `غير`** |
| 10 | `while_stmt` بعد الشرط | جسم | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 11 | `for_stmt` بنطاق | جسم | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 12 | `for_stmt` بصيغة C | جسم | `{` **فقط** | `}` | `E10005` | stmt_block | **لا** |
| 13 | `match_stmt` | أذرع | `{` فقط | `}` | `E10005` | — | **لا** |
| 14 | `switch_stmt` | حالات | `{` فقط | `}` | `E10005` | — | **لا** |
| 15 | ذيل `حالة` داخل `اختر` | عبارات | `{` فقط (قائم) | `}` | — | stmt_block | **لا** |
| 16 | `try_stmt` | جسم | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 17 | `التقط` برأسه | جسم | `{` أو `NL INDENT` | كما فوق | `E10005` | stmt_block | نعم |
| 18 | `struct_lit` تخطيطي | حقول | `NL INDENT` أو `{` | كما فوق | `E10010` | field_block | نعم |

**الحصيلة (مطابقة للجدول حرفيّاً):** 9 رؤوس تطلب إذناً (1، 3، 7، 8، 10، 11، 16، 17، 18) مقابل 9 رؤوس **ممنوعة** من التخطيط صراحةً (2، 4، 5، 6، 9، 12، 13، 14، 15) — من 18 رأساً؛ فمواضع `set_demand` = 9 لا أكثر. هذا هو جواب «B.5: مطابقة كل إنتاج بقاعدة التخطيط»؛ وأي إنتاج لا يجد رأسه هنا لا يقبل كتلة.

---

## 4. جدول التباس عبارة/تعبير — **مغلق** (DEC-B4)

| # | الصيغة المتنازعة | القراءتان | الحسم نحوي بـ | الحكم والرمز | السطر في الـmanifest |
|---|---|---|---|---|---|
| AMB-1 | `احسب 10 20` داخل `متغير س = …` | نداء عاري / تعبيران | موضع داخل تعبير | **رفض `E10008`** (R-CALL-1؛ مقيس: يطبع **0** بدل 30 rc=0 بلا تشخيص) | 0 (المسبار P14) |
| AMB-2 | `اللاعب.هاجم العدو` في بداية سطر | نداء عاري / عبارتان | موضع عبارة + `SAME_LINE` + `sep1+` | قبول كـ`bare_call`؛ العبارة الثانية في نفس السطر ⇒ `E10007` | **0 أسطر** في موضع العبارة (جرد §4)؛ والجرد الإلزامي يجب أن يُحسب من **تدفق التوكنات** لا من نصّ |
| AMB-3 | `ترحيب` وحدها في سطر | عبارة تعبير / نداء بلا وسائط | لا فرق: نفس العقدة | القائم يبقى (مقيس P15) | قائم بلا تغيير |
| AMB-4 | `س = 1 +` ثم سطر `2` | نهاية عبارة / استمرارية | `CONT-2` (آخر توكن عامل ثنائي) | تكملة، بلا `Newline`، بلا عمود (`CONT-4`) | 992 سطراً استمرارية (مقيس) |
| AMB-5 | `س = [` ثم سطر تالٍ | — | `CONT-1` (عمق `[` > 0) | تكملة | ضمن 992 |
| AMB-6 | سطران منطقيان في سطر (`اطبع 1 اطبع 2`) | عبارة واحدة / عبارتان | SEMI-4 داخل كتل التخطيط | **`E10007`** داخل INDENT؛ داخل `{}` يبقى مسموحاً (SEMI-3) | 3 أسطر بفاصل في الوسط |
| AMB-7 | `الصحة: عدد = 100` داخل `هيكل` مقابل خارجها | حقل بقيمة / عبارة وسْم | السياق البنيوي (داخل mixed_struct_block) | داخل الهيكل: `field_decl`؛ خارجها: خطأ موضع (`E10005`)؛ **لا نظرة إضافية** | 0 استخدامات قائمة |
| AMB-8 | `لاعب` وحده في سطر | نوع في تعبير / رأس حرفية تخطيطية | `INDENT` لا اسم الرمز | بلا INDENT ⇒ تعبيرا (قائم)؛ مع INDENT ⇒ حرفية هيكل، أو `E10010` | 0 |
| AMB-9 | `} غير {` و`}` ثم كود | ذيل else / dedent زائد | `}` لا يولّد مستويات جديدة؛ `غير` تليه كتلة | يبقى قائماً بلا تغيير (LAY-7 + DEC-A6) | 185 سطراً `}`+كود، منها 86 `} غير {` |
| AMB-10 | تباعد زائد داخل `{ … }` | حشو / كتلة تخطيط | `BlockDemand` مطفأ | **لا رسالة إطلاقاً** (DEC-A3)؛ التباعد حشو | 1,956 سطراً منزاحاً (مقيس اليوم) |
| AMB-11 | `أ > 0 && ب > 0` | عطف منطقي / ثنائي متعجّل | لا تغيير: توكنان | يبقى سلوكه القائم، بلا قبول جديد ولا رفض جديد (DEC-F3) | 59 سطراً `&&` + 14 `\|\|` |
| AMB-12 | `الاسم = "أحمد"` داخل `هيكل` | حقل بنوع مستنتج / إسناد | داخل mixed_struct_block | `field_decl`؛ نوع مستنتج من حرف ثابت فقط، وإلا `E10021` | 0 |

**قاعدة الإغلاق:** ما لا يوجد في هذا الجدول ولا في §2 **مرفوض**؛ لا «يُجرَّب في التنفيذ ثم يُقرَّر». وأي بند لاحقاً يحتاج n>1 يُحذف لا أن يوسَّع النظر.

---

## 5. القواعد الإجرائية المرتبطة (مراجع سريعة)

`CONT-1` عمق `(`/`[` > 0 ⇒ لا `Newline` · `CONT-2` **سياقي**: الاستمرارية تُقرَّن بنوع السياق (حقل/ترويسة/وسيط/شرط/إسناد) لا بقائمة توكنات مسطّحة · `CONT-4` السطر المكمّل لا يُصدر `Indent` · `LAY-1..LAY-4` حساب المستويات (R2.md §1.4) · `LAY-5` جدول §3 · `LAY-6` لا خلط صيغتين في كتلة · `LAY-7` المكدّسان بـ`opened_at_depth` · `LAY-8` سطر فارغ/تعليق لا يؤثر · `SEMI-1..4` الإنهاء · `R-CALL-1` منع داخل التعبير · `R-LIT-1` الحسم بـINDENT.

---

## 6. تصنيف كل إضافة (DEC-E1 — البند E.1)

**N = نحوية (تغيّر القبول، الشجرة مطابقة) · S = دلالية (تغيّر الشجرة/النوع، سكر مُبرهَن) · B = سلوكية (تغيّر الحكم/الملكية/التنفيذ) — وB لا يفعَّل في المسار A إطلاقاً.**

| # | الإضافة | ص | الرمز/القاعدة | البرهان المطلوب | حالة |
|---|---|---|---|---|---|
| 1 | كتل التخطيط للدوال/الشروط | N | LAY-5/6 | EQ-1 + EQ-2 | معتمد ورقيّاً |
| 2 | حذف الفاصلة منقوطة | N | SEMI-1/3 | EQ-1 + EQ-2 | معتمد |
| 3 | شرط بلا أقواس `إذا/طالما` | N | cond | قائم أصلاً (999/281) | لا عمل |
| 4 | ترويسة مختصرة **مقيَّدة** | N | typed_bare_param | EQ-2 (نفس عقدة `FnDecl`) | معتمد؛ تنفيذ LOWER محظور |
| 5 | `اطبع` بلا أقواس | N | print_stmt | EQ-2 (عقدة Call) | معتمد؛ القائم 3 أسطر مرفوضة بـ«LParen» |
| 6 | حرفية هيكل بالتخطيط | N | R-LIT-1 | EQ-2 | معتمد |
| 7 | `؛` اختيارية في التصاريح/الثوابت | N | use/const/fn_bodyless | EQ-2 | معتمد |
| 8 | الأسطر الفارغة/التعليقات لا تُصدر شيئاً | N | LAY-8 | G-LAY | معتمد |
| 9 | منع Tab في بادئة التخطيط | N | E10024 | G-LAY | معتمد؛ 0 أسطر قائمة |
| 10 | توثيق LEX-1 (الواو الملتحقة) | N | §1.2 | لا شيء (توثيق) | معتمد |
| 11 | `لا` قيمة منطقية في `primary` | N | DEC-F2 | G-LEX؛ 0 أسطر قائمة | بانتظار توقيع |
| 12 | حقل بقيمة افتراضية | S | field_decl + `StructField.default_value` | EQ-2 + G-DEF + **B2 جرد** | موقوف على B2 |
| 13 | نوع مستنتج للحقل (`الدرع = صحيح`) | S | INF-4 مصغّر | G-INF + EQ-2 | موقوف |
| 14 | المرسل الضمني `هذا` | S | RCV-1..5 | **B1** (DEF-RCV-1) + EQ-3 | موقوف |
| 15 | دالة عضو داخل جسم `هيكل` | S | StructMethod قائم | EQ-3 | معتمد ورقيّاً؛ التفعيل مع 14 |
| 16 | `bare_call` في موضع عبارة | S | DEC-B1 + E10009 دلالي | EQ-2 + جرد AMB-2 | موقوف على الجرد |
| 17 | استنتاج النوع المحلي بمصدر وحيد | S | DEC-D2 | G-INF + D4 تجميد | بانتظار توقيع |
| 18 | `op=` (إسناد مركّب) | S→B | DEC-C1..C5 | برهان لا-تقييم-مزدوج + قرار OWN | **محجوز** |
| 19 | رفض الحقل المحذوف (`E10011`) | **B** | DEF-5 | جرد B2 + توقيع كل ملف | **كسر محتمل موقَّف** |
| 20 | LAY-3 خطأً لا تحذيراً | **B** | E10003 + DEC-A7 | G-LAY/recovery | معتمد على **ملفات جديدة فقط** |
| 21 | معاني AMB-2 القائمة (0 أسطر مقيسة توكنيّاً) | **B** | DEC-B1 | جرد التماسّ من تدفق التوكنات | موقوف على الجرد |
| 22 | قصر التقييم لـ`و`/`أو` | **B** | لا شيء (قرار 3) | B3 + M-8 | **خارج الصياغة** |
| 23 | دمج `&&`/`\|\|` في توكن | **B** | DEC-F3 | EQ-1 على 73 سطراً | **مرفوضة** |
| 24 | معجم مصدَر-واحد للمحرر | S | §12.4 (SPEC-R2) | lexicon-drift مفعّل من الجدول | موقوف على C3 |

**الحصيلة: N=11 · S=8 · B=5** (الأرقام المذكورة في DEC-E1). صفوف B الخمسة كلها إما **مرفوضة** أو **موقوفة على دليل وتوقيع** — لا واحد منها يُنفَّذ في المرحلة الثالثة بصلاحية فريق الصياغة.

---

## 7. المحذوف والمؤجَّل بنصّه (حتى لا يكون التعليق غموضاً)

**محذوف من المواصفة (لا إنتاج، لا رمز، لا وعد):** `block_expr`، `if_expr`، `match_expr` (تعبير)، `closure`/`lambda`، `وسائط مسماّة`، `تصريح بلا جسم في غير `صفة``، `«المرسل كقيمة يمينية»`. الحجة واحدة في كل الحالات: لا عقدة AST قائمة تُنتَج، ولا نموذج تشغيل في MIR/الملكية، والمنطقة محظورة.
**مؤجَّل بنصّه (مرفوض برسالة خاصة):** `لكل س في قائمة` ⇒ `E10020` لا «توقّعنا كلمة» (قرار 4)؛ `&&`/`||` مرادفية ⇒ لا إعلان حتى B3 (قرار 3)؛ ترويسة مختصرة بلا نوع ⇒ `E10016` (قرار 6)؛ `+=` وأخواته ⇒ `E10025`/محجوز (DEC-C5)؛ `هذا` بلا مرسِل ⇒ `E10012`؛ حقل بلا قيمة ولا افتراض ⇒ `E10011` بعد الجرد (قرار 7).

---

## 8. ما يجب على المراجِع أن يجده مغطّى

لكل سطر في §2: (١) عقدة AST مرجعية أو وسم `[جديد]`/`[محجوز]`؛ (٢) رمز رفض إن كان مقبولاً جديداً؛ (٣) رأس في §3 إن كان يحوي كتلة؛ (٤) صف في §4 إن كان قابلاً لالتباس؛ (٥) تصنيف في §6. **أي خلو في عمود واحد = بند مفتوح في `OPEN-ISSUES.md`**، لا ثغرة تُملأ في التنفيذ.
