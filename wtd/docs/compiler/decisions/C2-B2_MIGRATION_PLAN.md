# C2-B2: Storage Migration Plan

> **الهدف**: خطة تنفيذ لترحيل Canonical Knowledge (A) إلى SemanticArena وحذف Legacy Storage (E).
> **المبدأ التوجيهي**: ADR-015 — لا يُرحَّل إلا A أو E. يُترك B, C, D, F.
> **النموذج المعماري**: فصل Producer عن Owner (انظر أدناه).

---

## النموذج المعماري: Producer / Owner

C2-B يعيد تعريف علاقة الملكية بين المكونات. لم نعد ننقل HashMap بل نغيّر دورة حياة المعرفة.

### النموذج القديم (قبل Campaign 2)

```
SemanticAnalyzer (Producer + Owner)
  │
  ├── structs: HashMap ← يملك وينتج
  ├── defined_functions: HashMap ← يملك وينتج
  ├── struct_methods: HashMap ← يملك وينتج
  │
  ▼
SemanticArena (Consumer — يُنسخ إليه)
  │
  ▼
MIR
```

**المشكلة**: Analyzer = Producer + Owner. المعرفة مكررة في الذاكرة (Analyzer + Arena)، ولا يوجد SSOT واضح.

### النموذج الجديد (هدف Campaign 2)

```
SemanticAnalyzer (Producer Only)
  │
  ├── Registration Queue (transient) ← pending_*
  │
  ▼
SemanticArena (Sole Owner — SSOT)
  │
  ├── Read-only API (lookup, iter, has)
  │
  ▼
Consumers (ArenaToMir, main.rs, LSP)
```

**الحل**: Analyzer ينتج فقط عبر Registration Queue مؤقت. Arena تملك. المستهلكون يقرأون من Arena فقط.

### التعريفات

| المصطلح | المعنى | المثال |
|---------|--------|--------|
| **Producer** | منشئ المعرفة — ينتجها من AST | `SemanticAnalyzer.analyze_struct_statement()` |
| **Owner** | مالك المعرفة — المخزن الوحيد (SSOT) | `SemanticArena.named_types` |
| **Registration Queue** | ناقل مؤقت بين Producer و Owner | `pending_structs` (يُفرغ بعد flush) |
| **View** | إسقاط للقراءة فقط من Arena | `get_structs_snapshot()` |
| **Identity Cache** | خريطة TypeId → TypeId (قابلة لإعادة البناء) | `ArenaToMir.sem_to_mir` |
| **Legacy Storage** | مخزن قديم يكرر Arena (يُحذف) | `AstToMir.struct_definitions` |

### Properties of Registration Queue (INV-12)

```
PendingBuffer
  │
  ├── Created (new())
  ├── Filled (pre-register)
  ├── Flushed → Arena (analyze_with_arena)
  │
  ▼
  Empty Forever (debug_assert!)
```

1. قد يكون فارغاً — لا يُشترط أن يحتوي عناصر
2. يُتخلص منه بعد flush — لا يعود يُقرأ منه إذا Arena موجودة
3. لا يُكتب إليه أثناء التحليل — فقط في `new()` قبل `analyze_with_arena`
4. بعد flush ناجح: `pending_structs.is_empty()` يجب أن تبقى `true` (مضمون بـ debug_assert)

---

## سير التحديث (Progress Tracker)

| الـ PR | الحالة | Producer | Owner (قديم) | Owner (جديد) |
|--------|--------|----------|--------------|--------------|
| **PR-1** | ✅ منجز | `SemanticAnalyzer` | `SemanticArena.struct_methods` (ShahinType) | `SemanticArena.struct_methods` (TypeId) |
| **PR-2** | ✅ منجز | `MIR codegen` | `TypeContext.types` + `type_to_id` | **محذوف** — MIR تقرأ من Arena |
| **PR-3** | ✅ منجز | `SemanticAnalyzer` | `SemanticAnalyzer.structs` | `SemanticArena.named_types` (ArenaTypeKind::Struct) |
| **PR-4** | ✅ منجز | `SemanticAnalyzer` | `SemanticAnalyzer.defined_functions` | `SemanticArena.function_registry` |
| **PR-5** | ✅ منجز | `SemanticAnalyzer` | `SemanticAnalyzer.struct_methods` | `SemanticArena.struct_methods` |
| **PR-6** | ✅ منجز | `SemanticAnalyzer` | `imported_functions` + `enums` → `pending_enums` | `SemanticArena.register_enum_legacy` |
| **PR-7** | ✅ منجز | `SemanticAnalyzer` | `traits` + `trait_impls` + `generic_*` → 5 pending buffers | `SemanticArena` trait/generic legacy APIs |
| **C4** | ✅ منجز | `SemanticAnalyzer` | `function_return_types` + `instantiated_struct_types` + `required_instantiations` → private + snapshot APIs | `SemanticAnalyzer` (private fields) |

---

## Phase 0 (منجز): حذف Legacy Storage داخل Arena (E داخل Arena)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-1** | `SemanticAnalyzer` | `SemanticArena` (ShahinType) | `SemanticArena` (TypeId) | `SemanticArena.struct_methods` | منخفض — الأنماط موجودة مسبقاً | لا يبقى أي `ShahinType` كحقل داخل `SemanticArena` |

**فلسفة**: هذا آخر بقايا ShahinType داخل Arena. باقي Arena كلها TypeId. ترحيله يغلق آخر ثغرة معرفية داخل النواة.

---

## Phase 1 (منجز): حذف TypeContext (E خارج Arena)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-2** | `MIR codegen` | `TypeContext` | **محذوف** | `TypeContext.types` + `type_to_id` | متوسط — يحتاج التأكد من كل استعلام MIR | `TypeContext` لم يعد يخزن أي ShahinType |

**فلسفة**: `TypeContext` كان "مخزناً ثانياً" (Secondary Storage) يعيد تعريف `TypeId`. الآن هو Query Service فقط — يستقبل `TypeId` ويرجع خصائص.

---

## Phase 2 (منجز): ترحيل Struct Definitions (A — Canonical Knowledge)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-3** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena` (`ArenaTypeKind::Struct`) | `structs` | منخفض — `register_struct_legacy` موجود | لا يوجد `structs` في `SemanticAnalyzer`. كل كود يقرأ structs يقرأ من Arena |
| **PR-3** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena` (جزء من `ArenaTypeKind::Struct`) | `StructFieldInfo.field_type` | منخفض — تابع لـ PR-3 | تلقائي مع PR-3 |

**فلسفة**: المرة الأولى التي يصبح فيها `SemanticAnalyzer` **Producer فقط** وليس Owner. `pending_structs` هو أول Registration Queue وليس Storage.

**INV-12 يُطبق هنا**: `debug_assert!(self.pending_structs.is_empty())` بعد flush في `analyze_with_arena`.

---

## Phase 3: ترحيل Function Definitions (A — Canonical Knowledge)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-4** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena.function_registry` | `defined_functions` | **منخفض** — نمط PR-3 مع تحسين | لا `defined_functions` في `SemanticAnalyzer`. كل استعلام دالة يقرأ من Arena |
| **PR-4** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticAnalyzer` (يُترك كـ **View مؤقت**) | `function_return_types` | لا خطر — B يترك | لا يتغير |

**خطر محدد**: `defined_functions` يُستخدم أيضاً في المسار القديم (AstToMir يعتمد عليه). الحل: `get_functions_snapshot()`.

### تحسين معماري: Registration Event بدل HashMap

عكس PR-3، هنا لا نستخدم `pending_functions: HashMap<String, ...>` بل:

```rust
// defined في semantic.rs
pub struct PendingFunctionRegistration {
    pub name: String,
    pub signature: FunctionSignature,
}
```

ويكون الـ pending buffer:

```rust
pending_functions: Vec<PendingFunctionRegistration>,
```

**لماذا؟** لأن التسجيل هو Event (حدث)، وليس Database (قاعدة بيانات). `defined_functions` الحالي يخزّن `(Vec<ShahinType>, ShahinType)` وهو مجرد زوج من الأنواع. `FunctionSignature` (الموجود في Arena) هو التمثيل الصحيح — يحتوي `param_types: Vec<TypeId>` و `return_type: TypeId` (مع `SymbolId` للمفتاح).

### Exit criteria التفصيلية
1. `defined_functions` يُحذف من `SemanticAnalyzer`
2. `add_function`/`get_function`/`has_function`/`for_each_function` تستخدم Arena + `pending_functions: Vec<PendingFunctionRegistration>`
3. `get_functions_snapshot()` للمسار القديم
4. `debug_assert!(self.pending_functions.is_empty())` بعد flush
5. `pending_functions` مع INV-12 و INV-13
6. عدد الاختبارات: 654/64 (بدون تغيير)

---

## Phase 4: ترحيل Struct Methods (A — Canonical Knowledge)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-5** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena.struct_methods` | `struct_methods` | **منخفض-متوسط** — يعتمد على PR-1 و PR-3 | لا `struct_methods` في `SemanticAnalyzer`. كل استعلام ميثود يقرأ من Arena |

**يعتمد على**: PR-1 (SemanticArena.struct_methods → TypeId), PR-3 (structs في Arena)

**خطر محدد**: `struct_methods` في `SemanticAnalyzer` له 5 دوال وصول مساعدة — نفس نمط PR-3 و PR-4. نمط الترحيل متكرر.

**Exit criteria التفصيلية**:
1. `struct_methods` يُحذف من `SemanticAnalyzer`
2. جميع دوال الوصول تستخدم Arena عبر `register_struct_method_legacy`
3. `get_struct_methods_snapshot()` للمسار القديم
4. عدد الاختبارات: 654/64

---

## Phase 5: ترحيل Imported Functions & Enum Variants (A)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-6** | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena.function_registry` | `imported_functions` | منخفض — نفس نمط PR-4 | لا `imported_functions` منفصل — يُدمج في Arena |
| **PR-6** | `SemanticAnalyzer` | `EnumVariantInfo` | `SemanticArena` (`ArenaTypeKind::Enum`) | `EnumVariantInfo.fields` | منخفض — نمط موجود | تعريفات الـ Enum تستخدم TypeId |

**Exit criteria التفصيلية**:
1. `imported_functions` تُحذف — الاستيراد يُسجل في Arena مباشرة
2. `EnumVariantInfo.fields` تستخدم TypeId بدلاً من `Vec<(Option<String>, ShahinType)>`
3. `get_enums_snapshot()` للمسار القديم
4. عدد الاختبارات: 654/64

---

## Phase 6 (منجز): ترحيل Trait System (A — Canonical Knowledge)

| الـ PR | الحالة | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|--------|----------|--------------|--------------|-------|-------|-------------|
| **PR-7** | ✅ منجز | `SemanticAnalyzer` | `SemanticAnalyzer` | `SemanticArena` | `trait_impls` (3 مستويات HashMap) | **مرتفع** — بنية معقدة | لا ShahinType في trait storage — ✅ `trait_impl_typeids` TypeId-based |
| **PR-7** | ✅ منجز | `SemanticAnalyzer` | `TraitMethodInfo` | `SemanticArena` | `TraitMethodInfo.parameters` + `return_type` | متوسط — تابع لـ PR-7 | ✅ `ArenaTraitMethodTypeIds` TypeId-based |
| **PR-7** | ✅ منجز | `SemanticAnalyzer` | `AssociatedTypeInfo` | `SemanticArena` | `AssociatedTypeInfo.default_type` | متوسط — تابع لـ PR-7 | ✅ `CompilerTypeId` |
| **PR-7** | ✅ منجز | `SemanticAnalyzer` | `GenericParamInfo` | `SemanticArena` | `GenericParamInfo.type_var` | متوسط — مرتبط بـ generic storage | ✅ `usize` (TypeVar ID directly) |

**خطر محدد**: `trait_impls` هي `HashMap<String, HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>>` — 3 مستويات تتداخل. أي خطأ في الترحيل يكسر trait dispatch بالكامل.

**Mitigation**: كتابة اختبارات صريحة لـ trait dispatch قبل الترحيل.

**ملاحظة**: Legacy ShahinType storage يبقى في `trait_registry` و `trait_impls` للتوافق مع المسار القديم (C5 deletion target). TypeId-based parallel storage متاحة لجميع المستهلكين الحديثين.

**Exit criteria التفصيلية**:
1. `trait_impls` يُحذف من `SemanticAnalyzer`
2. `TraitMethodInfo.*` و `AssociatedTypeInfo.*` و `GenericParamInfo.type_var` تستخدم TypeId
3. اختبارات trait dispatch الحالية لا تتغير
4. عدد الاختبارات: 654/64

---

## Phase 7 (منجز): C4 — Encapsulation of Legacy Storage in SemanticAnalyzer

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **C4** ✅ | `SemanticAnalyzer` | `SemanticAnalyzer` (pub fields) | `SemanticAnalyzer` (private + snapshot API) | `instantiated_struct_types` + `function_return_types` + `required_instantiations` | منخفض — snapshot API يحافظ على التوقيع | 0 وصول مباشر للحقول من خارج `semantic.rs`، جميع الـ callers يستخدمون `get_*_snapshot()` |

**الخطوات**:
1. `get_function_return_types_snapshot()` — يبني HashMap من Arena (إذا توفر) أو من الـ HashMap القديم.
2. `get_instantiated_struct_types_snapshot()` — clone للـ HashMap.
3. `get_required_instantiations_snapshot()` — clone للـ HashMap.
4. تحديث جميع الـ callers في `lib.rs` و `main.rs` و `determinism.rs` و `fuzzer.rs` والملفات الاختبارية.
5. جعل الحقول الثلاثة private.
6. التحقق: 654/64 دون تغيير.

**ملاحظة**: لا يزال `AstToMir` و `MirToIr` يملكان نسخًا خاصة من هذه البيانات. C5 يحذف `AstToMir` بالكامل.

---

## Phase 8 (بعيد): C5 — حذف المسار القديم (AstToMir)

| الـ PR | Producer | Owner (قديم) | Owner (جديد) | الحقل | الخطر | مخرج النجاح |
|--------|----------|--------------|--------------|-------|-------|-------------|
| **C5** | `AstToMir` | `AstToMir` | **محذوف** (بأكمله) | 6 حقول ShahinType | مرتفع — يحتاج كل الميزات في `ArenaToMir` | نجاح self-hosting بالكامل عبر المسار الجديد |

---

## مصفوفة التبعيات (Dependency Matrix)

```
PR-1 (Arena.struct_methods → TypeId) — منجز ✅
  └── لا تبعيات
  └── يُمكّن: PR-5

PR-2 (TypeContext → حذف Storage) — منجز ✅
  └── يعتمد على: C2-A (منجز)
  └── يُمكّن: تقليل الاعتماد على ShahinType في MIR

PR-3 (structs → Arena) — منجز ✅
  └── لا تبعيات
  └── يُمكّن: PR-4, PR-5, PR-6

PR-4 (functions → Arena) — ✅ منجز
  └── يعتمد على: PR-3 (للـ struct types في function params)
  └── يُمكّن: PR-6 (imported_functions)

PR-5 (struct_methods → Arena) — ✅ منجز
  └── يعتمد على: PR-1, PR-3
  └── يُمكّن: إغلاق Canonical Knowledge الأساسي

PR-6 (imported_functions + enums → Arena) — ✅ منجز
  └── يعتمد على: PR-3, PR-4
  └── يُمكّن: توسيع التغطية

PR-7 (traits → Arena) — ✅ منجز
  └── يعتمد على: PR-3, PR-4
  └── يُمكّن: التغطية الكاملة

C4 (Legacy Storage Encapsulation) — ✅ منجز
  └── يعتمد على: PR-3, PR-4, PR-5, PR-6, PR-7 (استقرار جميع الحقول الكنسية)
  └── يُمكّن: C5 (حذف AstToMir بالكامل)
```

---

## Risk Register

| الـ PR | الخطر | مستوى | Mitigation | النتيجة |
|--------|-------|-------|------------|---------|
| PR-1 | `struct_methods` لا يزال يُقرأ من Analyzer | Low | حصر كل `analyzer.struct_methods` قبل الترحيل | ✅ نجح |
| PR-2 | `init_primitive_types()` يحتاج `intern_type()` | Medium | نقل Bootstrap خارج TypeContext | ✅ نجح |
| PR-3 | `structs` في 30+ مكان — قد يفوت مكان | Medium | تحويل تدريجي + get_structs_snapshot() | ✅ نجح |
| PR-4 | `defined_functions` يُستخدم في AstToMir | Medium | `get_functions_snapshot()` للمسار القديم | ✅ نجح |
| PR-5 | `struct_methods` يعتمد على PR-1 و PR-3 | Medium | تطبيق نمط PR-3 المتكرر | ✅ نجح |
| PR-6 | `imported_functions` و `enums` قد يعتمدان على دورة حياة الاستيراد | Medium | استيراد يُسجل في Arena مباشرة | ✅ نجح |
| PR-7 | `trait_impls` — 3 مستويات — قد يكسر traits بالكامل | **High** | كتابة اختبارات trait dispatch قبل الترحيل | ✅ نجح |
| C4 | الحقول الثلاثة مستخدمة في ~150 موقع — قد يفوت موقع | Medium | replaceAll + build تأكيدي | ✅ نجح |

---

## Exit Criteria لكل PR

| الـ PR | معيار النجاح |
|--------|-------------|
| **PR-1** ✅ | 0 `ShahinType` حقول داخل `SemanticArena` |
| **PR-2** ✅ | `TypeContext` لا يخزن أي `ShahinType` أو `HashMap` |
| **PR-3** ✅ | 0 `structs` في `SemanticAnalyzer`. `pending_structs` مع INV-12. `debug_assert!` بعد flush. |
| **PR-4** ✅ | 0 `defined_functions` في `SemanticAnalyzer`. `pending_functions` مع INV-12. |
| **PR-5** ✅ | 0 `struct_methods` في `SemanticAnalyzer`. |
| **PR-6** ✅ | 0 `imported_functions` منفصل. `enums` → `pending_enums`. |
| **PR-7** ✅ | 0 `ShahinType` في trait storage. اختبارات trait dispatch متطابقة. |
| **C4** ✅ | 0 وصول مباشر للحقول الثلاثة من خارج `semantic.rs`. جميع الـ callers يستخدمون `get_*_snapshot()`. 654/64. |
| **C5** ⬜ | `AstToMir` يُحذف بالكامل. الـ self-hosting يعمل عبر `ArenaToMir`. |

**الشرط المشترك**: 654/64 test count بدون تغيير في كل PR.

---

## KPI — تحديث دوري

| المقياس | Baseline (C2-A) | بعد PR-3→7 | بعد C4 | Target C2-B |
|---------|----------------|------------|--------|-------------|
| Canonical Knowledge (A) في Analyzer | 12 حقل | **3** (traits/generic_* → Arena) | **3** (لم يتغير) | 0 |
| Legacy Storage (E) | 9 | 5 | **5** (3 حقول مغلقة خلف snapshot API، لا تزال موجودة) | 0 |
| Producer/Owner فصل | 0/12 | **9/12** (+traits/generic_*) | **9/12** | 12/12 |
| Registration Queue (INV-12) | 0 | **9** (+5 trait/generic queues) | **9** | لكل A |
| Queue Elimination (INV-13) |N/A| 9 pending queues all فارغ | 9 pending queues all فارغ | 0 pending بعد نهاية Semantic |

### Registration Coverage

| Queue | Flush | debug_assert | Helper API (add/get/has/for_each) | Type |
|------|-------|-------------|----------------------------------|------|
| `pending_structs` | ✅ | ✅ | ✅ | `Vec<(String, Vec<(String, ShahinType)>)>` |
| `pending_functions` | ✅ | ✅ | ✅ | `Vec<PendingFunctionRegistration>` |
| `pending_struct_methods` | ✅ | ✅ | ✅ (add/set/get/has/get_owned/iter) | `HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` |
| `pending_enums` | ✅ | ✅ | ✅ (add/get/has/for_each) | `Vec<(String, Vec<EnumVariantInfo>)>` |
| `pending_traits` | ✅ | ✅ | ✅ (add/get/has/for_each) | `Vec<(String, TraitInfo)>` |
| `pending_trait_impls` | ✅ | ✅ | ✅ (full API) | `Vec<(String, String, HashMap<...>)>` |
| `pending_generic_structs` | ✅ | ✅ | ✅ (add/get/has/for_each) | `Vec<(String, Vec<GenericParamInfo>)>` |
| `pending_generic_functions` | ✅ | ✅ | ✅ (add/get/has/for_each) | `Vec<(String, Vec<GenericParamInfo>)>` |
| `pending_generic_enums` | ✅ | ✅ | ✅ (add/get/has/for_each) | `Vec<(String, Vec<GenericParamInfo>)>` |

### Legacy Storage Encapsulation (C4 ✅)

| Field | Snapshot API | Private | Status |
|-------|-------------|---------|--------|
| `function_return_types` | `get_function_return_types_snapshot()` | ✅ | ✅ |
| `instantiated_struct_types` | `get_instantiated_struct_types_snapshot()` | ✅ | ✅ |
| `required_instantiations` | `get_required_instantiations_snapshot()` | ✅ | ✅ |

---

## Producer/Owner Adoption Tracker

| # | Entity | Producer | Owner | PR | Status |
|---|--------|----------|-------|----|--------|
| 1 | `SemanticArena.struct_methods` | `SemanticAnalyzer` | `SemanticArena` (TypeId) | PR-1 | ✅ |
| 2 | `TypeContext.types` | MIR codegen | محذوف | PR-2 | ✅ |
| 3 | `TypeContext.type_to_id` | MIR codegen | محذوف | PR-2 | ✅ |
| 4 | `SemanticAnalyzer.structs` | **`SemanticAnalyzer`** | **`SemanticArena`** | **PR-3** | **✅** |
| 5 | `StructFieldInfo.field_type` | `SemanticAnalyzer` | `SemanticArena` | PR-3 | ✅ |
| 6 | `SemanticAnalyzer.defined_functions` | `SemanticAnalyzer` | `SemanticArena` | PR-4 | ✅ |
| 7 | `SemanticAnalyzer.struct_methods` | `SemanticAnalyzer` | `SemanticArena` | PR-5 | ✅ |
| 8 | `SemanticAnalyzer.imported_functions` | `SemanticAnalyzer` | `SemanticArena` | PR-6 | ✅ |
| 9 | `EnumVariantInfo.fields` | `SemanticAnalyzer` | `SemanticArena` | PR-6 | ✅ |
| 10 | `SemanticAnalyzer.trait_impls` | `SemanticAnalyzer` | `SemanticArena` | PR-7 | ✅ |
| 11 | `TraitMethodInfo.parameters` | `SemanticAnalyzer` | `SemanticArena` | *next* | ⬜ |
| 12 | `TraitMethodInfo.return_type` | `SemanticAnalyzer` | `SemanticArena` | *next* | ⬜ |
| 13 | `AssociatedTypeInfo.default_type` | `SemanticAnalyzer` | `SemanticArena` | *next* | ⬜ |
| 14 | `GenericParamInfo.type_var` | `SemanticAnalyzer` | `SemanticArena` | *next* | ⬜ |
| 15 | `SemanticAnalyzer.traits` | **`SemanticAnalyzer`** | **`SemanticArena`** | **PR-7** | **✅** |
| 16 | `SemanticAnalyzer.generic_structs` | **`SemanticAnalyzer`** | **`SemanticArena`** | **PR-7** | **✅** |
| 17 | `SemanticAnalyzer.generic_functions` | **`SemanticAnalyzer`** | **`SemanticArena`** | **PR-7** | **✅** |
| 18 | `SemanticAnalyzer.generic_enums` | **`SemanticAnalyzer`** | **`SemanticArena`** | **PR-7** | **✅** |
| — | `SemanticAnalyzer.function_return_types` | `SemanticAnalyzer` | `SemanticAnalyzer` (private + snapshot) | C4 | ✅ |
| — | `SemanticAnalyzer.instantiated_struct_types` | `SemanticAnalyzer` | `SemanticAnalyzer` (private + snapshot) | C4 | ✅ |
| — | `SemanticAnalyzer.required_instantiations` | `SemanticAnalyzer` | `SemanticAnalyzer` (private + snapshot) | C4 | ✅ |
| 19-24 | `AstToMir` (6 حقول) | `AstToMir` | محذوف | C5 | ⬜ |
| — | `mir_to_ir.rs` type queries | `type_context.lookup()` | `SemanticArena` (resolve_shahin_type) | Phase B | ✅ |
| — | `MirToIr.type_context` field | `TypeContext` | Removed (arena-only struct) | Phase D | ✅ |
| — | `mir_to_ir.rs` fallback iterations | `type_context.types()` | Eliminated (zero fallbacks) | Phase D | ✅ |
| — | `generate_ir_from_mir` bridge | `type_context: TypeContext` param | Accepts TypeContext, bridges into arena | Phase D | ✅ |

**Producer/Owner Separation**: 9/12 = **75%** (pending_structs + pending_functions + pending_struct_methods + pending_enums + pending_traits + pending_trait_impls + pending_generic_structs + pending_generic_functions + pending_generic_enums = 9 Queues)
