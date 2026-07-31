# Compiler Invariants — الثوابت الشاملة

> هذه الخصائص يجب أن تبقى صحيحة **عبر جميع مراحل الترجمة**.

---

## AST Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| `Node.span` موجود دائماً | كل عقدة لها موقع في المصدر | — |
| `Node.children` قد تكون فارغة | العقد الطرفية (literals, identifiers) | — |
| `parent` pointers صالحة | كل child يشير إلى parent صحيح | Normalizer (عند desugar) |
| `Program.statements` مرتبة | نفس ترتيب المصدر | — |

## MIR Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| `block.terminator` موجود دائماً | كل Block له terminator واحد بالضبط | — |
| `block.terminator` هو آخر عنصر | الترميناتور في نهاية الـ Block | — |
| `local_id < locals.len()` | كل Local مستخدم مُعلَن | — |
| `entry < blocks.len()` | نقطة الدخول ضمن النطاق | Canonicalize (قد يغير entry) |
| `param_count <= locals.len()` | عدد المعاملات <= العدد الكلي للـ locals | — |
| `block.id == index in blocks` | الـ IDs متجاورة من 0..n-1 | — |
| `block.id` فريد | لا يوجد ID مكرر | — |

## SSA Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| كل Local يُعرف مرة واحدة | Static single assignment | Copy Propagation (قد ينشر التعريفات) |
| φ functions في dominance frontiers | Phi توضع في النقاط الصحيحة | DCE |
| كل use يسيطر عليها def | الاستخدام بعد التعريف في الـ dominance tree | GVN |

## CFG Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| كل target terminator يشير إلى Block موجود | لا حواف مكسورة | — |
| الـ entry block قابل للوصول من نفسه | Trivially | — |
| كل Block واصل (Reachable) من entry | الوصولية | — |
| لا توجد حلقة بدون header | كل loop له block مسيطر | Canonicalize |

## Ownership Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| لا Use-after-move | المتغير المنقول لا يُستخدم بعد النقل | — |
| لا Double-free | كل Local يُحرر مرة واحدة | — |
| Borrow لا يعيش أكثر من owner | زمن الـ Borrow <= زمن الـ Owner | — |
| Mutable borrow واحد فقط | لا يوجد two mutable borrows لنفس القيمة | — |

## Optimization Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| `x = y; use(x)` → `use(y)` | Copy propagation يحافظ على المعنى | — |
| `2 + 3` → `5` | Constant folding يحافظ على المعنى | — |
| Loop-invariant code خارج الحلقة | LICM ينقل ولا يغير القيمة | — |
| GVN: نفس القيمة → نفس الرقم | Value numbering متسق | Constant folding (يغير القيم) |

## Semantic Analysis Invariants

| الثابت | الشرح | يُكسر بواسطة |
|--------|-------|-------------|
| INV-12: `Pending buffers` تُفرَغ قبل `analysis` | الـ pending buffers موجودة فقط قبل registration. بعد flush إلى SemanticArena يجب أن تكون `pending_structs.is_empty()`. لا يُسمح بالكتابة في الـ pending buffers أثناء التحليل. | أي كود يكتب في `pending_structs` بعد `analyze_with_arena` |
| INV-13: Registration Queues are Ephemeral | أي `Pending*` (مثل `pending_structs`, `pending_functions`) هي قناة نقل مؤقتة (Registration Queue)، وليست مخزناً (Storage) ولا مصدر حقيقة (SSOT). لا يجوز: (1) القراءة منها أثناء التحليل إذا Arena موجودة، (2) استخدامها كمصدر للاستعلامات الدائمة، (3) البقاء بعد flush. وجود عناصر بعد انتهاء مرحلة التسجيل يُعتبر Bug. | أي كود يعامل `pending_*` كمخزن دائم بدل Registration Queue |
