# تقرير G0 — إثبات الـAST Ownership Contract (GAP1)

**الحالة:** تحقيق فقط — لا تعديل، لا commit. توجيه المدير محترم (لا فتح P1 على parser).
**منهج G0 المنجز:** G0.1→G0.6 مغطاة بالقراءة؛ وبما أنه أُثبت أن الهيكل محلّل أصلًا يحافظ
على الـowner، استُبدلت فرضية «فقدان owner» باكتشافها الفعلي: فقدان معاملات struct +
قصور التسجيل السيمنطي للـcanonical method.

---

## 1) الـReport بالقالب المطلوب

```
SOURCE
هيكل قائمة<ت> {
    متغير عنصر: ت
    دالة م(ذات) -> عدد { ارجع 7 }
}

↓

[A] parser function: parser.rs:2626 (parse_struct_statement)
    • type_params = [ت]           (parse_type_params_list @ parser.rs:2639)
    • methods      = [StructMethod م]   (parser.rs:2663-2702)
    => StructStatement { name: قائمه, type_params:[ت], methods:[م] }   // owner محفوظ

↓

[B] normalizer   : normalizer.rs:315
    => StructStatement { methods:[StructMethod م] }   // يحافظ على .methods — بلا إسقاط

↓

[C] convert — FILE: convert.rs (المسار الأركيافي النشط)
    C1. convert_stmt(StructStatement) → StructDeclaration { name: قائمه, generics:[ت] }
                                                         (convert.rs:202)
    C2. convert_stmt(StructMethod) → FunctionDeclaration {
            name: م,
            params: [ذات + clean params],
            return_type,
            generics: Vec::new()            // ★ placeholder: الطريقة بلا معاملات
        }                                    (convert.rs:343-372)
    C3. pass2 (convert.rs:43-55):
            stmt_ids.push(ImplDeclaration {
                type_name: Identifier(قائمه),
                generics: Vec::new(),       // ★ MAIN LOSS → معامل struct مُسقط عن الـimpl
                methods: [FunctionDeclaration م],
            })

        → العقدة النهائية:
            StructDeclaration  { name: قائمه, generics:[ت] }
            ImplDeclaration    { type_name: قائمه, generics:[], methods:[م] }   ← gap

↓

[D] semantic_arena — الإدخال: visit_impl_declaration (semantic_arena.rs:4005)
    • لا سجّل canonical #قائمه#م (لا register_function للـmethod) → Path B: function_id=None
    • generics فارغ عند الـimpl → لا current_impl_self مدرج → struct_type_args لا يربط
    → لا instantiation_request(Function|‏قائمة#م) يفوز
    • pre_register_functions (semantic_arena.rs:569): يتخطى الـgeneric (لا تنطبق على الطرق)

↓

الحالي semantic consumer: ArenaToMir.register_impl_methods — arena_to_mir.rs:2254
    • нормализuje ه→ة (normalize_arabic_name) حتى يجد #قائمة#م (مفكك)
    • لا generic_method_templates أصلاً لأن الـimpl generics فارغ
    → GAP1 لا يصل إلى T1/T2

↓

proposed minimal seam (لا يُنفَّذ إلا بعد موافقة المدير — غير ملموس بعد)
    • convert.rs:52        : ImplDeclaration.generics ← convert(struct.type_params)
    • convert.rs:372       : FunctionDeclaration.generics ← param (يبقي معلومات الطريقة)
    • semantic visit_impl  : تسجيل canonical method (register_function("ن#م"))
                             رابطًا current_impl_self وقابِ لـstruct_type_args
    • (لا لمس T1/T2 حتى الآن)
```

---

## 2) النتيجة القاطعة للجذر

- **الـowner ليس مفقودًا:** `StructStatement.methods` و`type_params` محفوظان عبر
  parser→normalizer→convert (C1/C2/C3). لا «برنامج-level FunctionDeclaration بلا owner»
  — بل يوجد `ImplDeclaration` حقيقي يحوي الطريقة (البند 43-55).
- **الخسارة الحقيقية الفعلية:** معاملات struct تُسقط في العقدة المركبة في `convert.rs:52`
  (`generics: Vec::new()`)، وطريقة الترجمة تحمل `generics: Vec::new()` (L372) — فهي «generic»
  للـsemantic فيُتجاوز؛ وvisit_impl لا يسجّل canonical، فلا يصل Path B لـfunction_id.
- **الانفكاك:** `register_impl_methods` (arena_to_mir:2254) يعيد كتابة ه→ة ليطابق
  «قائمة»، بينما عقدة الـimpl تحمل «قائمه» حرفيًا — تعارض طريقين حول canonical الاسم
  (عقد GAP1 تتطلب canonical واحدًا everywhere).

## 3) ما يتبع (بانتظار موافقتك — لا تنفيذ)
بناءً على التوجيه: G1 الـownership يكون إعادة توحيد الاسم canonical + نقل معاملات struct
إلى الـimpl المركّب، ثم G2 توصيل التسجيل السيمنطي؛ بعدها يعود G3 لمشكلة literal
(تبقى منفصلة: problem B). لم تُلمس كتب العمل (T1/T2) ولا parser.