# Unsupported Features — الميزات غير المدعومة

> هذا الملف يسجل الميزات المعروفة **غير المدعومة** في Shahin Compiler.
>
> كل ميزة هنا إما:
> - `Planned` — مخطط لها في مرحلة قادمة
> - `Partial` — مدعومة جزئياً (موضّح القسم الناقص)
> - `Deprecated` — أزيلت أو استُبدلت
>
> آخر تحديث: 2026-07-18

---

## SPEC-010 — Ownership (الملكية) — Partial

### State
`Partial`

### What works
- Copy vs Move semantics
- Shared borrow `&T`
- Mutable borrow `&mut T`
- Dereference `*T`
- Basic borrow checking (one mutable XOR many shared)
- Function parameters with references

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| NLL (Non-Lexical Lifetimes) | ✅ Implemented | `src/nll.rs` | ✅ Done |
| Closure capture analysis | ✅ Implemented | `src/closure_capture.rs` | ✅ Done |
| Higher-ranked trait bounds (HRTB) | ❌ Not implemented | Requires trait system | Phase G |
| Send/Sync auto-traits | ❌ Not implemented | Requires trait system | Phase G |
| Polonius borrow checker v2 | ⚠ Partial | `src/polonius.rs` exists, not the default | Phase F |

---

## SPEC-011 — Closures (الإغلاقات) — Partial

### State
`Partial`

### What works
- Closure creation `\|x\| { x + 1 }`
- Capture by reference (default)
- Capture by value (`نقل` keyword)
- Closure as function argument

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Fn/FnMut/FnOnce trait hierarchy | ❌ Not implemented | Requires trait system | Phase G |
| Closure as return type | ❌ Not implemented | Requires `impl Trait` | Phase G |
| Boxed closure (`Box<dyn Fn>`) | ❌ Not implemented | Requires trait objects | Phase G |

---

## SPEC-012 — Error Handling (معالجة الأخطاء) — Partial

### State
`Partial`

### What works
- `حاول`/`امسك` syntax
- `ارم` syntax
- `?` operator syntax
- Try/catch scoping in semantic analysis

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Runtime unwinding | ❌ Not implemented | No landing pad in LLVM backend yet | Phase F |
| Custom error types | ❌ Not implemented | Requires trait system | Phase G |
| `?` in `main` function | ❌ Not implemented | Requires error type conversion | Phase G |
| Catch with binding `امسك(خطأ)` | ⚠ Partial | Syntax exists, binding not fully tested | Phase F |

---

## SPEC-013 — Generics (العامة) — Partial

### State
`Partial`

### What works
- Generic function type parameters `دالة foo[T](x: T)`
- Generic struct type parameters `هيكل صندوق[T]`
- Monomorphization (basic)
- Generic function calls with explicit type `foo[عدد](5)`

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Trait bounds on generics `<T: قابل_للطباعة>` | ❌ Not implemented | Requires trait system integration | Phase G |
| Const generics `<T, const N: عدد>` | ❌ Not implemented | Complex type system feature | Phase G |
| Generic associated types | ❌ Not implemented | Requires full trait system | Phase G |
| Type inference on generic calls | ❌ Not implemented | Requires Hindley-Milner | Phase G |
| Lifetime parameters `<'a>` | ❌ Not implemented | Not part of current design | Phase G |

---

## SPEC-014 — Traits (السمات) — Partial

### State
`Partial`

### What works
- Trait definition `سمة <name> { fn signatures }`
- Impl for struct `تنفيذ <trait> لـ <type>`
- Static dispatch (direct method call on concrete type)
- Self type `ذات`

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Trait bounds on generics | ❌ Not implemented | Requires `T: Trait` syntax in generics | Phase G |
| Dynamic dispatch (`dyn Trait`) | ❌ Not implemented | No vtable generation | Phase G |
| Default trait methods | ❌ Not implemented | Requires full trait resolution | Phase G |
| Associated types in traits | ❌ Not implemented | Advanced trait feature | Phase G |
| Trait coherence/orphan rules | ❌ Not implemented | Requires trait resolution engine | Phase G |
| Supertraits (trait inheritance) | ❌ Not implemented | Requires trait resolution | Phase G |

---

## SPEC-018 — Imports and Modules (الاستيراد) — Partial

### State
`Partial`

### What works
- Single file import `استورد "module.sha"`
- Stdlib prelude import

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Module nesting (submodules) | ❌ Not implemented | Package manager needed | Phase H |
| Re-exports (`pub use`) | ❌ Not implemented | Module system incomplete | Phase H |
| Selective import (`استورد { item }`) | ❌ Not implemented | Module system incomplete | Phase H |
| Package manager integration | ❌ Not implemented | No package registry | Phase H |

---

## SPEC-019 — Standard Library (المكتبة القياسية) — Partial

### State
`Partial`

### What works
- `اطبع()` — print to stdout
- `ادخل()` — read from stdin
- Basic types: `عدد` (int), `نص` (string), `منطقي` (bool), `عائم` (float), `حرف` (char), `فارغ` (null)

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| String manipulation (length, split, join) | ❌ Not implemented | Stdlib incomplete | Phase H |
| Collection types (Vec, Map, Set) | ❌ Not implemented | Stdlib incomplete | Phase H |
| File I/O | ❌ Not implemented | Stdlib incomplete | Phase H |
| Math functions (sqrt, sin, cos, etc.) | ❌ Not implemented | Stdlib incomplete | Phase H |
| Time/Date functions | ❌ Not implemented | Stdlib incomplete | Phase H |
| JSON/Serialization | ❌ Not implemented | Stdlib incomplete | Phase H |

---

## SPEC-020 — FFI (الواجهة الخارجية) — Planned

### State
`Planned`

### What works
- `خارجي` keyword exists in lexer
- Basic extern function declaration syntax

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Extern function parsing | ❌ Not implemented | Parser incomplete for extern | Phase F |
| C ABI calling convention | ❌ Not implemented | LLVM backend missing ABI | Phase F |
| FFI safety checks | ❌ Not implemented | Requires unsafe blocks | Phase F |
| Linker integration | ❌ Not implemented | Requires build system | Phase H |

---

## SPEC-021 — Unsafe (الكتابة غير الآمنة) — Planned

### State
`Planned`

### What works
- `غير_آمن` and `مباشر` keywords in lexer

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Unsafe block parsing | ❌ Not implemented | Parser incomplete | Phase F |
| Raw pointer dereference | ❌ Not implemented | Memory model incomplete | Phase F |
| Unsafe function calls | ❌ Not implemented | Safety checking incomplete | Phase F |
| Inline assembly | ❌ Not implemented | Advanced feature | Phase H |

---

## SPEC-022 — Async (البرمجة اللامتزامنة) — Planned

### State
`Planned`

### What works
- `تزامني` and `انتظر` keywords in lexer

### What's missing
| Sub-feature | Status | Reason | ETA |
|-------------|--------|--------|-----|
| Async function parsing | ❌ Not implemented | Parser incomplete | Phase G |
| Await expression | ❌ Not implemented | Requires coroutine support | Phase G |
| Async runtime | ❌ Not implemented | Requires full async infrastructure | Phase G |
| Coroutine state machine in MIR | ❌ Not implemented | MIR generator incomplete | Phase G |

---

## Complete Gap Analysis

| Priority | Feature | Gap | Impact | ETA |
|----------|---------|-----|--------|-----|
| 🔴 High | SPEC-013 Trait bounds | Cannot constrain generics | Blocks generic programming | Phase G |
| 🔴 High | SPEC-014 Dynamic dispatch | No `dyn Trait` or vtables | Limits polymorphism | Phase G |
| 🟡 Medium | SPEC-012 Runtime unwinding | No panic/unwind mechanism | Error handling incomplete | Phase F |
| 🟡 Medium | SPEC-020 FFI | Cannot call C libraries | Real-world usage blocked | Phase F |
| 🟢 Low | SPEC-021 Unsafe | No raw pointer operations | Advanced systems programming blocked | Phase F |
| 🟢 Low | SPEC-022 Async | No concurrency support | Web/network programming blocked | Phase G |
| 🟢 Low | SPEC-018 Module nesting | Single file only | Project organization limited | Phase H |
| 🟢 Low | SPEC-019 Stdlib expansion | Minimal built-in functions | Developer productivity | Phase H |
