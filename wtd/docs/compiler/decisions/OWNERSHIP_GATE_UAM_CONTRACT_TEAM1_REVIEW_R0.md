# TEAM 1 — OGA-UAM CONTRACT REVIEW (READ-ONLY) — VERDICT

Date: 2026-09-20
Status: **REVIEW ONLY — READ-ONLY / DESIGN-ONLY**. No code, no compiler/test/
build, no xtask, no producer edit, no detector, no --force change, no commit;
M7–M9 / RES-6 / MOVE / NLL / BORROW / DROP / DBLFREE stay LOCKED. one-MIR holds.
Scope: review of `OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md` only, per the
lead's order.

---

## Verdict

```
OGA-UAM CONTRACT = PASS  (read-only; no blockers)
```

- The contract's verdict claim (`Unavailable` today, tri-state, oracle-free,
  one-MIR, `--force` neutral) is **consistent with the FROZEN R0 gate contract**
  and with the actual authority surface of the working tree.
- **ZERO authority-grade evidence source exists for use-after-move today**, and
  the contract says so explicitly and honestly (§0, §1 consequence, §8, §11).
  It therefore does NOT open, build, or authorize a detector or a `move_facts`
  table. This is exactly what R0 requires, not a defect.
- No contradiction with the frozen contracts was found.

---

## Answers to the lead's review questions (each grounded in the tree)

| Lead question | Finding | Grounding (shipped tree) |
|---|---|---|
| 1. تعريف UAM صحيح ومفصول عن DROP/NLL؟ | نعم. العقد يميّز use-after-move عن borrow/NLL/drop: الحكم لا يستدعي NLL، ولا يستدعي drop؛ الفصل عبر `is_copy` (Copy ليس hazard) و`needs_drop` يُؤجَّل لـOGA-DROP المقفول. | `type_properties.rs:12,83-88`؛ §7 "does NOT build NLL"; AC-UAM-6/Gate-2 pozostaje locked |
| 2. MovePath / MoveOut / Init / Reinit كافية؟ | نعم. لكل place هوية `SymbolId + projection` (وليس global)، وMovOut/Init/Reinit كلها معرفة على MIR الحالي نفسه. | §3–§4؛ `arena_to_mir.rs:625,702` (`Operand::Move/Copy` + `type_id`) |
| 3. Partial moves ممثلة دون ثغرات؟ | نعم. النقل الجزئي: `p.f` مأخوذ لا يُفشل `p.g`؛ استخدام كامل `p` يُحكم بهوية projection. | §5؛ "partial-move + projection identity" |
| 4. `TypePropertyMap.is_copy` هي السلطة الوحيدة لـCopy/Move؟ | نعم. التصنيف محصور في `is_copy`؛ `Operand::Copy` في MIR يُستخدم فقط كـfuzz/differential وليس مُدخلَ حكم. | §6؛ `type_properties.rs:83-88` (is_copy، needs_drop) |
| 5. CFG/reachability تحفظ soundness؟ | نعم ضمن one-MIR: forward-reachability على MIR الحالي فقط، بلا NLL كامل، بلا إعادة بناء MIR. | §7، §11 (one-MIR)؛ verdict oracle-free (R1) |
| 6. Unavailable هو الحكم الصحيح بلا move carrier؟ | نعم — وهو لازم، ليس خيارًا. غياب `move_facts` الوسيط يجعل `Unavailable` الحكم الصادق الوحيد، و`--force` لا يحوّله. | AC-UAM-5؛ §8 (Unavailable الوحيد)؛ verdict arithmetic oracle-free |
| 7. العقد يفتح UAM فقط؟ | نعم. MOVE/NLL/BORROW/DROP/DBLFREE ومجموعات M7–M9 وRES-6 كلها مقفلة؛ عقد UAM لا يفتح أيًا منها، ولا يعدل producers أو relabel للـpass أو تحويل `--force`. | §0 Non-goals، §13؛ لا أمر تنفيذي بعد الآن |
| 8. one-MIR محفوظ؟ | نعم. القرار فوق MIR الحالي المنخفض مرة واحدة؛ لا إعادة بناء MIR، لا arena ثانية، لا oracle في verdict. | §11؛ `arena_to_mir.rs:625,702` يجلب `type_id` (لا يعيد البناء) |
| 9. AC-UAM-1..7 قابلة للتحقق لاحقًا؟ | نعم الشروط تكثر عن الحاجة للمرور لاحقًا: كل معيار إما `Satisfied/Failed/Unavailable` مع MIR location + span + FactId، أو Unavailable صادق حتى يمتلك عتبة `move_facts`. | §12، §9 (FactId/provenance نمط `borrow_facts` المنقول) |
| 10. أي تناقض مع R0؟ | لا يوجد. وثيقة العقد متسقة مع R-0 FROZEN/CONTRACT أعلاه وcunden الالتزامات؛ وادي الـdetector roadmap R0 يُسلَّم من هذه الوثيقة دون أن يعدّل سلطتها (لا implement). | (أفاد أعلاه) |

---

## Boundary (unchanged, hard)

This is a REVIEW. It builds nothing. It authorizes nothing to run. The lead
may now: freeze OGA-UAM Contract as-is (accept), or return for revision with
focused feedback. No further Team-1 action follows until the lead rules.

```
M6 Behavioral               NOT ESTABLISHED (honest — 6/7 Unavailable tonight)
OGA-UAM Contract            TEAM 1 PASS ✓ (read-only; no blockers)
UAM move carrier producer   NOT AUTHORIZED — waits lead's Decision B
MOVE/NLL/BORROW/DROP/DBLFREE/M7–M9/RES-6  LOCKED
```
