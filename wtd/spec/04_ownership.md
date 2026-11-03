# 04 Ownership Specification (Frozen Contract)

> **Status:** 🧊 FROZEN — v1.1.0 (LS-1.1.0) — amendment LS-1.1.0 (2026-11-02, C3): by-value call arguments are reads; see §4.2 and §12
> **Freeze Date:** 2026-07-20
> **Owner:** Shahin Compiler Engineering
> **Change Procedure:** See §9 (Change Management) — any deviation requires ADR approval + regression test + certification re-run.

---

## 1. Objective

This document defines the **formal, frozen contract** for value ownership in Shahin.
It is the single source of truth for move semantics, borrowing, lifetimes, NLL,
partial moves, field-level borrows, closure capture, and copy types.

**Any compiler behavior that deviates from this contract is a certification failure.**

---

## 2. Core Principles (INV-MEM)

| ID | Principle | Guarantee |
|----|-----------|-----------|
| INV-MEM-01 | No Undefined Behavior | All memory operations are well-defined at the language level |
| INV-MEM-02 | Ownership is Explicit | Every value has a single owner at any point in time |
| INV-MEM-03 | Borrowing is Safe | Borrows are compile-time checked to prevent data races & use-after-free |
| INV-MEM-04 | Deterministic Destruction | Drop order is deterministic and follows a well-defined contract |
| INV-MEM-05 | No Use-After-Move | Using a value after it has been moved is a compile-time error |
| INV-MEM-06 | No Use-After-Drop | Using a value after it has been dropped is a compile-time error |
| INV-MEM-07 | No Data Races | Concurrent mutable access to the same data is prevented at compile time |
| INV-MEM-08 | No Memory Leaks | All allocated memory is freed when its owner goes out of scope |
| INV-MEM-09 | No Double-Free | Ownership guarantees prevent double-free errors |
| INV-MEM-10 | No Dangling Pointers | Lifetime tracking ensures pointers always point to valid data |

---

## 3. Type Categories & Ownership Profile

### 3.1 Primitive Types (Copy)

| Type | Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|------|-----------|------|--------|------|--------|-------|----------|
| عدد (Number) | Stack | Copy | &T only | No-op | Free | Multiple | 'static |
| منطقي (Boolean) | Stack | Copy | &T only | No-op | Free | Multiple | 'static |
| حرف (Character) | Stack | Copy | &T only | No-op | Free | Multiple | 'static |
| بايت (Byte) | Stack | Copy | &T only | No-op | Free | Multiple | 'static |
| عائم (Float) | Stack | Copy | &T only | No-op | Free | Multiple | 'static |

### 3.2 Built-in Copy Trait (نسخ_مباشر)

Types implementing `نسخ_مباشر` are **copied** instead of moved.

Built-in copy types: `عدد`, `صحيح32`, `صحيح64`, `عائم`, `عائم32`, `عائم64`, `منطق`, `بايت`, `حرف`.

```shahin
متغير أ = 10
متغير ب = أ   // نسخ — أ تبقى صالحة
اطبع_عدد(أ)   // ✅ صحيح
اطبع_عدد(ب)   // ✅ صحيح
```

### 3.3 String (نص) — Move

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| Heap data + Stack struct | Move semantics | &str / &mut str | Heap freed | Free | Multiple &T, one &mut T | Non-'static |

```shahin
متغير أ = "أصلية"
متغير ب = أ          // نقل — أ أصبحت غير صالحة
اطبع_نص(ب)           // ✅ صحيح
// اطبع_نص(أ)        // ❌ خطأ: استخدام قيمة منقولة
```

### 3.4 Array (مصفوفة)

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| Stack (inline) / Heap (boxed) | Copy for inline, Move for boxed | &[T] / &mut [T] | Elements dropped in reverse | Free | Multiple &T, one &mut T | 'static (inline) / Non-'static (boxed) |

### 3.5 Slice (شريحة)

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| None (view) | Copy (view) | Always a borrow | No-op | Must not exceed source | Multiple &T, one &mut T | Non-'static (borrowed) |

### 3.6 Pointer (مؤشر)

| Type | Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime | Safety |
|------|-----------|------|--------|------|--------|-------|----------|--------|
| Raw (مؤشر_خام) | None (address) | Copy | N/A | No-op | Free | Multiple (unsafe) | 'static | Requires `unsafe` to deref |
| Safe (مؤشر_آمن) | None (address) | Copy | N/A | No-op | Free | Multiple | Tracked | Bounds-checked on deref |

### 3.7 Reference (مرجع)

| Type | Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime | Safety |
|------|-----------|------|--------|------|--------|-------|----------|--------|
| &T (Immutable) | None | Copy | Immutable borrow | No-op | Free | Multiple | Non-'static | Compile-time borrow check |
| &mut T (Mutable) | None | Copy | Mutable borrow | No-op | Free | Exclusive | Non-'static | Compile-time borrow check |

### 3.8 Struct (هيكل)

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| Stack (inline) / Heap (boxed fields) | Move if any field is move; Copy if all fields copy | &Struct / &mut Struct, field-level | Fields dropped in reverse declaration | Free | Multiple &T, one &mut T, field-level rules | Non-'static if any field non-'static |

### 3.9 Enum (تعداد)

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| Stack (discriminant+data) / Heap (boxed variant) | Move if any variant move; Copy if all copy | &Enum / &mut Enum, variant-level | Variant data dropped by discriminant | Free | Multiple &T, one &mut T, variant-level rules | Non-'static if any variant non-'static |

### 3.10 Trait Object (كائن_صفة)

| Allocation | Move | Borrow | Drop | Escape | Alias | Lifetime |
|-----------|------|--------|------|--------|-------|----------|
| Heap (vtable+data) + Stack (fat pointer) | Move semantics | &dyn Trait / &mut dyn Trait | Concrete drop via vtable | Free | Multiple &T, one &mut T | Non-'static (borrowed) |

---

## 4. Move Semantics

### 4.1 Default Behavior

All values are moved by default when assigned, returned, or stored into a struct-literal field, **unless** the type implements `نسخ_مباشر`. A call argument is **not** a transfer (§4.2, §12).

```shahin
متغير أ = "نص"
متغير ب = أ          // نقل
// اطبع_نص(أ)        // ❌ خطأ: استخدام قيمة منقولة
```

### 4.2 Ownership Transfer Rules

| Context | Behavior |
|---------|----------|
| Function arguments | **Read of caller memory** — a by-value argument is not moved; the caller keeps ownership and may reuse, re-pass, borrow or move it afterwards. The callee receives caller memory, never drops it, and duplicates into every owning destination it fills. (`ADR-OWNERSHIP-ARGUMENT-TRANSFER-01`, C3, 2026-11-02) |
| Return values | Moved out of function |
| Struct fields | Moving a struct moves all its fields |
| Arrays/Slices | Moving an array moves all its elements |
| Assignment | RHS moved into LHS (unless Copy) |

### 4.3 Partial Moves (Field-Level)

Moving a **field** of a struct makes that field invalid, but **other fields remain usable**.

```shahin
هيكل ملف_بيانات { معرف: عدد اسم: نص }
متغير ملف = ملف_بيانات { معرف: 7 اسم: "سري" }
متغير الاسم = ملف.اسم        // نقل حقل الاسم فقط
اطبع_عدد(ملف.معرف)           // ✅ صحيح — معرف لم يُنقل
// اطبع_نص(ملف.اسم)          // ❌ خطأ: حقل منقول
```

**Invariant INV-MOVE-01:** A struct with partially-moved fields cannot be moved as a whole until all moved fields are re-initialized.

```shahin
// ❌ خطأ: ملف.اسم منقول فلا يمكن نقل ملف كامل
// متغير ملف2 = ملف
```

### 4.4 Reassignment After Move

A moved variable **can be re-initialized** and used again.

```shahin
متغير أ = "أول"
متغير ب = أ          // نقل
أ = "ثاني"           // إعادة تهيئة — جائزة
اطبع_نص(أ)           // ✅ صحيح
```

**Invariant INV-MOVE-02:** Reassignment of a moved variable is allowed only when the variable is re-initialized (not merely read).

---

## 5. Borrowing

### 5.1 Grammar

```
borrow ::= '&' IDENTIFIER
mutable_borrow ::= '&mut' IDENTIFIER
```

### 5.2 Borrow Rules (INV-BORROW)

| Rule | Description |
|------|-------------|
| INV-BORROW-01 | At any time, either one mutable borrow **or** any number of shared borrows are allowed |
| INV-BORROW-02 | Borrows must not outlive the owner |
| INV-BORROW-03 | A value MUST NOT be moved while borrowed |
| INV-BORROW-04 | A value MUST NOT be mutated while shared-borrowed |
| INV-BORROW-05 | No two mutable borrows may exist simultaneously |
| INV-BORROW-06 | A mutable borrow is exclusive (no other borrows, shared or mutable) |

### 5.3 Examples

```shahin
// ✅ صحيح: استعارة مشتركة متعددة
متغير أ = 10
متغير ب = &أ
متغير ج = &أ
اطبع_عدد(*ب)
اطبع_عدد(*ج)

// ✅ صحيح: استعارة متبدلة في نطاقها ثم استخدام بعد انتهائها
متغير د = 10
{
    متغير ه = &mut د
    *ه = 30
}
اطبع_عدد(د)   // ✅ صحيح — انتهت الاستعارة المتبدلة

// ❌ خطأ: استعارتان متبدلتان في وقت واحد
// متغير و = &mut د
// متغير ز = &mut د

// ❌ خطأ: استخدام قيمة منقولة بينما مستعارة
// متغير ح = &أ
// متغير ط = أ
```

---

## 6. Lifetimes & NLL

### 6.1 Lifetime Elision Rules

1. Each elided lifetime in input position becomes a fresh lifetime parameter.
2. If there is exactly one input lifetime, it is assigned to all output lifetimes.
3. If there are multiple input lifetimes but one is `&self` or `&mut self`, the lifetime of `self` is assigned to all output lifetimes.

### 6.2 Non-Lexical Lifetimes (NLL)

Shahin uses **NLL** — borrows end at their **last use**, not at the end of the lexical scope.

```shahin
متغير أ = 10
متغير ب = &أ
اطبع_عدد(*ب)          // آخر استخدام للاستعارة
أ = 20                 // ✅ صحيح — انتهت الاستعارة عند آخر استخدام
اطبع_عدد(أ)
```

**Invariant INV-NLL-01:** A borrow is considered active until its last use, and no earlier.

### 6.3 Borrow Scope

- A borrow's scope is the region where it is **live** (from creation to last use).
- Moving/mutating a value is allowed once all active borrows have ended.

---

## 7. Closure Capture

### 7.1 Capture Modes

| Mode | Behavior |
|------|----------|
| By reference (&T) | Closure borrows captured variables immutably |
| By mutable reference (&mut T) | Closure borrows captured variables mutably |
| By value (move) | Closure takes ownership of captured variables |

### 7.2 Rules

- A closure captures variables based on how it uses them (read → &T, write → &mut T, move → value).
- Capture is resolved at compile time; no runtime capture.
- A closure that moves a captured variable consumes it; the outer variable becomes invalid.

**Invariant INV-CLOSURE-01:** Closure capture follows the same borrow rules as regular borrows — no data races, no use-after-move.

---

## 8. Drop & Destruction

### 8.1 Deterministic Drop Order

| Context | Order |
|---------|-------|
| Struct fields | Reverse declaration order |
| Enum variant data | Based on discriminant |
| Array elements | Reverse index order |
| Local variables | Reverse declaration order within scope |

### 8.2 Rules

- Drop is automatic (RAII). No manual drop.
- No double-free: ownership guarantees single drop.
- No use-after-drop: lifetime tracking prevents access to dropped values.

**Invariant INV-DROP-01:** Drop order is deterministic and documented for every type.

---

## 9. Change Management (Freeze Procedure)

> **This is the formal contract. Any change to ownership semantics requires the following procedure.**

### 9.1 Change Classes

| Class | Description | Approval |
|-------|-------------|----------|
| **C1 — Clarification** | Non-semantic (wording, examples, typos) | Doc-only, no ADR |
| **C2 — Bug Fix** | Aligns behavior with this contract | Bug report + regression test |
| **C3 — Semantic Change** | Alters move/borrow/lifetime behavior | ADR + RFC + certification re-run |
| **C4 — Breaking Change** | Removes/alters a frozen guarantee | ADR + RFC + major version bump + certification re-run |

### 9.2 Procedure for C3/C4

1. **Propose:** Write an ADR in `docs/compiler/decisions/` describing the change, rationale, and impact.
2. **Review:** Engineering review against the invariants (§2, §4, §5, §6, §7, §8).
3. **Regression Test:** Add a regression test that documents the new behavior.
4. **Certification:** Re-run the full certification suite (`certs/`). Any ownership invariant violation → failure.
5. **Approve:** Designated maintainer approves the ADR.
6. **Version:** Bump LS version (C3 → minor, C4 → major).
7. **Document:** Update this contract + `MEMORY_MODEL.md`.

### 9.3 Guardrails

- **No silent changes.** Any behavioral deviation must be traceable to an approved ADR.
- **Certification coupling:** Any ownership bug found after freeze → certification failure → must be fixed or explicitly waived via C4.
- **Fuzzing coupling:** Any fuzz-discovered ownership violation is a P0 bug.

---

## 10. Invariant Summary (Complete)

| ID | Invariant |
|----|-----------|
| INV-MEM-01 | No Undefined Behavior |
| INV-MEM-02 | Ownership is Explicit |
| INV-MEM-03 | Borrowing is Safe |
| INV-MEM-04 | Deterministic Destruction |
| INV-MEM-05 | No Use-After-Move |
| INV-MEM-06 | No Use-After-Drop |
| INV-MEM-07 | No Data Races |
| INV-MEM-08 | No Memory Leaks |
| INV-MEM-09 | No Double-Free |
| INV-MEM-10 | No Dangling Pointers |
| INV-MOVE-01 | Partially-moved struct cannot be moved as a whole |
| INV-MOVE-02 | Reassignment of moved var requires re-initialization |
| INV-BORROW-01 | One &mut OR many &T at a time |
| INV-BORROW-02 | Borrows must not outlive owner |
| INV-BORROW-03 | No move while borrowed |
| INV-BORROW-04 | No mutation while shared-borrowed |
| INV-BORROW-05 | No two &mut simultaneously |
| INV-BORROW-06 | &mut is exclusive |
| INV-NLL-01 | Borrow ends at last use |
| INV-CLOSURE-01 | Closure capture follows borrow rules |
| INV-DROP-01 | Drop order is deterministic |

---

## 11. Certification Coupling

This contract is **enforced** by:

1. `tests/ownership/` — ownership unit/integration tests (mod.rs, borrow/, move/, mut/, nll/, partial/, returns/, functions/, loops/)
2. `tests/stress_ownership/` — stress ownership cases (complex_moves.sha)
3. Ownership passes: `src/ownership.rs`, `src/ownership_pass.rs`, `src/ownership_context.rs`, `src/borrow_check.rs`, `src/nll.rs`, `src/move_tracking.rs`, `src/polonius.rs`
4. `certs/` — certification suite (any ownership invariant violation → certification failure)

**A compiler is only certified if it satisfies every invariant in §10.**

---

*"الاستقرار قبل التوسع. الملكية المجمّدة هي العقد الذي لا يُكسر."*

---

## 12. Amendment LS-1.1.0 (2026-11-02) — A by-value call argument is a read

**Class:** C3 (§9.1). **ADR:** `docs/compiler/decisions/ADR-OWNERSHIP-ARGUMENT-TRANSFER-01.md`.
**Regression tests:** `tests/golden/ownership/argument_read_is_legal.sha`,
`tests/golden/ownership/error_function_transfer.sha`, `tests/ownsec_function_namespace.rs`.

§4.1 and the §4.2 "Function arguments" row previously read "moved by default when assigned
**or passed as arguments**" / "Moved into function unless parameter is a reference". That
wording is **unimplementable** under this language's calling convention and is corrected:

1. **A by-value argument is a read of caller memory.** The call site records no move fact,
   the lowered MIR keeps the argument operand `Copy`, and the caller may reuse, re-pass,
   borrow or move the value after the call.
2. **The callee must not null or drop a parameter**, whole or projected: it was handed a
   copy of the caller's representation — for an aggregate containing a `نص`, a copy of the
   pointer into the caller's allocation. Freeing it frees caller memory (measured
   `0xc0000005` / `0xc0000374`). Every owning destination the callee fills from a parameter
   receives its own duplicate (`strdup` / deep copy).
3. **The transfer hosts are exactly three:** `=` assignment, a struct-literal field, `رجع`.
4. **Nothing is weakened:** an explicit `تحرير(س)` on a parameter inside the callee remains
   release-axis counter-evidence and the gate still `REJECT`s (`DBLFREE-RELEASE-U1` / `-R1`).
5. **§4.3 partial moves are unchanged and remain authoritative** — moving a `نص` field does
   invalidate that field. The front end does not yet enforce this (open work item WP-L2);
   the carrier already records the `StructField` host, so the MIR models it.
6. An explicit **consuming parameter** (a transferring call) is not part of this amendment;
   it requires a new ADR plus an ABI change.

Invariants §2 are satisfied: INV-MEM-02 (the caller is the single owner; each duplicate is a
distinct value), INV-MEM-05 (no move is recorded, so no use-after-move is claimed),
INV-MEM-08 (the caller's exactly-once drop stays exactly-once), INV-MEM-09 (the callee must
not release caller memory).

**Certification re-run (§9.2 step 4):** tracked in
`docs/compiler/AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md`; the corpus gate over
`compiler/combined.sha` is `Accept` with unchanged counters (see the ADR §6).

