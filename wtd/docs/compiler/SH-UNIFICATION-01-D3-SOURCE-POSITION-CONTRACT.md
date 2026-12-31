# عقد المواضع D-3 — المواقع الحقيقية هي المرجع

**رقم العقد:** SH-UNIFICATION-01-D3-SOURCE-POSITION-CONTRACT  
**التاريخ:** 2026-11-06  
**الحالة:** ✅ `CONTRACT ESTABLISHED — ONE GAP FOUND` (المرحلة 2)  
**القرار الحاكم:** D-3 — «مواقع المصدر الحقيقية هي المرجع؛ ممنوع اختلاق موقع بديل مثل `(current_line, 1)`»

---

## 1. المبدأ الحاكم

**موضع واحد. مصدر واحد.**

| المصدر | ما يُنتج | الموثق به |
|--------|---------|-----------|
| `Lexer` | byte offsets + line/column أثناء الترميز | `parser.rs` `cur_token_*` |
| `SpanTable` | `Span { start_line, start_column, end_line, end_column, file_id }` | `intern.rs:213-246` |
| `SourceSpan` | `{ file, start: BytePos, end: BytePos }` | `source_manager.rs:77` |

**قاعدة القبول:** كل موضع يُعرض للمستخدم يجب أن يُشتق من أحد هذين المصدرين. أي قيمة مُصنّعة (`0`, `1`, `current_line`) = عيب.

---

## 2. التحقق من التطبيق الحالي (مقيس 2026-11-06)

### 2.1 مسار النحوي (Parser → CLI)

**المصدر:** `src/main.rs:1124-1160`

```rust
let parse_diagnostics: Vec<(String, String, usize, usize, u32, u32)> = p
    .diagnostics().iter()
    .zip(p.error_locations().iter())
    .map(|(d, loc)| (
        d.code.to_string(), d.message.clone(),
        loc.1, loc.2,               // ← line, col من الـlexer
        d.span.start.0, d.span.end.0 // ← byte offsets حقيقية
    )).collect();
```

**العرض:**
```
- [E10003] قوس إغلاق '}' مفقود ...
  --> <path>:<line>:<col> (bytes <start>..<end>)
```

✅ **حقيقي.** `loc.1`/`loc.2` مأخوذة من `cur_token_line`/`cur_token_column` (`parser.rs:254`).

### 2.2 مسار البوابة (OwnershipForward)

**المصدر:** `src/ownership_gate.rs:4780-4787`

```rust
fn span_location(&self, span: crate::intern::SpanId) -> Option<(usize, usize)> {
    let sp = self.input.spans.as_ref()?.get(span);
    if sp.start_line == 0 && sp.start_column == 0 {
        None                       // ← dummy يُرفض، لا يُعرض
    } else {
        Some((sp.start_line, sp.start_column))
    }
}
```

✅ **حقيقي + fail-closed.** الموضع الوهمي `(0,0)` لا يُعرض.

### 2.3 مسار التحليل الدلالي (Walk)

**المصدر:** `src/main.rs:1485-1492`

```rust
let pos = d.node.and_then(|n| {
    let sp = spans.get(crate::ast_arena::get_node_span(arena.get(n)));
    if sp.start_line == 0 && sp.start_column == 0 { None }
    else { Some((sp.start_line, sp.start_column)) }
});
```

✅ **حقيقي + fail-closed.**

---

## 3. الفجوة المقيسة الوحيدة

### 3.1 `E30012` على مسار `w4/legacy` — لا موضع

**القياس:** `w4.legacy.log`

```
[errorE30012] إسناد غير مدعوم: الطرف الأيسر ليس موقع تخزين قابلًا للتحقق ...
```

**المصدر:** `src/semantic/mod.rs:6886-6892`

```rust
if let Some(reason) = self.unsupported_assignment_target(expr.left.as_ref()) {
    self.add_ownership_error(
        reason,
        error_codes::OWN_UNSUPPORTED_ASSIGNMENT_TARGET,
        None,     // ← ← ← None = لا موضع
    );
    return ShahinType::Unknown;
}
```

**العيب:** المعامل الثالث `None` يعني «لا موضع». التشخيص موجود لكن بلا `(line, column)`.

> **تصحيح مقاس 2026-11-07 (AO-SEMANTIC-FABRICATED-SPAN-01):** هذا التأطير كان أرحم من الواقع. `add_error`/`add_ownership_error` لا يبقيان `None` بلا موضع — يختلقان `Span::new(self.current_line, 1)` عند الجذر (`semantic/mod.rs:2572`/`:2610`)، و`current_line` صحيح فقط في حلقتي التصريح العلوي ويُساوِي عدد الجمل أو 0 أثناء تحليل التعابير. أي أن الفجوة **نمط §4 الممنوع بعينه**، لا «لا موضع». الشاهد التراكمي: قياس M5 — تشخيصات legacy المدونة كلها العمود 1 (427/427). الملف الكامل بالعقد التنفيذي: `docs/compiler/AO-SEMANTIC-FABRICATED-SPAN-01.md`.

**مقارنة:** نفس الملف يُصدر أخطاء أخرى بموضع (`src/semantic/mod.rs:6872` يمرّر `None` أيضاً — يحتاج مراجعة أوسع).

### 3.2 النطاق الحقيقي للفجوة

| المسار | يُصدر موضعاً؟ | الدليل |
|--------|----------------|--------|
| Parser → CLI | ✅ | `main.rs:1157` |
| Gate diag | ✅ (fail-closed) | `ownership_gate.rs:4780` |
| Walk diag | ✅ (fail-closed) | `main.rs:1485` |
| Semantic error (E2xxx) | ❌ **`None`** | `semantic/mod.rs:6874` |
| Ownership error (E3xxx) | ❌ **`None`** | `semantic/mod.rs:6890` |

**الخلاصة:** المسارات الحديثة (Parser/Gate/Walk) تلتزم بـ D-3. المسار الدلالي القديم (`semantic/mod.rs`) **لا**.

---

## 4. ما لا يُفعل (منع صريح)

| النمط | الحالة | السبب |
|-------|--------|-------|
| `Some((self.current_line, 1))` | ❌ **ممنوع** | موقع مُختلق — العمود 1 لا معنى له |
| `Some((0, 0))` | ❌ **ممنوع** | يبدو حقيقياً لكنه dummy |
| `Some((1, 1))` | ❌ **ممنوع** | نفس المشكلة |
| `Some((line, col))` من `SpanTable` | ✅ **مسموح** | مصدر حقيقي |
| `None` | ⚠️ **مقبول مؤقتاً** | صادق: «لا موضع» أفضل من موضع كاذب |
| `None` حيث الموضع متاح | ❌ **عيب** | هذا ما يجب إصلاحه |

**حكم D-3:** `None` مقبول كـ«لا أعرف»، لكن **ليس** مقبولاً عندما يكون الموضع متاحاً في الـAST.

---

## 5. خطة الإصلاح (مؤجلة — لا تصريح)

### 5.1 الإصلاح المطلوب

في `src/semantic/mod.rs`، كل استدعاء `add_error(..., None, ...)` أو `add_ownership_error(..., None, ...)` يجب أن يمرّر `Some((line, col))` من الـtoken الحالي.

**البنية المتاحة:** `SemanticAnalyzer` يملك `self.current_line` (مستخدم في التعليقات سابقاً)، لكن **لا** يملك `current_column`.

**الخطوة 1 (تحقق):** هل `SemanticAnalyzer` يستقبل `Token` حقيقياً؟
**الخطوة 2 (توسيع):** إضافة `current_column` من الـtoken.
**الخطوة 3 (تمرير):** استبدال `None` بـ `Some((self.current_line, self.current_column))`.
**الخطوة 4 (قياس):** هل تغيّر G2/G3؟

### 5.2 لماذا مؤجل

1. ليس blocker لأي عقد (#133/#126/#134 تستخدم مسارات حديثة).
2. تُعديل `semantic/mod.rs` واسع الأثر — يحتاج قياس مستقل.
3. **لن يُنفَّذ في هذه الجلسة** — يُفتح كعيب مستقل: `AO-SEMANTIC-DIAG-NO-POSITION-01`.

---

## 6. معايير الإغلاق (Phase 2)

- [x] المصادر الثلاثة موثّقة (§1)
- [x] المسارات المُلتزمة محددة (§2)
- [x] الفجوة محددة بدقة (§3)
- [x] الأنماط الممنوعة مكتوبة (§4)
- [ ] `AO-SEMANTIC-DIAG-NO-POSITION-01` مُغلق (مؤجل)
- [ ] اختبار `positions_real_everywhere` أخضر

---

## 7. الضمانات القائمة (لا تمس)

| الضمان | الموقع | الاختبار |
|--------|--------|----------|
| `(0,0)` لا يُعرض | `ownership_gate.rs:4782` | ✅ موجود ضمنياً |
| `(0,0)` لا يُعرض من Walk | `main.rs:1487` | ✅ موجود ضمنياً |
| Parser يعرض byte offsets | `main.rs:1158` | ✅ موجود ضمنياً |
| `SpanTable::set` لا يُصنّع | `intern.rs:242-246` | ✅ موثّق |

---

**المرجع:** [`SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md`](SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md) §0 (D-3)
