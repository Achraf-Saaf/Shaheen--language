# خطة تنفيذ G1 + G2 — Generic Context Propagation + Semantic Registration

**الحالة:** مقترحة للاعتماد — لا تعديل حتى موافقة المدير. لا parser، لا T1/T2، لا GAP4.
**مبنيًا على:** G0 ✅ (REPORT_G0.md) + قرار المعمارية.

---

## 0) تأكيد حقيقة الأنبوبة (إثبات الوصول)

القراءة المباشرة تثبت أن `visit_impl_declaration` **مُستدعَى فعليًا**:

1. `convert_program_with_resolver` (convert.rs:32) → pass1 لكل statement (convert.rs:40-42) +
   pass2 (convert.rs:43-55): كل `StructStatement` ذي `methods` يُنشئ `Node::ImplDeclaration`
   ويُدفع في `Program.statements` (convert.rs:52).
2. `semantic_arena::analyze` (semantic_arena.rs:985) → `visit_node(root)` (Program) →
   `visit_program` (semantic_arena.rs:3421-3425) يمر على الـstatements فيصل للـImplDeclaration.
3. الـdispatch: trait `ArenaVisitor` في arena_visitor.rs:118 يطابق `Node::ImplDeclaration`
   → `visit_impl_declaration` وهو overridden في semantic_arena.rs:4005.

→ **خلاصة:** العقدة موجودة والـvisitor يصل. الفجوة الحقيقية: التسجيل الـcanonical داخل
الـvisitor لا يحدث (الفرع الوحيد للتسجيل مشروط بـ`trait_name` — L4067). نقف فوق خطأ G0/القراءة السابقة التي رصدت `[Struct, Fn, Fn]` — الأنبوبة الحالية بالمصدر أعلاه تولّد
`[StructDeclaration, ImplDeclaration, FunctionDeclaration]`. سنثبّت هذا بعقد assertion في خطوة التحقق (بند 6.-0).

---

## 1) PROOF #1: منين ناخذوا `StructStatement.generics`

| الموقع | الدور |
|---|---|
| ast.rs:1130-1139 | `StructStatement { name, fields, methods, type_params: Vec<TypeParameter>, ... }` — الـowner+type_params موجودان |
| parser.rs:2626 (`parse_struct_statement`) | يبني `type_params` من `parse_type_params_list` (parser.rs ~2639) |
| convert.rs:190-201 | **نموذج التحويل المرجعي**: `s.type_params → Vec<NodeId>` من `Node::GenericParam` (مع bounds وconst) — مُستعمل فعلًا لـ`StructDeclaration` عند convert.rs:202 |

→ مصدر الحقيقة الوحيد: `s.type_params` داخل الفرع `StructStatement` (convert.rs:45 ‎في pass2).
لا نقرأ من الـparser ولا نلمسه — نقرأ من بنية الـAST `s.type_params`.

---

## 2) PROOF #2: كيف تتنسخ إلى `ImplDeclaration.generics`

**التعديل الوحيد في G1 (ملف واحد: convert.rs):**
- استخراج تحويل convert.rs:190-201 إلى helper:
  `fn convert_type_params(type_params: &[crate::ast::TypeParameter], arena, pool, spans, resolver) -> Vec<NodeId>`
- في convert.rs:52 (pass2) استبدال `generics: Vec::new()` بـ`convert_type_params(&s.type_params, ...)`.
- (الفرع convert.rs:181-202 يبقى كما هو ويستعمل نفس الـhelper — لا تكرار.)

النتيجة (invariant G1):
```
ImplDeclaration(
    type_name = Identifier(قائمة),
    generics  = [GenericParam(ت)],     ← من StructStatement.type_params
    methods   = [FunctionDeclaration(م)],
)
```
لا يُلمس أي شيء في `convert_stmt` الفرع `StructMethod` لهذا الغرض (انظر Proof #3).

---

## 3) PROOF #3: كيف تتعامل `StructMethod → FunctionDeclaration` مع generic context

القرار المعماري: **معاملات struct تُمتَلك على مستوى الـImplDeclaration وليس على الطريقة.**
- الطريقة تحمل `generics: Vec::new()` في عقدتها (convert.rs:343-372) — وهذا **صحيح** لأنها متغيرات الـstruct وليست متغيرات method.
- الـcontext يُمدّ للطريقة عبر `type_param_stack` في `visit_impl_declaration`:
  `generics → impl_type_params → self.type_param_stack.push(...)` (semantic_arena.rs:4024-4035)
  ثم يُزيار body الطريقة (semantic_arena.rs:4056-4058) — فترى `ت` منذ G1.
- T1 لا يحتاج generics على الطريقة: `is_generic_struct = semantic.lookup_generic_struct_legacy(&struct_name)` (arena_to_mir.rs:907) — تعتمد على تسجيل الـstruct (semantic_arena.rs:2241/3703) لا على generics الطريقة؛ فيسجّل template بمفتاح `"قائمة#م"` (arena_to_mir.rs:912-930).

→ «الطريقة لا تظهر non-generic معزولة»: أصبحت داخل scope عام via الـimpl generics.

---

## 4) PROOF #4: الـcanonicalization — سلطة واحدة

**الوضع الحالي (الانفكاك):**
| الموقع | السلوك الحالي |
|---|---|
| trait_checker.rs:74 `normalize_arabic_name` | ه→ة (السلطة المرجوة) — تستعمل في checkpoint/trait paths |
| arena_to_mir.rs:2259 (`register_impl_methods`) | `raw.replace('ه','ة')` — **نسخة يدوية ثانية** |
| semantic_arena.rs:5179 (Path B) | مفتاح من `pool_str` الخام: `"قائمة#م"` |
| arena_to_mir.rs:912 (T1 template) | `"قائمة#م"` من الخام (GAP1 contract مكتوب في التعليق L893-898) |
| ast_to_mir.rs:402 (legacy transpile) | ه→ة نسخة ثالثة (خارج نطاق الـarena pipeline) |

**قرار السلطة الواحدة** (تتبع اتفاق GAP1 في arena_to_mir.rs:893-898 الذي يرفض إعادة الكتابة على مستوى template):
- السلطة: **الخام كما في الـInternPool** (المصدر اللفظي). `normalize_arabic_name` لا يُطبَّق على
  مفاتيح الـcanonical في مسار الـarena لأن الـstruct_name يُقرأ من `pool_str` في كل المواضع
  (visit_struct_declaration، Path B، T1) بنفس الخيط — متطابقة تلقائيًا.
- **إصلاح G2 واحد:** استبدال النسخة اليدوية في `register_impl_methods` (arena_to_mir.rs:2259)
  بقراءة الخام مباشرة (نفس نمط arena_to_mir.rs:890 — `sym_str` بلا rewrite).
  هذا يلوّن «قائمة»/«قائمه» بسلوك واحد عبر كل مفاتيح الـarena: registration = lookup = template.
- إزالة أي rewrite يدوي ثانٍ داخل نطاق مسار الـarena (سنمسح فقط `register_impl_methods`).

---

## 5) PROOF #5: `visit_impl_declaration` والتسجيل

**التعديل في G2 (ملف واحد: semantic_arena.rs) — داخل `visit_impl_declaration`:**
حيث `trait_name` = `None` (impl inline للأساليب — حالة GAP1) نقوم بتسجيل الهوية الـcanonical
لكل method بنفس نمط فرع الـtrait الموجود عند L4067-4086 لكن **بالمفتاح الـcanonical**:

```rust
if let Some(struct_sym_id) = match arena.get(type_name) { Node::Identifier { name, .. } => Some(*name), _ => None } {
    if trait_name.is_none() {  // inline struct methods (GAP1)
        let struct_name_str = self.pool_str(struct_sym_id).to_string();
        if self.lookup_generic_struct_legacy(&struct_name_str).is_some() ||
           !struct_name_str.is_empty() {
            for &m in methods {
                if let Node::FunctionDeclaration { name: msym, .. } = arena.get(m) {
                    let method_key = format!("{}#{}", struct_name_str, self.pool_str(*msym));
                    self.symbols.register(method_key, SymbolKind::Function, None); // idempotent
                }
            }
        }
    }
    // فرع الـtrait الحالي يُترك كما هو دون تغيير.
}
```
- `symbols.register` idempotent (INV-MD9) — أمان ضد الـre-visit.
- إثبات الإيصال إلى التسجيل: بعد هذا التعديل، `Path B` (تحت) يسترجع `function_id`, والتسجيل
  نفسه قابل للحسم بالتحقق (بند 6.-1).

---

## 6) PROOF #6: `function_id` يرجع `Some` في Path B

بعد (5):
1. `Path B` (semantic_arena.rs:5169-5201): `obj_tid` مُسجَّل، `struct_type_args` فيه
   `{TypeId: ["عدد"]}` (من P1-B)، `node_types[object] = Struct(قائمة, [])`،
   `has_generic_struct_legacy("قائمة")` true (semantic_arena.rs:2248/3703).
2. `method_key = "قائمة#م"` (semantic_arena.rs:5179، من الخام — يطابق مفتاح التسجيل في (5)).
3. `symbols.lookup("قائمة#م", Function, None)` → **Some** → `instantiation_requests.push(...)`
   (semantic_arena.rs:5161-5162/5191-5192).
4. T1 يجد الـtemplate `"قائمة#م"` (arena_to_mir.rs:912-930, موجود أصلًا وبه comment GAP1)
   → Phase-5 ينتج `قائمة#م__<encoding>` — مطابقة تضمنها اختبارات GAP1 الموجودة
   (arena_to_mir.rs:8264-8273، 8283-8311، 8362-8385، 8399+).

**لماذا لا يشتغل اليوم:** `symbols` لا يحوي `"قائمة#م"` لأنه لا يوجد تسجيل (الفرع L4067
مشروط بـ`trait_name`)، والدليل التجريبي السابق: `function_id=None` + أخطاء T1
(`No generic template found for: قائمه#م`).

---

## 7) حدود صارمة (boundaries)

| الممنوع | السبب |
|---|---|
| لا تعديل parser.rs | حفاظًا على قرار G0 (الـroot cause ليس parser) |
| لا تعديل arena_to_mir.rs:888-939 (T1 templates) | مجمّد (milestone) — جاهز أصلاً (comment GAP1) |
| لا تعديل T2 / Phase-3/5 منطق الوحدة | مجمّد |
| لا GAP4 (substitution داخل body) | `body-with-ت` إن ترتب عنه ICE/failure بعد G1/G2 ⇒ فتح جديد باسم GAP4 |
| لا commit بدون موافقة المدير | — |
| لا «cleanup تسويقي» خارج الـcanonical في مسار الـarena | `ast_to_mir.rs:402` خارج pipeline الـarena — يُدوَّن فقط |

---

## 8) أوامر التحقق (بعد في G1 ثم G2)

0. **عقد الأنبوبة (assertion test جديد في arena_to_mir::tests):** التحليل لمصدر
   `هيكل قائمة<ت> { متغير عنصر: ت; دالة م(ذات)->عدد { ارجع 7 } }` يجب أن ينتج
   `Program.statements` يحتوي `ImplDeclaration { generics = [GenericParam(ت)] }` —
   أي أن العقدة والـgenerics وصلت للـarena.
1. **الهوية:** بعد `semantic.analyze`، `semantic.symbols.lookup("قائمة#م", Function, None)` = Some.
2. **Templates:** بعد `generate_mir`، `a2m.generic_method_templates` غير فارغ ويحوي `"قائمة#م"`.
3. **function_id:** لا أخطاء `تعذر حل الدالة العامة` في `errors`.
4. **dispatch concrete:** `fns` يحوي `قائمة#م__<encoding(عدد)>` (الاختبارات الـ5 الموجودة — تسير أخضر).
5. **instances مختلفة:** `قائمة<عدد>` و`قائمة<نص>` → معرّفان مختلفان (مغطى باختبارات موجودة).
6. **body-with-ت:** اختبار إضافي `دالة م(ذات, ق: ت) -> ت { ارجع ق }` في `main` → إما يشتغل،
   أو يفشل ⇒ **يُوسَم GAP4** لا GAP1.
7. `cargo build --lib` بلا أخطاء + الاختبارات: `--test-threads=1` وبقية regression بالأدوار المعتادة.

---

## 9) Naming

- G1: `convert_type_params` (helper داخل convert.rs) + استعماله في pass2.
- G2: تسجيل الهوية في `visit_impl_declaration` (فرع `trait_name.is_none()`) + إزالة rewrite
  اليدوي في `arena_to_mir.rs:2259`.
- كل تعديل في ملفه: **G1 = convert.rs فقط؛ G2 = semantic_arena.rs + سطر واحد في arena_to_mir.rs.**