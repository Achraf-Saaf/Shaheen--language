# RFC-101 — Monomorphization for ArenaToMir

**الحالة:** Draft (قيد المراجعة)
**الأولوية:** High — شرط أساسي لـ C5 (حذف AstToMir)
**التبعية:** C4 (منجز)، C6/C7 (منجز)
**التنفيذ المقترح:** 3-5 أيام عمل

---

## 1. Motivation

بدون monomorphization، لا يمكن للمسار الجديد (Arena path) التعامل مع الكود العام (generics). هذا يمنع:

- **Self-hosting:** مترجم شاهين مكتوب بشاهين ويستخدم `قائمة<T>` و `ربما<T>` وغيرها من الأنواع العامة
- **كل كود Standard Library:** `قائمة` و `ربما` و `قاموس` كلها أنواع عامة
- **حذف AstToMir (C5):** المسار القديم هو الوحيد القادر على التعامل مع الـ generics حاليًا

### 1.1 ما هو Monomorphization؟

المترجم حين يواجه كودًا عامًا مثل:

```
دالة اطبع<T>(س: T) {
    اطبع(س)
}
```

ثم يُستدعى بـ `اطبع<عدد>(5)` و `اطبع<نص>("سلام")`، ينتج نسختين منفصلتين:

```
اطبع__عدد(س: عدد) { ... }
اطبع__نص(س: نص) { ... }
```

هذه العملية تسمى **Monomorphization** وهي مسار إجباري للمترجمات التي تولد كودًا أصليًا (native code generators).

---

## 2. Gap Analysis

| المكون | AstToMir (قديم) | ArenaToMir (جديد) |
|--------|-----------------|-------------------|
| **تسجيل الأنواع العامة** | `init_instantiated_types` — يستقبل HashMap مترجمة من `semantic.rs` | **مفقود** — `StructLiteral` يستخدم `lookup_by_name` فقط |
| **تسجيل الدوال العامة** | `generic_functions` + `generic_methods` — تخزن AST templates | **مفقود** — لا مخزن للـ templates |
| **تتبع الاستدعاءات العامة** | `required_instantiations` — يُملأ أثناء semantic analysis | **مفقود** — `SemanticArena.analysis` لا يتتبع generics في زيارات الـ visitors |
| **4-pass pipeline** | تمريرات 4 لمعالجة التخصصات | **موجود فقط 2** (تسجيل + خفض) |
| **نظام استبدال الأنواع** | `specialize_type` + `substitute_type_params` + `substitute_type_vars` (3 دوال) | **مفقود بالكامل** |
| **Mangling** | `func_name__x64ax639x62f` (تشفير النوع) | **مفقود** |
| **إعادة كتابة الاستدعاءات** | `CallExpression`: يبحث في `generic_functions` ويولد اسمًا مخصصًا | **مفقود** — يستخدم الاسم الخام (raw) |
| **هيكلة Struct Literals العامة** | يبحث في `instantiated_struct_types` عن `زوج<عدد, نص>` | **مفقود** — يقع في `number_type()` إذا لم يجد الاسم |

---

## 3. Architecture

### 3.1 Data Flow

```
SemanticArena.analyze()
    │
    ├── يهمل _generics في visitors ← يجب إصلاحه
    │
    ▼
SemanticArena (بعد الإصلاح)
    │
    ├── named_types: HashMap<SymbolId, TypeId> ← يتضمن الأنواع العامة (مثل `قائمة<عدد>`)
    ├── generic_structs: HashMap<String, Vec<GenericParamInfo>> ← موجود
    ├── generic_functions: HashMap<String, Vec<GenericParamInfo>> ← موجود
    ├── instantiation_tracker ← جديد: يسجل (function, concrete_types)
    │
    ▼
ArenaToMir.generate_mir()
    │
    ├── Phase 1: تسجيل الأنواع ← موجود
    ├── Phase 2: تسجيل الدوال ← موجود (يتجاهل العامة)
    ├── Phase 3: جمع required_instantiations ← جديد
    ├── Phase 4: معالجة الدوال غير العامة ← موجود
    ├── Phase 5: Monomorphization ← جديد
    │
    ▼
MirFunction[]
```

### 3.2 New Data Structures in ArenaToMir

```rust
/// AST template for a generic function, saved for later specialization.
struct GenericFnTemplate {
    func_node: NodeId,
    type_params: Vec<GenericParamInfo>,
}

/// Same for generic methods.
struct GenericMethodTemplate {
    struct_name: SymbolId,
    func_name: SymbolId,
    func_node: NodeId,
    type_params: Vec<GenericParamInfo>,
}

/// Concrete type arguments that monomorphize one function.
struct RequiredInstantiation {
    /// Base function name (e.g., "اطبع" or "قائمة#اضف")
    fn_key: String,
    /// Concrete type arguments (e.g., [عدد])
    concrete_types: Vec<ShahinType>,
}

// New fields on ArenaToMir:
generic_fn_templates: HashMap<String, GenericFnTemplate>,
generic_method_templates: HashMap<String, GenericMethodTemplate>,
required_instantiations: Vec<RequiredInstantiation>,
specialized_names: HashMap<(String, Vec<TypeId>), String>,
current_type_mapping: HashMap<String, ShahinType>,  // for current specialization
```

---

## 4. Implementation Plan

### Phase A: SemanticArena — تسجيل الأنواع العامة في Visitors

**الهدف:** جعل `SemanticArena.analyze()` يتعرف على الـ generics ويسجلها.

**الخطوات:**

1. **`visit_struct_declaration` (سطر 1394):** تفعيل `_generics` المهمل. تسجيل struct كـ `ArenaTypeKind::Generic(name, param_ids)` إذا كان له type params. تحديث `register_generic_struct_legacy` في نفس الوقت.

2. **`visit_function_declaration` (سطر 1317):** تفعيل `_generics`. تخزين generic params في `generic_functions` arena registry. تسجيل الدالة في `function_registry` فقط إذا كانت غير عامة (لا تزال تُسجل parameter types كـ `TypeVar` للمعاملات العامة).

3. **`visit_enum_declaration` (سطر 1425):** تفعيل `_generics` للـ enums العامة. تسجيل enum كـ `ArenaTypeKind::Generic`.

4. **`visit_struct_literal` (سطر 2041):** إضافة التحقق من وجود `<` في اسم الـ struct. إذا كان الاسم عامًا (مثل `زوج<عدد, نص>`)، تسجيله في `named_types` مع أنواعه الفرعية (إنشاء `ArenaTypeKind::Struct` أو `ArenaTypeKind::Generic` حسب الحالة).

5. **`visit_call_expression`:** إضافة تسجيل الـ `instantiation` (أي استدعاء لدالة عامة يمرر أنواعًا). هذه هي البذرة التي تنمو منها `required_instantiations`.

**مخرجات النجاح:**
- `named_types` تحتوي على أنotypes عامة كاملة (مثل `زوج<عدد, نص>`)
- `generic_structs` و `generic_functions` مملوءة بالبيانات الصحيحة
- `visit_function_declaration` تعرف الفرق بين الدوال العامة وغير العامة
- اختبارات الـ semantic analysis تتضمن أنواعًا عامة

### Phase B: SemanticArena — تتبع الاستدعاءات العامة

**الهدف:** تسجيل كل استدعاء لدالة عامة مع أنواع المعاملات الفعلية.

**الخطوات:**

1. **إضافة `instantiation_requests: Vec<(String, Vec<ShahinType>)>` إلى SemanticArena** (أو إعادة استخدام `type_param_stack` المهجور).
2. **في `visit_call_expression`:** إذا كان اسم الدالة موجودًا في `generic_functions`، تسجيل `(fn_name, inferred_types)`.
3. **إنشاء `get_required_instantiations_arena()`** — نفس توقيع `SemanticAnalyzer.get_required_instantiations_snapshot()` لكن من Arena.
4. **إنشاء `get_instantiated_struct_types_arena()`** — بناء الخريطة من `named_types`.

**مخرجات النجاح:**
- `instantiation_requests` تحتوي على نفس البيانات التي كان ينتجها `SemanticAnalyzer.required_instantiations`
- استدعاءات الدوال العامة تُسجل بشكل صحيح

### Phase C: ArenaToMir — 5-Pass Pipeline

**الهدف:** تحويل ArenaToMir من 2-pass إلى 5-pass pipeline.

**الخطوات:**

1. **إضافة الحقول الجديدة:** `generic_fn_templates`, `generic_method_templates`, `required_instantiations`, `specialized_names`, `current_type_mapping`, `instantiated_struct_types_map` إلى `ArenaToMir`.
2. **Phase 1 (تسجيل الأنواع):** موجود — لا تغيير.
3. **Phase 2 (تسجيل الدوال):** عندما نجد `FunctionLiteral` مع `type_params.length > 0`، نخزنه في `generic_fn_templates` بدلاً من خفضه فورًا. نفس الشيء للـ `StructMethod`.
4. **Phase 3 (جمع required instantiations):** جديد. نقرأ `instantiation_requests` من SemanticArena ونبني `required_instantiations` و `specialized_names`.
5. **Phase 4 (خفض الدوال غير العامة):** موجود — لا تغيير (فقط تجاهل الدوال العامة).
6. **Phase 5 (Monomorphization):** جديد. نمر على `required_instantiations`، نبحث عن القالب المناسب، نضبط `current_type_mapping`، نخفض الدالة بالنظام القديم `lower_function` مع تعديل أسماء `TypeVar`.

**مخرجات النجاح:**
- pipeline مكون من 5 مراحل
- الدوال العامة والخاصة غير المُخصصة لا تُخفض حتى المرحلة 5
- `specialized_names` تحتوي على جميع الأسماء المطلوبة

### Phase D: ArenaToMir — نظام استبدال الأنواع

**الهدف:** كتابة `specialize_type_in_arena` التي تستبدل `TypeVar` و `Generic` بالأنواع الفعلية.

**الخطوات:**

1. **إنشاء `specialize_type_for_arena(arena: &Arena<Node>, semantic: &SemanticArena, type_id: TypeId, mapping: &HashMap<String, ShahinType>) -> TypeId`** — تقوم بالآتي:
   - إذا كان `ArenaTypeKind::TypeVar(var_id)`: تبحث عن `var_id` في `current_type_mapping` وتُرجع الـ `TypeId` المقابل
   - إذا كان `ArenaTypeKind::Struct(name, fields)`: تستبدل أنواع الحقول recursively
   - إذا كان `ArenaTypeKind::Generic(name, params)`: تستبدل الـ params
   - إذا كان `ArenaTypeKind::Ref(inner, mut)`: تستبدل `inner`

2. **ربط `specialize_type_for_arena` مع `current_type_mapping`** — عند بدء تخصص جديد، نملأ الـ mapping من `GenericParamInfo.name` → concrete `ShahinType`.

**مخرجات النجاح:**
- `specialize_type_for_arena` تستبدل جميع `TypeVar` في أي نوع مركب
- النوع الناتج مسجل في `type_context` (عبر `mir_type_id_of` أو `type_context.intern_type`) لاستخدامه في MIR

### Phase E: ArenaToMir — خفض الدوال المخصصة

**الهدف:** توليد MIR حقيقي للدوال المخصصة بأسمائها المعاد تسميتها.

**الخطوات:**

1. **`lower_specialized_function`:**
   - تبحث عن الدالة في `generic_fn_templates`
   - تضبط `self.current_type_mapping` حسب concrete types
   - تستدعي `self.lower_function(func_node, func_name_mangled)`
   - تنظف `self.current_type_mapping` بعد العودة

2. **`lower_specialized_method`:**
   - نفس النمط مع `generic_method_templates`
   - الاسم المخلوط: `StructName#method__type1_type2`

3. **توليد الاسم المخلوط:**
   - `fn_name__type1_type2` للدوال العامة
   - `StructName#method__type1_type2` للـ methods العامة
   - ترميز الأنواع: `عدد` → `ad`, `نص` → `ns`, `صحيح` → `sh`, `عائم` → `am`, `منطق` → `mn`

**مخرجات النجاح:**
- يتم توليد دوال MIR بأسماء مخلوطة مثل `اطبع__ad` و `قائمة#اضف__ns`
- `specialized_names` تحتوي على جميع الأسماء المُولّدة

### Phase F: ArenaToMir — إعادة كتابة الاستدعاءات

**الهدف:** جعل `CallExpression` في ArenaToMir يكتشف استدعاءات الدوال العامة ويولد الاسم المخلوط.

**الخطوات:**

1. **في `lower_expression` → `Node::CallExpression` (سطر 1289):**
   - بعد استخراج `fn_name`، تحقق مما إذا كان في `generic_fn_templates`
   - إذا كان عامًا، استنتج الأنواع الفعلية من وسائط الاستدعاء
   - ابحث عن الاسم المخلوط في `specialized_names`
   - استخدم الاسم المخلوط في `Operand::Constant(Constant::String(name_mangled))`

2. **في `Node::StructLiteral` (سطر 1231):**
   - تحقق مما إذا كان اسم الـ struct يحتوي على `<`
   - إذا كان عامًا، ابحث في `instantiated_struct_types_map` (التي بُنيت من Arena)
   - استخدم الأنواع الفعلية للحقول

**مخرجات النجاح:**
- استدعاء `ضح<عدد>(5)` يُحوّل إلى استدعاء `ضح__ad` → ينتقل إلى الدالة المخصصة
- `زوج{س: 5, ص: "سلام"}` يستخدم الأنواع الصحيحة

---

## 5. Dependency Analysis

```
RFC-101
    │
    ├── Phase A (SemanticArena: تسجيل generics في visitors)
    │     └── لا تبعيات
    │
    ├── Phase B (SemanticArena: تتبع الاستدعاءات)
    │     └── يعتمد على: Phase A
    │
    ├── Phase C (ArenaToMir: 5-pass pipeline)
    │     └── يعتمد على: Phase A, Phase B
    │
    ├── Phase D (ArenaToMir: نظام استبدال الأنواع)
    │     └── يعتمد على: Phase A, Phase C
    │
    ├── Phase E (ArenaToMir: خفض الدوال المخصصة)
    │     └── يعتمد على: Phase C, Phase D
    │
    └── Phase F (ArenaToMir: إعادة كتابة الاستدعاءات)
          └── يعتمد على: Phase B, Phase C, Phase D, Phase E
```

**مسار التنفيذ الحرج:** A → B → C → D → E → F (تسلسلي، لا يمكن الموازاة)

### التبعيات العكسية (ما يُمكّنه هذا RFC)

```
RFC-101 يُمكّن:
    ├── C5: حذف AstToMir (بعد إكمال Closures + Match أيضاً)
    ├── Self-hosting: المترجم قادر على ترجمة نفسه
    └── Standard Library: `قائمة<T>` و `ربما<T>` تعمل في Arena path
```

---

## 6. Risk Register

| الخطر | المستوى | Mitigation |
|-------|---------|------------|
| `SemanticArena.visit_function_declaration` يغير سلوك الدوال غير العامة | **High** | عزل التغيير خلف `if type_params.len() > 0`، لا تؤثر على الدوال غير العامة |
| `specialize_type_for_arena` حلقة لا نهائية (recursive type مع Self) | **Medium** | حد أقصى للعمق (16)، كشف الحلقات عبر HashSet<TypeId> |
| `current_type_mapping` يتسرب بين استدعاءات متداخلة | **Medium** | حفظ/استعادة الـ mapping: `let old = std::mem::replace(&mut self.current_type_mapping, new)` |
| الـ mangling ينتج أسماء متكررة | **Low** | `specialized_names` تضمن uniqueness؛ أي اسم موجود يعيد استخدامه |
| مستودع `generic_structs` في Arena به بيانات قديمة | **Low** | `HashSet<TypeId>` يمنع التسجيل المتكرر |

---

## 7. Exit Criteria

| المعيار | القياس |
|---------|--------|
| Phase A: visitors تسجل `_generics` | لا توجد متغيرات `_generics` مهملة في visitors |
| Phase B: `instantiation_requests` مملوءة | بعد تحليل برنامج باستخدام `قائمة<T>`، تحتوي على طلبات التخصص |
| Phase C: pipeline 5 مراحل | `ArenaToMir.generate_mir` تنفذ 5 مراحل متسلسلة |
| Phase D: specialize_type تعمل | `TypeVar` يُستبدل بـ `عدد` أو `نص` في جميع الأنواع المركبة |
| Phase E: دوال مخصصة تُولد | MIR يحتوي على `اضف__ad` و `اطبع__ns` إلخ |
| Phase F: استدعاءات عامة تعمل | استدعاء `قائمة::جديد<عدد>()` يُحوّل إلى الاسم المخلوط |
| **الاختبارات الكلية** | **654/64 بدون تغيير** |

---

## 8. Estimated Effort

| Phase | الملفات | السطور التقريبية | الأيام |
|-------|---------|-----------------|--------|
| A: SemanticArena visitors | `semantic_arena.rs` (visitors) | ~80 | 1 |
| B: SemanticArena instantiation tracking | `semantic_arena.rs` (+ new field) | ~50 | 0.5 |
| C: 5-pass pipeline | `arena_to_mir.rs` (generate_mir) | ~80 | 0.5 |
| D: نوع استبدال engine | `arena_to_mir.rs` (new methods) | ~120 | 1 |
| E: خفض الدوال المخصصة | `arena_to_mir.rs` (new methods) | ~100 | 1 |
| F: إعادة كتابة الاستدعاءات | `arena_to_mir.rs` (lower_expression) | ~60 | 0.5 |
| **المجموع** | | **~490 سطرًا** | **3-5 أيام** |
