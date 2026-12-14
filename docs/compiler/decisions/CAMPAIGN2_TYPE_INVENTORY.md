# Campaign 2-A-S1: Type Inventory — الجرد الكامل للأنواع

> الهدف: جرد كل تمثيل نوعي في المترجم قبل لمس أي كود.
> البحث شمل: `ShahinType`, `TypeId`, `ArenaTypeKind`, `FunctionSignature`, `TypePropertyMap`, `resolve_type`, `infer_type`, `lookup_type`, `type_subst`, وكل `HashMap<..., ShahinType>`.

---

## 1. نظرة عامة — التمثيلات النوعية الحالية

| النظام | الملف | السطور | الوصف |
|--------|-------|--------|-------|
| `ShahinType` enum | `semantic.rs` | 100–131 | 26 variant — التمثيل النوعي القديم (legacy) |
| `TypeId #1` | `intern.rs` | 28 | `pub struct TypeId(pub usize)` — للـ InternPool |
| `TypeId #2` | `mir.rs` | 457 | `pub struct TypeId(pub usize)` — للـ MIR |
| `TypeId #3` | `semantic_arena.rs` | 54 | `pub struct TypeId(pub usize)` — للـ SemanticArena |
| `ArenaTypeKind` enum | `semantic_arena.rs` | 57–85 | 26 variant — تمثيل نوعي موازٍ لـ ShahinType لكن يستخدم TypeId داخليًا |
| `FunctionSignature` | `semantic_arena.rs` | 108 | `{ param_types: Vec<TypeId>, return_type: TypeId }` |
| `TypeProperties` / `TypePropertyMap` | `type_properties.rs` | 10–120 | خصائص الأنواع (Copy/Move/Drop/ZST) indexed by `usize` |
| `TypeContext` | `type_context.rs` | 20–27 | MIR-level interning — ShahinType ↔ TypeId |
| `EnumVariantInfo` | `semantic.rs` | 137 | `{ name, fields: Vec<(Option<String>, ShahinType)> }` |

---

## 2. جرد كامل — كل مكون وحالته

| Component | File | Lines | Current Representation | Future Canonical | Category |
|-----------|------|-------|----------------------|-------------------|----------|
| **Function signature** (Arena) | `semantic_arena.rs` | 108, 531–550 | `FunctionSignature { Vec<TypeId>, TypeId }` | `TypeId` | ✅ Canonical |
| **Function registry** (Arena) | `semantic_arena.rs` | 141 | `HashMap<SymbolId, FunctionSignature>` | `TypeId` | ✅ Canonical |
| **Type storage** (Arena) | `semantic_arena.rs` | 127 | `Vec<ArenaTypeKind>` | `TypeId → ArenaTypeKind` | ✅ Canonical |
| **Node type mapping** (Arena) | `semantic_arena.rs` | 131, 890 | `HashMap<NodeId, TypeId>` | `TypeId` | ✅ Canonical |
| **Named types** (Arena) | `semantic_arena.rs` | 139, 942 | `HashMap<SymbolId, TypeId>` | `TypeId` | ✅ Canonical |
| **Type properties** (Arena) | `semantic_arena.rs` | 155; `type_properties.rs` | `TypePropertyMap` | `TypeId → TypeProperties` | ⚠️ **uses `usize`, not `TypeId`** |
| **Struct methods** (Arena) | `semantic_arena.rs` | 144 | `HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` | `TypeId` | ❌ ShahinType |
| **Function definitions** (SemanticAnalyzer) | `semantic.rs` | 749 | `HashMap<String, (Vec<ShahinType>, ShahinType)>` | `TypeId` | ❌ ShahinType |
| **Struct definitions** (SemanticAnalyzer) | `semantic.rs` | 753 | `HashMap<String, Vec<(String, ShahinType)>>` | `TypeId` | ❌ ShahinType |
| **Struct methods** (SemanticAnalyzer) | `semantic.rs` | 751 | `HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>` | `TypeId` | ❌ ShahinType |
| **Trait methods** (SemanticAnalyzer) | `semantic.rs` | 765 | `HashMap<String, … (Vec<ShahinType>, ShahinType)>>` | `TypeId` | ❌ ShahinType |
| **Return types** (SemanticAnalyzer) | `semantic.rs` | 758 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Instantiated struct types** | `semantic.rs` | 756 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Type substitution map** | `semantic.rs` | 769 | `HashMap<usize, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Var type overrides** | `semantic.rs` | 771 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Required instantiations** | `semantic.rs` | 804 | `HashMap<String, HashSet<Vec<ShahinType>>>` | `TypeId` | ❌ ShahinType |
| **Imported functions** | `semantic.rs` | 789 | `HashMap<String, (Vec<ShahinType>, ShahinType)>` | `TypeId` | ❌ ShahinType |
| **Struct definitions** (AstToMir) | `ast_to_mir.rs` | 65 | `HashMap<String, Vec<(String, ShahinType)>>` | `TypeId` | ❌ ShahinType |
| **Type mapping** (AstToMir) | `ast_to_mir.rs` | 67 | `HashMap<usize, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Generic params** (AstToMir) | `ast_to_mir.rs` | 69 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Return types** (AstToMir) | `ast_to_mir.rs` | 76 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Instantiated struct types** (AstToMir) | `ast_to_mir.rs` | 84 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Local ShahinTypes** (MirToIr) | `mir_to_ir.rs` | 17 | `HashMap<LocalId, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Instantiated struct types** (MirToIr) | `mir_to_ir.rs` | 37 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **Return types** (MirToIr) | `mir_to_ir.rs` | 39 | `HashMap<String, ShahinType>` | `TypeId` | ❌ ShahinType |
| **TypeContext.types** | `type_context.rs` | 22 | `Vec<ShahinType>` | `TypeId` | ❌ ShahinType |
| **TypeContext.type_to_id** | `type_context.rs` | 24 | `HashMap<ShahinType, TypeId>` | `TypeId` | ❌ ShahinType |

---

## 3. محولات الأنواع (Adapters/Bridges)

| Function | File | Line | Direction | Category |
|----------|------|------|-----------|----------|
| `shahin_type_to_type_id()` | `semantic_arena.rs` | 298 | ShahinType → TypeId (Arena) | Bridge |
| `type_id_to_shahin_type()` | `semantic_arena.rs` | 390 | TypeId (Arena) → ShahinType | Bridge |
| `map_semantic_type()` | `arena_to_mir.rs` | 56 | ArenaTypeKind → ShahinType | Conversion |
| `TypeContext::intern_type()` | `type_context.rs` | 72 | ShahinType → TypeId (MIR) | Bridge |
| `TypeContext::lookup()` | `type_context.rs` | 100 | TypeId (MIR) → ShahinType | Bridge |
| `TypeContext::shahin_to_mir()` | `type_context.rs` | 131 | ShahinType → TypeId (MIR) | Bridge |
| `legacy_type_adapter()` | `ast_to_mir.rs` | 1055 | String → ShahinType | Legacy |
| `ShahinType::string_to_type()` | `semantic.rs` | 1780 | String → ShahinType | Legacy |
| `shahin_type_to_ir()` | `mir_to_ir.rs` | 503 | ShahinType → String (LLVM) | Consumer |
| `mir_type_to_ir()` | `mir_to_ir.rs` | 2633 | TypeId → String (LLVM) | Consumer |
| `register_function_legacy()` | `semantic_arena.rs` | 483 | ShahinType → TypeId (registration) | Legacy |
| `lookup_function_legacy()` | `semantic_arena.rs` | 502 | TypeId → ShahinType | Legacy |
| `register_struct_legacy()` | `semantic_arena.rs` | 597 | ShahinType fields → ArenaTypeKind | Legacy |
| `lookup_struct_legacy()` | `semantic_arena.rs` | 612 | ArenaTypeKind → ShahinType fields | Legacy |
| `register_enum_legacy()` | `semantic_arena.rs` | 662 | ShahinType variants → ArenaTypeKind | Legacy |
| `lookup_enum_legacy()` | `semantic_arena.rs` | 692 | ArenaTypeKind → ShahinType variants | Legacy |
| `ArenaTypeKind::is_numeric()` | `semantic_arena.rs` | 988 | ArenaTypeKind query | Business Logic |
| `TypePropertyMap::is_copy()` | `type_properties.rs` | 83 | usize query | Business Logic |
| `ShahinType::is_numeric()` | `semantic.rs` | 490 | ShahinType query | Business Logic |
| `ShahinType::is_send_safe()` | `semantic.rs` | 374 | ShahinType query | Business Logic |
| `nll::needs_drop()` | `nll.rs` | 1224 | TypeId → bool | Business Logic |
| `drop_elaboration::type_needs_drop()` | `drop_elaboration.rs` | 196 | ShahinType → bool | Business Logic |

---

## 4. استعلامات الأنواع (Type Queries)

| Function | File | Line | Input | Output |
|----------|------|------|-------|--------|
| `SemanticArena::type_of()` | `semantic_arena.rs` | 890 | `NodeId` | `Option<TypeId>` |
| `SemanticArena::lookup_type()` | `semantic_arena.rs` | 578 | `&str` | `Option<&ArenaTypeKind>` |
| `SemanticArena::lookup_type_id()` | `semantic_arena.rs` | 942 | `SymbolId` | `Option<TypeId>` |
| `SemanticArena::resolve_named_type()` | `semantic_arena.rs` | 925 | `SymbolId` | `ArenaTypeKind` |
| `SemanticAnalyzer::resolve_type()` | `semantic.rs` | 1292 | `ShahinType` | `ShahinType` |
| `SemanticAnalyzer::string_to_type()` | `semantic.rs` | 1780 | `&str` | `ShahinType` |
| `SemanticAnalyzer::apply_subst()` | `semantic.rs` | 1321 | `ShahinType` | `ShahinType` |
| `TypeContext::lookup()` | `type_context.rs` | 100 | `TypeId` | `Option<&ShahinType>` |
| `TypeContext::lookup_by_name()` | `type_context.rs` | 105 | `&str` | `Option<TypeId>` |
| `AstToMir::infer_type_from_expression()` | `ast_to_mir.rs` | 2117 | `Expression` | `TypeId` |
| `AstToMir::legacy_type_adapter()` | `ast_to_mir.rs` | 1055 | `Identifier` | `ShahinType` |
| `MirToIr::shahin_type_to_ir()` | `mir_to_ir.rs` | 503 | `&ShahinType` | `String` |
| `MirToIr::mir_type_to_ir()` | `mir_to_ir.rs` | 2633 | `TypeId` | `String` |

---

## 5. تحليل — أين يقع ShahinType كمخزن دائم؟

### داخل SemanticAnalyzer (semantic.rs) — 9 HashMaps
كلها مخازن دائمة للمعرفة الدلالية يجب أن تنتقل إلى SemanticArena بـ TypeId.

### داخل AstToMir (ast_to_mir.rs) — 5 HashMaps
معظمها نسخ من بيانات SemanticAnalyzer، كانت ضرورية لأن AstToMir لا يمر عبر Arena.

### داخل MirToIr (mir_to_ir.rs) — 3 HashMaps
نسخ إضافية — يجب تحويلها إلى TypeId وقراءة الـ Arena مباشرة.

### داخل TypeContext (type_context.rs) — 2 حقول
`Vec<ShahinType>` و `HashMap<ShahinType, TypeId>` — هذا هو "المصدر الثاني" الخطير لأنه يبني جدول Types موازٍ لـ SemanticArena.

---

## 6. حدود النظام (Boundary Map)

```
Parser (AST)
    │
    ▼
SemanticAnalyzer (semantic.rs)
    │  ← يعمل بـ ShahinType داخليًا
    │  ← يحتوي 9 HashMaps<ShahinType>
    │  ← يكتب إلى SemanticArena عبر register_*_legacy()
    ▼
SemanticArena (semantic_arena.rs)
    │  ← يعمل بـ TypeId داخليًا
    │  ← يحتوي 3 تعريفات TypeId مختلفة (!)
    │  ← عنده نوعان: ArenaTypeKind (المخزن) + TypePropertyMap (خصائص)
    │  ← struct_methods لا يزال بـ ShahinType
    ▼
ArenaToMir (arena_to_mir.rs)
    │  ← يحوّل ArenaTypeKind → ShahinType للتوافق مع MIR
    ▼
AstToMir (ast_to_mir.rs) — المسار القديم
    │  ← يعمل بـ ShahinType
    │  ← يحتوي 5 HashMaps<ShahinType> كنسخ
    │  ← legacy_type_adapter() يحل الأنواع من النص
    ▼
MIR (mir.rs)
    │  ← يعمل بـ mir::TypeId (تعريف منفصل!)
    ▼
MirToIr (mir_to_ir.rs)
    │  ← يحتوي 3 HashMaps<ShahinType> كنسخ
    │  ← يحوّل ShahinType ← String (LLVM IR)
    ▼
LLVM IR
```

---

## 7. ملفات تحتوي على ShahinType — حسب التصنيف

| الفئة | الملفات | الدور |
|-------|---------|-------|
| **التعريف** | `semantic.rs` (100–131) | تعريف ShahinType enum |
| **المخزن الدائم** | `semantic.rs` (749–804) | 9 HashMaps |
| **المخزن المؤقت** | `ast_to_mir.rs` (59–84) | 5 HashMaps — نسخ مؤقتة |
| **المخزن المؤقت** | `mir_to_ir.rs` (17–39) | 3 HashMaps — نسخ مؤقتة |
| **النظام الموازي** | `type_context.rs` (22–27) | 2 حقول — MIR-level interning |
| **العيب في Arena** | `semantic_arena.rs` (144) | struct_methods لا يزال ShahinType |
| **المستهلك** | `nll.rs` (1229–1308) | type_needs_drop يعمل على ShahinType |
| **المستهلك** | `drop_elaboration.rs` (196) | type_needs_drop يعمل على ShahinType |
| **المستهلك** | `mir_to_ir.rs` (503–579) | shahin_type_to_ir تحويل إلى LLVM |
| **المستهلك** | `serializer.rs` (522) | type_to_string يعمل على ShahinType |
| **الاختبارات** | `ice_regression_001.rs` | استخدام ShahinType في الاختبارات |
| **إعادة التصدير** | `lib.rs` (114) | `pub use semantic::ShahinType` |

---

## 8. KPI — الوضع الحالي

| KPI | الحالي | الهدف | ملاحظة |
|-----|--------|-------|--------|
| **Canonical Type Coverage** | ~30% | 100% | فقط function_registry + types في Arena هم TypeId |
| **Adapter Count** | 15+ | 1 (type_bridge.rs) | محولات موزعة في 6+ ملفات حاليًا |
| **Parallel Semantic Storage** | 4 | 0 | SemanticAnalyzer + AstToMir + MirToIr + TypeContext كلها تخزن نسخًا من ShahinType |

---

## 9. الخطوة التالية: C2-A-S2 — Boundary Map

بعد اعتماد هذا الجرد، ننتقل إلى **C2-A-S2** حيث نرسم الحدود الرسمية لكل نظام:
- أين يدخل ShahinType؟
- أين يخرج ShahinType؟
- أين يدخل TypeId؟
- أين يوجد تحويل؟
- ما هي الحدود التي ستبقى حتى C2-B؟

هذا الجرد سيكون المرجع الرسمي لـ C2-A-S3 (Unify TypeId) و C2-A-S4 (type_bridge.rs).
