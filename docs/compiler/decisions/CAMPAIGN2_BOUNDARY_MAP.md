# Campaign 2-A-S2: Boundary Map & Type Ownership Flow

> الهدف: رسم الحدود الرسمية لكل مرحلة في المترجم — من تنتج TypeId، من تستهلكه، من تملك التخزين.

---

## 1. TypeContext — تدقيق وتصنيف

### الاكتشاف الحاسم

**`TypeContext` ليس Adapter ولا Cache.** إنه **نظام هوية كامل ومنافس لـ SemanticArena** (Category A: Registry).

**الدليل:**

| الخاصية | TypeContext | SemanticArena |
|----------|-------------|---------------|
| `Vec<ArenaTypeKind>` | ❌ لا | ✅ المخزن الرئيسي |
| `Vec<ShahinType>` | ✅ `types` | ❌ لا |
| `HashMap<..., TypeId>` | ✅ `type_to_id`, `named_types` | ✅ `node_type_ids`, `named_types` |
| `intern_type(ShahinType) → TypeId` | ✅ | ✅ `shahin_type_to_type_id()` |
| يملك TypeId خاص به | ✅ `mir::TypeId` | ✅ `semantic_arena::TypeId` |
| TypeId(0) = | `Void` | مرتبط بـ `types` vector |
| ينتج TypeIds جديدة | ✅ (أثناء lowering) | ✅ (أثناء التحليل) |

**مسار الإنشاء (أخطر ما في الأمر):**

```
SemanticArena                        ArenaToMir.type_context
─────────────                        ──────────────────────
type: ArenaTypeKind::Struct(Point)   
        │                                    
        │  type_of(node_id)                  
        ▼                                    
   sem_arena::TypeId(42)                     
        │                                    
        │  map_semantic_type()               
        ▼                                    
   ShahinType::Struct("Point", [...])        
        │                                    
        │  register_struct_type()            
        │  → type_context.intern_type(ty)    
        ▼                                    
   mir::TypeId(7)       ←←←  NEW identity! completely different from TypeId(42)
```

**أي أن الـ ArenaToMir لا يستهلك TypeId من SemanticArena، بل يبني TypeId خاصًا به عبر TypeContext.** كل struct/enum/function يُترجم ينتج TypeId جديدًا (رقمًا مختلفًا) في TypeContext، غير مرتبط بالرقم في SemanticArena.

### التصنيف النهائي: **Registry (A)** — مالك حقيقة ثانٍ

| المعيار | التقييم |
|----------|---------|
| هل يملك معرفة دلالية؟ | ✅ يملك `Vec<ShahinType>` كاملة — ليس مجرد Cache |
| هل ينتج TypeIds مستقلة؟ | ✅ ينتج `mir::TypeId` بقيم مختلفة عن SemanticArena |
| هل هو ضروري لـ MIR؟ | ✅ كل MIR يعتمد على TypeContext للحصول على معلومات الأنواع |
| هل يمكن حذفه فورًا؟ | ❌ لا — MIR بأكمله يعتمد عليه |

---

## 2. خريطة تدفق ملكية النوع (Type Ownership Flow)

### الترميز:
- **🟢 ينتج TypeId** (Producer) — هو المصدر
- **🟡 يستهلك TypeId** (Consumer) — يقرأ فقط
- **🔴 يخزن TypeId** (Storage) — عنده نسخة خاصة
- **⛔ ممنوع** — يخالف INV-09/INV-10 إذا فعلها

### الحدود الحالية (ما يحدث فعلًا):

```
Parser
  │
  │  AST
  ▼
SemanticAnalyzer ──────────────────────────────────────┐
  │  ↑ يعمل بـ ShahinType داخليًا (9 HashMaps)         │
  │  ↑ يكتب إلى SemanticArena عبر register_*_legacy()   │
  │  ↑ لكنه لا يقرأ من SemanticArena أثناء التحليل       │
  ▼                                                     │
SemanticArena                                           │
  │  🟢 ينتج sem_arena::TypeId                          │
  │  🟢 يخزن ArenaTypeKind + FunctionSignature          │
  │  🔴 3 حقول لا تزال ShahinType (struct_methods)       │
  │                                                     │
  ▼                                                     │
ArenaToMir                                              │
  │  🟡 يقرأ sem_arena::TypeId عبر type_of()             │
  │  🟡 يحوّل ArenaTypeKind → ShahinType                 │
  │  🔴 يبني TypeContext جديد (Registry منافس!)           │
  │  🟢 ينتج mir::TypeId مختلف تمامًا عن arena TypeId    │
  │  🔴 يخزن 4 HashMaps إضافية (method_return_types,     │
  │      fn_return_types, var_type_map, struct_names)     │
  │                                                     │
  ├──► AstToMir (المسار القديم)                         │
  │     🔴 يبني TypeContext خاصًا به أيضًا!              │
  │     🔴 legacy_type_adapter() يحل الأنواع من النص     │
  │     🔴 5 HashMaps إضافية من ShahinType               │
  │                                                     │
  ▼                                                     │
MIR (mir.rs)                                            │
  │  🟢 يستخدم mir::TypeId (تعريف منفصل!)                │
  │  🔴 LocalDecl.ty = TypeId (يعتمد على TypeContext)    │
  │                                                     │
  ▼                                                     │
MirToIr                                                 │
  │  🟡 يقرأ TypeContext للحصول على ShahinType           │
  │  🟡 يحوّل ShahinType → LLVM IR string               │
  │  🔴 3 HashMaps ShahinType كنسخ (local_shahin_types,  │
  │      instantiated_struct_types, fn_return_types)     │
  │                                                     │
  ▼                                                     │
BorrowCheck / DropElaboration / NLL                     │
  │  🟡 يقرأ TypeContext فقط (& reference)               │
  │  ⚠️ لكنه يقرأ ShahinType من TypeContext             │
  │                                                     │
  ▼                                                     │
LLVM IR
```

### الحدود الرسمية (what SHOULD happen):

| المرحلة | المالك | تنتج TypeId؟ | تخزّن أنواعًا؟ | تقرأ من أين؟ | ممنوع عليها |
|----------|--------|--------------|----------------|--------------|-------------|
| Parser | Parser | لا | لا | — | أي نوع |
| Semantic Analysis | SemanticArena | 🟢 نعم — sem_arena::TypeId | 🟢 نعم — `types: Vec<ArenaTypeKind>` | SemanticArena | ShahinType كمخزن دائم |
| MIR Lowering | ArenaToMir | لا (تستهلك فقط) | 🔴 View فقط (لا تملك) | SemanticArena API | بناء TypeContext جديد |
| AstToMir (قديم) | صيانة فقط | لا | 🔴 مؤقت | legacy adapter | إضافة ميزات جديدة |
| MIR | MIR | لا | 🟡 MIR structures (LocalDecl.ty) | ArenaToMir → SemanticArena | إنشاء TypeId جديد |
| تحسينات MIR | PassManager | لا | لا | MIR TypeId | إنشاء TypeId جديد |
| LLVM Lowering | MirToIr | لا | لا | MIR TypeId | تخزين ShahinType |
| Borrow Check | نعم | لا | لا | TypeContext (مؤقت) | امتلاك types |
| Drop Elaboration | نعم | لا | لا | TypeContext (مؤقت) | امتلاك types |

---

## 3. المنتجون الحاليون لـ TypeId (Canonical Type Flow KPI)

| المنتج | الملف | الـ TypeId | هل هو قانوني؟ |
|---------|-------|-----------|---------------|
| **SemanticArena::intern_type()** | `semantic_arena.rs:215` | `semantic_arena::TypeId` | ✅ — هو المصدر الرسمي |
| **TypeContext::intern_type()** | `type_context.rs:72` | `mir::TypeId` | ❌ — منافس غير قانوني |
| **TypeContext::register_primitives()** | `type_context.rs:45` | `mir::TypeId` | ❌ — منافس غير قانوني |
| **SemanticArena::register_primitive_types()** | `semantic_arena.rs:194` | `semantic_arena::TypeId` | ✅ — هو المصدر الرسمي |
| **Test code** | 30+ ملفًا | `TypeId(0)`, `TypeId(1)`, ... | ⚠️ — اختبارات (يمكن إصلاحها لاحقًا) |

**Canonical Type Flow KPI الحالي:**
| المنتج | العدد |
|---------|-------|
| SemanticArena | 1 |
| TypeContext | 1 |
| المجموع | 2 (الهدف: 1) |

---

## 4. تحليل نوعية الاستخدامات حسب الملف

### TypeContext — أين يُقرأ، أين يُكتب

| الملف | الاستخدام | نوع الوصول |
|-------|-----------|------------|
| `arena_to_mir.rs` | `tc.intern_type(struct_type)` — يكتب TypeId جديد | **كتابة** 🟡 |
| `arena_to_mir.rs` | `type_context.lookup(id)` — يقرأ ShahinType | قراءة |
| `arena_to_mir.rs` | `type_context.get_struct_fields(id)` — يقرأ الحقول | قراءة |
| `arena_to_mir.rs` | `type_context.is_primitive(id)` — يستعلم عن النوع | قراءة |
| `ast_to_mir.rs` | `self.type_context` — يملك TypeContext كحقل خاص | **مالك** 🔴 |
| `borrow_check.rs` | `&TypeContext` — يقرأ فقط | قراءة |
| `drop_elaboration.rs` | `&'tcx TypeContext` — يقرأ فقط | قراءة |
| `nll.rs` | `&TypeContext` — يقرأ فقط (`needs_drop()`) | قراءة |
| `mir_to_ir.rs` | يملك TypeContext كحقل خاص `type_context: TypeContext` | **مالك** 🔴 |
| `pass_manager/context.rs` | `&mut TypeContext` — مرجع قابل للتغيير | **مرجع متغير** 🟡 |

### مَن يملك TypeContext?

| المالك | كيف حصل عليه؟ | هل هو ضروري؟ |
|--------|---------------|--------------|
| `ArenaToMir` | يُنشئه في `new()` | ✅ ضروري (حاليًا) — يستخدمه لبناء MIR |
| `AstToMir` | يُنشئه في `new()` | ✅ ضروري (حاليًا) — المسار القديم |
| `MirToIr` | يُستلم من `ArenaToMir` | ✅ ضروري (حاليًا) — يحول الأنواع إلى LLVM |

---

## 5. قرارات C2-A-S2

### القرار 1: TypeContext = Registry منافس
**يجب التخلص منه.** TypeContext يملك هوية نوعية مستقلة ويخالف INV-09.

لكن لا يمكن حذفه فورًا — MIR بأكمله يعتمد عليه. الحل:
1. نقل مسؤولية `intern_type` من TypeContext إلى SemanticArena
2. تحويل TypeContext إلى View فقط (يحتوي مراجع لـ Arena TypeIds بدل ShahinType)
3. عندها يصبح TypeContext Cache مؤقتًا (Category B) بدل Registry (Category A)

### القرار 2: توحيد TypeId سيبدأ من إزالة TypeContext كمنافس
**قبل توحيد TypeId definitions، يجب كسر TypeContext كمنتج للهوية.**
الترتيب:
- C2-A-S2.1: تحويل TypeContext من Registry → Cache
- C2-A-S3: توحيد TypeId definitions
- C2-A-S4: type_bridge.rs (لـ ShahinType ↔ TypeId فقط)

### القرار 3: إضافة INV-10
**INV-10: Every TypeId must originate from SemanticArena. No subsystem may allocate, synthesize, or persist canonical type identities independently.**

### القرار 4: Canonical Type Flow KPI

| KPI | الحالي | الهدف بعد C2-A | الهدف النهائي |
|-----|--------|----------------|---------------|
| منتجو TypeId | 2 (SemanticArena + TypeContext) | 1 (SemanticArena فقط) | 1 |
| مخازن ShahinType الدائمة | 4 مسارات | 0 | 0 |
| type_bridge.rs | غير موجود | موجود (جسر واحد فقط) | موجود ثم يُحذف |
| INV-10 انتهاكات | 1 (TypeContext) | 0 | 0 |

---

## 6. خريطة طريق C2-A المعدّلة

بناءً على هذا التحليل، الترتيب الجديد:

```
C2-A-S1: Type Inventory ✅ — اكتمل
C2-A-S2: Boundary Map ✅ — هذا الملف
C2-A-S2.1: TypeContext → Cache
  │  تحويل TypeContext من Registry منافس إلى View/Cache يعتمد على SemanticArena
  │  هذا هو أول تغيير في الكود في Campaign 2 بأكملها
C2-A-S3: Unify TypeId
  │  تعريف واحد، constructor خاص، لا سلوك
C2-A-S4: type_bridge.rs
  │  ShahinType ↔ TypeId في ملف واحد فقط
                       
C2-B (بعدها): إزالة ShahinType كمصدر معرفة
```

---

## 7. حدود انتقالية مسموح بها (Transitional Boundaries)

أثناء C2-A-S2.1 (تحويل TypeContext)، هذه الحدود مسموح بها مؤقتًا:

| الحد | مسموح | بعد C2-A |
|------|-------|----------|
| ArenaToMir يقرأ TypeId من SemanticArena | ✅ | ✅ دائمًا |
| ArenaToMir يحوّل ArenaTypeKind → ShahinType | ✅ (مؤقت) | ❌ — عبر type_bridge.rs فقط |
| ArenaToMir يبني TypeId جديدًا | ❌ | ❌ |
| TypeContext يُستخدم للقراءة فقط | ✅ (مؤقت) | ❌ — يُحذف |
| MirToIr يقرأ types من Arena مباشرة | ✅ (مؤقت) | ✅ — عبر Arena API |
