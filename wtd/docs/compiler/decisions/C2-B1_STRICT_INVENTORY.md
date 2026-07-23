# C2-B1: Strict Inventory — جرد ShahinType Storage

> **المبدأ**: لا نصنف حسب النوع (`ShahinType`)، بل حسب الدور المعماري.
> لكل حقل يحوي `ShahinType`، السؤال الوحيد: هل يملك حقيقة عن البرنامج أم يستخدمها مؤقتًا؟

**التصنيفات:**
| الرمز | الصنف | المصير |
|-------|-------|--------|
| A | Canonical Knowledge — يمثل حقيقة البرنامج | يُرحَّل إلى SemanticArena |
| B | Derived View — يُشتق بالكامل من Arena | يُترك |
| C | Execution State — حالة تحليل مؤقتة | يُترك |
| D | Translation Artifact — يظهر أثناء التحويل بين مرحلتين | يُترك |
| E | Legacy Storage — مخزن قديم يكرر المعرفة | يُحذف |
| F | Identity Cache — يخزّن ترجمة TypeId→TypeId، لا يملك الحقيقة | يُترك بشرط الـ 4 Rules |

---

## 1. TypeContext (`type_context.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 1 | `types` | `TypeContext` | `Vec<ShahinType>` | Compiler Session | **E** — يكرر Arena بالكامل (MIR interning) | لا (مبني أثناء MIR gen) | **P0-حذف** |
| 2 | `type_to_id` | `TypeContext` | `HashMap<ShahinType, TypeId>` | Compiler Session | **E** — عكس الـ mapping أعلاه | لا (تبعية) | **P0-حذف** مع `types` |

---

## 2. SemanticAnalyzer (`semantic.rs`)

### 2.1 أنواع معرفة في البرنامج

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 3 | `structs` | `SemanticAnalyzer` | `HashMap<String, Vec<(String, ShahinType)>>` | Compiler Session | **A** — تعريفات الـ struct (SSOT) | لا | **P1-ترحيل** |
| 4 | `defined_functions` | `SemanticAnalyzer` | `HashMap<String, (Vec<ShahinType>, ShahinType)>` | Compiler Session | **A** — توقيعات الدوال (SSOT) | لا | **P1-ترحيل** |
| 5 | `struct_methods` | `SemanticAnalyzer` | `HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` | Compiler Session | **A** — تواقيع الميثودات (SSOT) | لا | **P1-ترحيل** |
| 6 | `trait_impls` | `SemanticAnalyzer` | `HashMap<String, HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>>` | Compiler Session | **A** — تطبيقات الـ trait (SSOT) | لا | **P2-ترحيل** |
| 7 | `function_return_types` | `SemanticAnalyzer` | `HashMap<String, ShahinType>` | Compiler Session | **B** — View: `function_registry[name].return_type` | نعم تام | **يُترك** |
| 8 | `imported_functions` | `SemanticAnalyzer` | `HashMap<String, (Vec<ShahinType>, ShahinType)>` | Compiler Session | **A** — دوال من وحدات مستوردة (SSOT) | لا | **P2-ترحيل** |
| 9 | `required_instantiations` | `SemanticAnalyzer` | `HashMap<String, HashSet<Vec<ShahinType>>>` | Compiler Session | **C** — يحتاجها الباس لتحديد ماذا يُحَوّل | لا (تُنبأ أثناء التحليل) | **يُترك** |

### 2.2 حالة التحليل

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 10 | `current_function_return` | `SemanticAnalyzer` | `Option<ShahinType>` | Function | **C** — حالة المحلل أثناء معالجة دالة | لا (مؤقت) | **يُترك** |
| 11 | `type_subst` | `SemanticAnalyzer` | `HashMap<usize, ShahinType>` | Function | **C** — استبدال type vars أثناء التحليل | لا (مؤقت) | **يُترك** |
| 12 | `var_type_overrides` | `SemanticAnalyzer` | `HashMap<String, ShahinType>` | Function | **C** — تجاوز أنواع المتغيرات | لا (مؤقت) | **يُترك** |
| 13 | `instantiated_struct_types` | `SemanticAnalyzer` | `HashMap<String, ShahinType>` | Compiler Session | **C** — كاش للـ monomorphization | لا (مشتق من structs + args) | **يُترك** |

### 2.3 أنواع مساعدة (Helper Types)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 14 | `EnumVariantInfo.fields` | `EnumVariantInfo` | `Vec<(Option<String>, ShahinType)>` | Compiler Session | **A** — حقول variant من enum (جزء من تعريف النوع) | لا (جزء من SSOT) | **P2-ترحيل** مع enum |
| 15 | `StructFieldInfo.field_type` | `StructFieldInfo` | `ShahinType` | Compiler Session | **A** — نوع الحقل في struct (جزء من تعريف النوع) | لا (جزء من SSOT) | **P1-ترحيل** مع struct |
| 16 | `GenericParamInfo.type_var` | `GenericParamInfo` | `ShahinType` | Compiler Session | **A** — معامل نوعي (جزء من تعريف عام) | لا (جزء من SSOT) | **P2-ترحيل** مع generics |
| 17 | `Variable.var_type` | `Variable` | `ShahinType` | Function | **C** — نوع المتغير المستنتج أثناء التحليل | لا (مؤقت) | **يُترك** |
| 18 | `AssociatedTypeInfo.default_type` | `AssociatedTypeInfo` | `Option<Box<ShahinType>>` | Compiler Session | **A** — النوع الافتراضي في trait (جزء من تعريف trait) | لا (جزء من SSOT) | **P3-ترحيل** مع traits |
| 19 | `TraitMethodInfo.parameters` | `TraitMethodInfo` | `Vec<ShahinType>` | Compiler Session | **A** — بارامترات ميثود trait (جزء من تعريف trait) | لا (جزء من SSOT) | **P2-ترحيل** مع traits |
| 20 | `TraitMethodInfo.return_type` | `TraitMethodInfo` | `ShahinType` | Compiler Session | **A** — نوع إرجاع ميثود trait (جزء من تعريف trait) | لا (جزء من SSOT) | **P2-ترحيل** مع traits |

---

## 3. SemanticArena (`semantic_arena.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 21 | `struct_methods` | `SemanticArena` | `HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` | Compiler Session | **E** — آخر بقايا ShahinType داخل Arena | نعم (من `FunctionSignature` + `named_types`) | **P0-ترحيل** إلى `TypeId` |

---

## 4. ArenaToMir — النقطة المحايدة (`arena_to_mir.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 33 | `sem_to_mir` | `ArenaToMir` | `HashMap<semantic::TypeId, mir::TypeId>` | Single lowering | **F** — Identity Cache | نعم تام (يُمسح ويُعاد بناؤه من Arena) | **يُترك** بشرط الـ 4 Rules |

---

## 5. AstToMir — المسار القديم (`ast_to_mir.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 22 | `struct_definitions` | `AstToMir` | `HashMap<String, Vec<(String, ShahinType)>>` | Compiler Session | **E** — نسخة من `SemanticAnalyzer.structs` للمسار القديم | لا (نسخة مكررة) | سيحذف مع C5 |
| 23 | `type_mapping` | `AstToMir` | `HashMap<usize, ShahinType>` | Compiler Session | **C** — AST node → type أثناء lowering المسار القديم | لا (حالة) | سيحذف مع C5 |
| 24 | `current_generic_params` | `AstToMir` | `HashMap<String, ShahinType>` | Function | **C** — سياق generics الحالي في المسار القديم | لا (حالة) | سيحذف مع C5 |
| 25 | `function_return_types` | `AstToMir` | `HashMap<String, ShahinType>` | Compiler Session | **E** — نسخة من معرفة الدوال للمسار القديم | لا (نسخة مكررة) | سيحذف مع C5 |
| 26 | `instantiated_struct_types` | `AstToMir` | `HashMap<String, ShahinType>` | Compiler Session | **E** — نسخة من كاش monomorphization للمسار القديم | لا (نسخة مكررة) | سيحذف مع C5 |
| 27 | `required_instantiations` | `AstToMir` | `HashMap<String, HashSet<Vec<ShahinType>>>` | Compiler Session | **E** — نسخة من قائمة monomorphization المطلوبة للمسار القديم | لا (نسخة مكررة) | سيحذف مع C5 |

---

## 6. MirToIr (`mir_to_ir.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 28 | `local_shahin_types` | `MirToIr` | `HashMap<LocalId, ShahinType>` | Single lowering | **D** — خريطة MIR locals → ShahinType لتوليد LLVM IR | لا (Artifact) | **يُترك** |
| 29 | `instantiated_struct_types` | `MirToIr` | `HashMap<String, ShahinType>` | Single lowering | **D** — نسخة لـ LLVM codegen | لا (Artifact) | **يُترك** |
| 30 | `function_return_types` | `MirToIr` | `HashMap<String, ShahinType>` | Single lowering | **D** — نسخة لـ LLVM codegen | لا (Artifact) | **يُترك** |

---

## 7. Main — للعرض فقط (`main.rs`)

| # | الحقل | Owner | النوع | Lifetime | Category | Reconstructable | Action |
|---|-------|-------|------|----------|----------|-----------------|--------|
| 31 | `structs_view` | (local) | `HashMap<String, Vec<(String, ShahinType)>>` | لحظة العرض | **B** — يُشتق من `SemanticAnalyzer` للعرض | نعم (من Arena أو analyzer) | **يُترك** |
| 32 | `function_return_types_view` | (local) | `HashMap<String, ShahinType>` | لحظة العرض | **B** — يُشتق للعرض | نعم | **يُترك** |

---

## 8. الخلاصة — ترتيب الأولويات

### **P0 — احذف Legacy Storage (E)** — الأسهل والأقل خطورة
| # | الحقل | يعتمد على |
|---|-------|-----------|
| 1, 2 | `TypeContext.types` + `type_to_id` | بعد أن تصبح MIR تقرأ من Arena مباشرة |
| 21 | `SemanticArena.struct_methods` | آخر بقايا ShahinType داخل Arena |
| 22, 25, 26, 27 | AstToMir (4 حقول) | المسار القديم — سيحذف مع C5 |

### **P1 — رحّل Canonical Knowledge الأساسي (A)**
| # | الحقل | يعتمد على |
|---|-------|-----------|
| 3 | `SemanticAnalyzer.structs` | أساسي لكل شيء (مع `StructFieldInfo.field_type`) |
| 4 | `SemanticAnalyzer.defined_functions` | أساسي |
| 5 | `SemanticAnalyzer.struct_methods` | بعد الـ structs |
| 15 | `StructFieldInfo.field_type` | جزء من struct |

### **P2 — رحّل Canonical Knowledge الثانوي (A)**
| # | الحقل | يعتمد على |
|---|-------|-----------|
| 6 | `SemanticAnalyzer.trait_impls` | معقد (3 مستويات) |
| 8 | `SemanticAnalyzer.imported_functions` | استيراد |
| 14 | `EnumVariantInfo.fields` | جزء من enum |
| 16 | `GenericParamInfo.type_var` | generics |
| 19 | `TraitMethodInfo.parameters` | traits |
| 20 | `TraitMethodInfo.return_type` | traits |

### **P3 — رحّل Canonical Knowledge البعيد (A)**
| # | الحقل | يعتمد على |
|---|-------|-----------|
| 18 | `AssociatedTypeInfo.default_type` | traits متقدمة |

### **يُترك — لا يُلمس (B + C + D + F)**
| الفئة | العدد | الحقول |
|-------|-------|--------|
| B — Derived View | 3 | `function_return_types`, `structs_view`, `function_return_types_view` |
| C — Execution State | 7 | `required_instantiations`, `current_function_return`, `type_subst`, `var_type_overrides`, `instantiated_struct_types`, `Variable.var_type`, `type_mapping` |
| D — Translation Artifact | 3 | `local_shahin_types`, `instantiated_struct_types` (MirToIr), `function_return_types` (MirToIr) |
| F — Identity Cache | 1 | `sem_to_mir` |

---

## 9. KPI — Canonical Type Identity Coverage

| المقياس | Baseline C2-A | بعد C2-B1 | Target C2-B |
|---------|---------------|-----------|-------------|
| Canonical Knowledge (A) | 0 (غير مهاجرة) | 0 (غير مهاجرة) | 0 (مُهاجَرة) |
| Legacy Storage (E) | 9 موجودة | 9 موجودة | 0 (مُحذَفة) |
| Derived View (B) | 2 | 3 (+ function_return_types) | 3 (يُترك) |
| Execution State (C) | 9 | 7 | 7 (يُترك) |
| Translation Artifact (D) | 3 | 3 | 3 (يُترك) |
| Identity Cache (F) | 1 (غير مصنّف سابقًا) | 1 | 1 (يُترك) |

---

## 10. Category F — Identity Cache Rules

أي حقل يصنّف **F — Identity Cache** يجب أن يحقق الـ 4 Rules التالية:

1. **May cache IDs** — يخزّن فقط `TypeId → TypeId` mappings، لا ShahinType
2. **Must never create IDs** — لا يستدعي `intern_type()` أو أي منشئ ID
3. **Must be fully reconstructable** — يمكن مسحه وإعادة بنائه بالكامل من Arena في أي لحظة
4. **Cannot outlive Arena** — عمره الافتراضي ≤ عمر الجلسة (أو يتم مسحه مع Arena)

**حاليًا:** `ArenaToMir.sem_to_mir` هو المثال الوحيد. يحقق الـ 4 Rules.
