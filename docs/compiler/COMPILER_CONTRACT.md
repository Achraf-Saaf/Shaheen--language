# Compiler Contract — Certification Equivalence

> هذا الملف يحدد **معنى التطابق** (What "identical" means) لكل مرحلة من مراحل الترجمة.
> يُستخدم كمرجع لـ Cross-Pipeline Certification (E1) و Compiler Determinism (E2.5).
>
> بدون هذا العقد، كل مقارنة ستنتج False Positives — اختلافات شكلية لا قيمة لها.
>
> آخر تحديث: 2026-07-18

---

## Certification Level A

Cross-Pipeline Certification يقارن 4 مراحل:

```
Parser ──→ Semantic ──→ MIR ──→ LLVM ──→ Runtime
```

لكل مرحلة: ما يُقارن، وما **يُتجاهل**.

---

## 1. Parser Equivalence

### يُقارن
| البند | التفاصيل |
|-------|----------|
| AST structure | نفس أنواع العقد (NodeKind)، نفس التسلسل الهرمي |
| Statement types | نفس أنواع الجمل (Let, FnDef, Expr, Return, ...) |
| Expression types | نفس أنواع التعابير (Binary, Call, Ident, Lit, ...) |
| Literal values | نفس القيم الحرفية (أعداد: 5، نصوص: "hello") |
| Identifier names | نفس الأسماء |
| Spans | **لا تُقارن** — Old vs Arena تستخدم SourceSpan مختلف |

### يُتجاهل
- `span` offsets/positions (قد تختلف بين المسارين)
- `NodeId` numbers (Arena IDs vs Old AST references)
- Memory layout of AST nodes
- Temporary node wrappers (e.g., Arena boxing)

### قاعدة التطابق
```
old_ast.kind == arena_ast.kind
    && same_statements(old_ast.body, arena_ast.body)
    && same_expressions(old_ast.exprs, arena_ast.exprs)
```

---

## 2. Semantic Equivalence

### يُقارن
| البند | التفاصيل |
|-------|----------|
| Type assignments | كل تعبير له نفس النوع في كلا المسارين |
| Symbol resolution | كل Identifier يُحل إلى نفس التصريح |
| Error count | نفس عدد الأخطاء الدلالية |
| Error messages | نفس النصوص والمحتوى (ترتيب الأخطاء قد يختلف) |

### يُتجاهل
- Error order (إذا كانت الأخطاء في مواضع مختلفة قد تظهر بترتيب مختلف)
- Internal type IDs (`TypeId` numbers قد تختلف)
- Scope stack internals

### قاعدة التطابق
```
same_types(old_semantic, arena_semantic)
    && same_symbols(old_semantic, arena_semantic)
    && same_error_count(old_semantic, arena_semantic)
```

---

## 3. MIR Equivalence

### يُقارن
| البند | التفاصيل |
|-------|----------|
| Functions | نفس الأسماء، نفس التوقيعات |
| Control flow | نفس الـ Basic blocks، نفس الحواف (edges) |
| Locals | نفس العدد، نفس الأنواع |
| Instructions | نفس الـ opcodes، نفس المعاملات (بعد تسوية الأسماء) |
| Terminators | نفس النوع (Return, Goto, SwitchInt, ...) |
| Operand types | نفس الأنواع للمعاملات |
| Constants | نفس القيم الثابتة |

### يُتجاهل
- Block IDs/Labels (تختلف: Old تستخدم `BlockId(0..n)`, Arena قد تختلف)
- Local IDs (أرقام `LocalId` قد تختلف)
- Temp variable names (مثل `%tmp`, `%1` — غير مهمة)
- Dominator info, Loop info, Analysis results
- SSA form (أسماء القيم بعد SSA construction)

### قاعدة التطابق
نُطبّق `normalize_mir()` قبل المقارنة:
```
normalize_mir(old_mir) == normalize_mir(arena_mir)
```

حيث `normalize_mir`:
- يُعيد ترقيم الـ Block IDs (0..n بدون فجوات)
- يُعيد ترقيم الـ Local IDs (مع الحفاظ على `param_count`)
- يُرتب الـ Blocks (بترتيب topologique أو canonical)
- يُجرد الـ metadata والـ debug info

---

## 4. LLVM IR Equivalence

### يُقارن
| البند | التفاصيل |
|-------|----------|
| Function signatures | `define <type> @name(<params>)` — نفسها |
| Instruction opcodes | `add`, `sub`, `call`, `load`, `store`, `alloca`, `br`, `ret`, ... |
| Operand types | `i64`, `i32`, `ptr`, `[N x T]`, `%struct.Name` |
| Control flow | نفس الـ labels, branches, phi nodes |
| Constants | نفس `i64 42`, `i8* null`, `@global_name` |
| Struct types | نفس التعريفات (`%struct.Name = type { ... }`) |

### يُتجاهل
- **Temporary names**: `%1`, `%tmp`, `%t0`, `%2` → كل أسماء SSA values
- **Block labels**: `bb1`, `entry`, `L0`, `if_then` → كل أسماء Basic blocks
- **Metadata**: `!dbg`, `!tbaa`, `!prof`, `!alias.scope` → كل `!<number>` references
- **Debug info**: `#dbg_declare`, `#dbg_value` → كل ما يخص debug
- **NUW/NSW flags**: `add nuw`, `sub nsw` → قد تختلف بين المسارين
- **Alignment hints**: `align 4`, `align 8` → قد تختلف
- **DLL storage**: `dso_local` → غير مهم
- **Attribute groups**: `#0 = { ... }` → ترتيب الـ attributes قد يختلف
- **Order of globals**: ترتيب التصريحات العامة قد يختلف
- **Comment lines**: `; ModuleID = ...` → تُتجاهل

### قاعدة التطابق
قبل المقارنة، نُمرّر LLVM IR عبر **`canonicalize_llvm_ir()`**:
```python
canonicalize_llvm_ir(old_ir) == canonicalize_llvm_ir(arena_ir)
```

حيث `canonicalize_llvm_ir`:
```python
def canonicalize_llvm_ir(ir: str) -> str:
    # 1. إزالة كل أسطر التعليقات
    ir = remove_comments(ir)
    # 2. إزالة metadata (!<number>...)
    ir = remove_metadata(ir)
    # 3. إعادة تسمية SSA values (%1 → %v0, %2 → %v1, ...)
    ir = rename_ssa_values(ir)
    # 4. إعادة تسمية Basic blocks (entry → bb0, L0 → bb1, ...)
    ir = rename_blocks(ir)
    # 5. إزالة NUW/NSW/align/dso_local modifiers
    ir = remove_optional_modifiers(ir)
    # 6. ترتيب الـ globals أبجدياً
    ir = sort_globals(ir)
    return ir
```

---

## 5. Runtime Equivalence

### يُقارن
| البند | التفاصيل |
|-------|----------|
| stdout | **يجب أن يكون متطابقاً بايت-بالتحديد** |
| stderr | **يجب أن يكون متطابقاً** (قد يكون فارغاً في النجاح) |
| Exit code | **يجب أن يكون متطابقاً** (`0` للنجاح، `non-zero` للفشل) |
| Execution time | **لا يُقارن** (قد يختلف بين المسارين بسبب التحسينات) |

### قاعدة التطابق
```
compile_and_run(old_pipeline, source) == compile_and_run(arena_pipeline, source)
```
أي:
```
stdout_old == stdout_arena
    && stderr_old == stderr_arena
    && exit_code_old == exit_code_arena
```

---

## 6. Certification Table

| Stage | Comparators | Ignored | Normalizer Required |
|-------|-------------|---------|-------------------|
| Parser | NodeKind hierarchy, Statement/Expr types, Ident names, Literals | Spans, NodeIds, memory layout | No |
| Semantic | Types, Symbol resolution, Error count/messages | Error order, internal IDs | No |
| MIR | Functions, CFG, Locals, Opcodes, Operands, Constants | Block/Local IDs, SSA names, analysis results | `normalize_mir()` |
| LLVM IR | Signatures, Opcodes, Types, CFG, Constants, Struct defs | Temp names, Block labels, Metadata, Debug, NUW/NSW | `canonicalize_llvm_ir()` |
| Runtime | stdout bytes, stderr bytes, exit code | Execution time, memory usage | No |

---

## 7. Diagnostic Flow

```
إذا اختلف LLVM:
    ←
    تحقق من MIR:
    إذا MIR مختلف ← المشكلة في MIR generation (arena_to_mir vs ast_to_mir)
    إذا MIR متطابق ← المشكلة في LLVM codegen (mir_to_ir)

إذا اختلف MIR:
    ←
    تحقق من Semantic:
    إذا Semantic مختلف ← المشكلة في Semantic analysis
    إذا Semantic متطابق ← المشكلة في MIR lowering

إذا اختلف Runtime:
    ←
    تحقق من LLVM حتى Parser ← الـ layer الأول الذي يختلف يحدد مكان الخلل
```

هذا يوفر **تحديداً تلقائياً لطبقة المشكلة** (Layer Localization) عند فشل Certification.

---

## 8. Certification Levels (Future)

| Level | Scope |
|-------|-------|
| **A** | Cross-Pipeline: Old vs Arena متطابقان |
| **B** | Specification: كل Feature مطابق للمواصفة |
| **C** | Regression: لا Regression في الـ Features المعتمدة |
| **D** | Performance: لا تدهور أداء يتجاوز 5% |
| **E** | Security: لا ثغرات معروفة في الـ Memory safety |
