# Shahin Compiler Contract — المواصفة الرسمية للمترجم

> هذا الملف هو **مصدر الحقيقة الوحيد** (Single Source of Truth).  
> منه يُشتق: Verifier Rules · Conformance Tests · Pass Dependencies · Documentation

---

## 1. Lexer

| الخاصية | القيمة |
|----------|--------|
| **Input** | `source: String` |
| **Output** | `tokens: Vec<Token>` |
| **Guarantees** | ✅ كل Token له `Span` (سطر، عمود)  
✅ كل Token له `kind` محدد (Keyword, Ident, Number, ...)  
✅ الأحرف غير المعروفة تُسجل كـ `Error` tokens لا توقف التحليل  
✅ يتم تخطي التعليقات (// و /* */) والمسافات البيضاء |
| **Does NOT guarantee** | ❌ صحة النحو  
❌ معنى البرنامج  
❌ نطاق الرموز |
| **Failure** | `LexerError` — حرف غير معروف لا يمكن تجاهله |
| **Complexity** | Time: `O(n)` · Memory: `O(n)` (n = طول المصدر) |
| **Invariants** | `tokens.len() >= 1` (دائماً يحتوي على EOF token) |
| **Verification Level** | Level 1 — Structural |

---

## 2. Parser

| الخاصية | القيمة |
|----------|--------|
| **Input** | `tokens: Vec<Token>` |
| **Output** | `program: Program (AST)` |
| **Requires** | ✅ Lexer guarantees |
| **Guarantees** | ✅ كل `Node` له `Span`  
✅ شجرة AST صحيحة نحوياً حسب Grammar 1.0  
✅ لا يوجد `null` children — العقد الفارغة غير مسموح بها  
✅ Parent pointers سليمة (child → parent)  
✅ الأولوية والترابط (Precedence & Associativity) مطبقة Correctly |
| **Does NOT guarantee** | ❌ الأنواع (Types)  
❌ تحليل الأسماء (Name resolution)  
❌ الملكية (Ownership)  
❌ الصحة الدلالية |
| **Failure** | `ParseError` — بناء غير صحيح (عدم تطابق grammar) |
| **Complexity** | Time: `O(n)` · Memory: `O(n)` (n = عدد الـ tokens) |
| **Invariants** | `program.statements.len() >= 0`  
كل Identifier يشير إلى `Span` في المصدر الأصلي |
| **Verification Level** | Level 1 — Structural |

---

## 3. Normalizer

| الخاصية | القيمة |
|----------|--------|
| **Input** | `program: Program (AST)` |
| **Output** | `normalized: Program` |
| **Requires** | ✅ Parser guarantees |
| **Guarantees** | ✅ الأسماء الطبيعية (Arabic → normalized form)  
✅ إزالة السكر النحوي (Syntactic sugar) إن وجد  
✅ الهيكل مطابق للـ Grammar الرسمي |
| **Does NOT guarantee** | ❌ الصحة الدلالية  
❌ الأنواع |
| **Complexity** | Time: `O(n)` · Memory: `O(n)` |
| **Preserves** | الـ Spans الأصلية · العدد الإجمالي للعقد قد يتغير (بسبب desugaring) |
| **Verification Level** | Level 1 — Structural |

---

## 4. Semantic Analysis

| الخاصية | القيمة |
|----------|--------|
| **Input** | `program: Program` |
| **Output** | `TypeMap, SymbolMap, ScopeMap, errors: Vec<SemanticError>` |
| **Requires** | ✅ Normalizer guarantees |
| **Guarantees** | ✅ كل تعبير له `TypeId`  
✅ كل Identifier محسوم (Resolved) إلى تصريح  
✅ كل Scope صحيح (متطابق الفتح والإغلاق)  
✅ أنواع العوامل (Binary, Unary, Call, ...) متوافقة  
✅ الدوال والهياكل معرفة قبل الاستخدام |
| **Does NOT guarantee** | ❌ الملكية (Ownership)  
❌ زمن الحياة (Lifetimes)  
❌ تحسين الأداء |
| **Failure** | `SemanticError` — خطأ نوعي، اسم غير معروف، تعارض |
| **Complexity** | Time: `O(n)` typical · Memory: `O(n + s)` (s = عدد النطاقات) |
| **Invalidates** | Nothing (phase is additive) |
| **Preserves** | AST structure · Spans |
| **Verification Level** | Level 1 — Structural + Level 2 — Semantic |

---

## 5. Ownership Analysis

| الخاصية | القيمة |
|----------|--------|
| **Input** | `program: Program, TypeMap, SymbolMap` |
| **Output** | `OwnershipAnnotations, errors: Vec<OwnershipError>` |
| **Requires** | ✅ Semantic guarantees |
| **Guarantees** | ✅ لا يوجد Use-after-move  
✅ لا يوجد Double-free  
✅ لا يوجد Borrow مع Lifetime غير صحيح  
✅ الملكية محفوظة عبر استدعاءات الدوال  
✅ قواعد الـ Borrowing مطبقة:  
 - قارن واحد (Immutable borrow) أو قارن متعدد  
 - قارن متغير واحد (Mutable borrow) واحد فقط |
| **Does NOT guarantee** | ❌ تحسين التخصيص (Stack vs Heap)  
❌ تخصيص الذاكرة النهائي |
| **Failure** | `OwnershipError` — انتهاك قواعد الملكية أو الـ Borrowing |
| **Complexity** | Time: `O(n × b)` (n = عدد المتغيرات, b = عدد الـ Blocks)  
Memory: `O(n)` |
| **Preserves** | الـ TypeMap · الـ SymbolMap · AST structure |
| **Verification Level** | Level 2 — Ownership |

---

## 6. Arena Construction (Arena AST)

| الخاصية | القيمة |
|----------|--------|
| **Input** | `normalized: Program, InternPool` |
| **Output** | `arena: Arena<Node>, root: NodeId` |
| **Requires** | ✅ Normalizer guarantees |
| **Guarantees** | ✅ كل Node في Arena واحد  
✅ Arena تخصيص خطي (Linear allocation)  
✅ InternPool يحوي كل Symbol مرة واحدة |
| **Complexity** | Time: `O(n)` · Memory: `O(n)` |
| **Preserves** | Structure البرنامج بالكامل (لكن في تمثيل مختلف) |
| **Verification Level** | Level 1 — Structural |

---

## 7. MIR Generation

| الخاصية | القيمة |
|----------|--------|
| **Input** | `program/Arena, TypeMap, SymbolMap, OwnershipAnnotations` |
| **Output** | `functions: Vec<MirFunction>` |
| **Requires** | ✅ Semantic guarantees  
✅ Ownership guarantees |
| **Guarantees** | ✅ كل `Local` مُعلَن مع `TypeId`  
✅ لا يوجد Identifier غير محلول  
✅ الـ Control flow النظمي (if, while, for, ...) مُخفَّض إلى `Goto`/`SwitchInt`  
✅ معلومات الملكية محفوظة (Move vs Copy)  
✅ كل دالة لها `entry` block واحد  
✅ `param_count` <= `locals.len()` |
| **Does NOT guarantee** | ❌ SSA form  
❌ شكل قانوني (Canonical form)  
❌ تحسين |
| **Failure** | `MirGenerationError` — فشل في خفض تعبير أو بنية |
| **Complexity** | Time: `O(n)` · Memory: `O(n + b)` (b = عدد blocks) |
| **Invariants** | كل Block له terminator واحد بالضبط  
الـ terminator هو آخر تعليمة في الـ Block  
كل الـ Locals لها `local_id` unique ضمن الدالة |
| **Preserves** | Ownership semantics · Type information |
| **Verification Level** | Level 1 — Structural + Level 2 — Ownership |

---

## 8. MIR Canonicalizer

| الخاصية | القيمة |
|----------|--------|
| **Input** | `functions: Vec<MirFunction>` |
| **Output** | `canonical: Vec<MirFunction>` |
| **Requires** | ✅ MIR Generation guarantees (MIR صحيح) |
| **Guarantees** | ✅ لا يوجد Blocks فارغة  
✅ الـ Linear blocks مدمجة  
✅ الـ Terminators قانونية (Canonical form)  
✅ الـ Branches قانونية  
✅ الـ Constants قانونية  
✅ الـ Structs القانونية  
✅ الوصول إلى نقطة ثابتة (Fixpoint) |
| **Preserves** | ✅ CFG semantics  
✅ Ownership semantics  
✅ Type information  
✅ معنى البرنامج (Semantic equivalence) |
| **Complexity** | Time: `O(b × i)` worst (b = blocks, i = iterations to fixpoint)  
Memory: `O(b)` |
| **Invalidates** | Dominators · LoopInfo · Liveness · AliasAnalysis (إذا وجدت) |
| **Verification Level** | Level 1 — Structural |

---

## 9. SSA Construction

| الخاصية | القيمة |
|----------|--------|
| **Input** | `canonical: Vec<MirFunction>` |
| **Output** | `ssa: Vec<MirFunction>` (في SSA form) |
| **Requires** | ✅ Canonical MIR guarantees  
✅ CFG analysis  
✅ Dominators analysis |
| **Guarantees** | ✅ كل Local يُعرَّف مرة واحدة بالضبط (static single assignment)  
✅ φ (Phi) nodes في نقاط الـ dominance frontiers  
✅ لا توجد تعريفات متداخلة لنفس الـ Local |
| **Preserves** | ✅ CFG structure  
✅ Ownership semantics  
✅ Type information |
| **Complexity** | Time: `O(E × log V)` (E = edges, V = vertices) · Memory: `O(V + E)` |
| **Invalidates** | Liveness · AliasAnalysis · MemorySSA |
| **Verification Level** | Level 3 — SSA |

---

## 10. Optimization Passes

### 10.1 Constant Folding

| الخاصية | القيمة |
|----------|--------|
| **Guarantees** | ✅ الثوابت الحرفية مطبقة (e.g. `2 + 3` → `5`)  
✅ النتائج في نطاق النوع (No overflow without semantics change) |
| **Preserves** | CFG · Dominators · Ownership · Types |
| **Invalidates** | Liveness · Value Numbering |
| **Complexity** | Time: `O(I)` (I = instructions) · Memory: `O(1)` |

### 10.2 Dead Code Elimination (DCE)

| الخاصية | القيمة |
|----------|--------|
| **Guarantees** | ✅ الكتل غير الواصلة (Unreachable) تُحذف  
✅ التعليمات بدون تأثير (No side effects) وغير مستخدمة تُحذف  
✅ الـ StorageLive/Dead للـ Locals الميتة تُحذف |
| **Preserves** | Ownership · Types · Spans |
| **Invalidates** | Dominators · LoopInfo · Liveness · AliasAnalysis · MemorySSA |
| **Complexity** | Time: `O(B + I)` · Memory: `O(B)` |

### 10.3 Copy Propagation

| الخاصية | القيمة |
|----------|--------|
| **Guarantees** | ✅ `x = y` → كل استخدامات `x` تُستبدل بـ `y` مباشرة  
✅ لا يغير عدد الـ Locals (قد يزيد عدد الاستخدامات) |
| **Preserves** | CFG · Ownership · Types |
| **Invalidates** | Liveness · AliasAnalysis |
| **Complexity** | Time: `O(U)` (U = uses) · Memory: `O(1)` |

### 10.4 Global Value Numbering (GVN)

| الخاصية | القيمة |
|----------|--------|
| **Requires** | ✅ CFG analysis |
| **Guarantees** | ✅ أي تعبيرين لهما نفس Value Number → أحدهما زائد ويُستبدل  
✅ لا يغير معنى البرنامج |
| **Preserves** | CFG · Ownership · Types · Spans |
| **Invalidates** | Liveness · AliasAnalysis · MemorySSA · EscapeAnalysis |
| **Complexity** | Time: `O(B × I × V)` worst · Memory: `O(V)` (V = value numbers) |

### 10.5 Loop Invariant Code Motion (LICM)

| الخاصية | القيمة |
|----------|--------|
| **Requires** | ✅ CFG analysis  
✅ Dominators analysis  
✅ LoopInfo analysis |
| **Guarantees** | ✅ التعليمات الثابتة داخل الحلقة تُنقل إلى Preheader  
✅ لا تُنقل التعليمات ذات الـ Side effects |
| **Preserves** | ✅ Semantic equivalence  
✅ Ownership · Types |
| **Invalidates** | Dominators · LoopInfo · Liveness · AliasAnalysis · MemorySSA |
| **Complexity** | Time: `O(B × I)` worst · Memory: `O(I)` |

---

## 11. MIR Verifier

| الخاصية | القيمة |
|----------|--------|
| **Input** | `functions: Vec<MirFunction>, level: VerificationLevel` |
| **Output** | `result: MirValidationResult` |
| **Levels** | Level 1 — **Structural**: Blocks, Terminators, CFG, Locals in range  
Level 2 — **Ownership**: Move/Copy correctness, Borrow rules  
Level 3 — **SSA**: Phi nodes, Dominance, Unique defs  
Level 4 — **Optimization**: LICM assumptions, GVN assumptions  
Level 5 — **Backend**: LLVM-specific invariants |
| **Guarantees** | ✅ كل خطأ يُكتشف مع `block: Option<BlockId>`, `instruction: Option<usize>`  
✅ التحذيرات لا تمنع التجميع |
| **Complexity** | Time: `O(B + I)` لكل Level · Memory: `O(B + L)` (L = locals) |

---

## 12. LLVM IR Codegen (MIR → LLVM)

| الخاصية | القيمة |
|----------|--------|
| **Input** | `functions: Vec<MirFunction>, TypeContext, StructMap` |
| **Output** | `ir: String` (LLVM IR text) |
| **Requires** | ✅ MIR صحيح (اجتاز Verifier) |
| **Guarantees** | ✅ كل Local يُخفض إلى SSA value في LLVM  
✅ كل الهياكل (Structs) تُعرَّف كـ LLVM struct types  
✅ استدعاءات الدوال تُخفض إلى `call` في LLVM  
✅ الـ Control flow يُخفض إلى LLVM branches/phis  
✅ كل MIR type له LLVM type مطابق |
| **Does NOT guarantee** | ❌ تحسينات LLVM (هي مسؤولية LLVM)  
❌ ترتيب محدد للـ Basic blocks |
| **Failure** | `CodegenError` — نوع MIR غير قابل للتمثيل في LLVM |
| **Complexity** | Time: `O(B + I)` · Memory: `O(B + S)` (S = struct types) |
| **Preserves** | ✅ البرنامج semantics (نفس المُدخلات → نفس المُخرجات) |
| **Verification Level** | Level 5 — Backend |

---

## 13. LLVM Optimization & Code Generation

| الخاصية | القيمة |
|----------|--------|
| **Input** | `ir: String` (LLVM IR) |
| **Output** | `object: Vec<u8>` (ملف كائن) |
| **Responsibility** | LLVM `opt` + `llc` (خارج نطاق Shahin) |
| **Shahin guarantees** | ✅ الـ IR المُرسل صحيح نحوياً لـ LLVM  
✅ Shahin تتحقق من نجاح عملية `llc` |
| **Failure** | `LLVMError` — فشل في تجميع LLVM |

---

## الخلاصة — تدفق الـ Guarantees

```
Lexer ──→ Parser ──→ Normalizer ──→ Semantic ──→ Ownership ──→ Arena ──→ MIR Gen
  │          │            │              │             │           │          │
  └─Tokens───┘──AST──────┘──Norm──────┘──TypeMap──┘──OwnAnnot──┘──Arena───┘

MIR Gen ──→ Canonicalizer ──→ SSA ──→ [Optimizer] ──→ Verifier ──→ LLVM Codegen
    │             │               │          │             │              │
    └──MIR───────┘──CanonMIR─────┘──SSA────┘──OptMIR────┘──Verified────┘──LLVM IR
```

كل مرحلة تبني على ضمانات المرحلة السابقة. إذا اجتازت جميع المراحل، فالبرنامج النهائي مطابق دلالياً للمصدر.
