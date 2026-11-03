# -*- coding: utf-8 -*-
"""Document the problems pane in the IDE README and correct the test counts."""
import io

P = r"A:\wtd\wtd\shahin_ide\README.md"
lines = io.open(P, encoding="utf-8").read().split("\n")

# --- 1. The test paragraph: the counts moved, so the sentence is rewritten.
idx = [i for i, l in enumerate(lines) if l.startswith("**") and "rust-env.ps1" in l]
assert len(idx) == 1, idx
i = idx[0]
assert "fixtures" in lines[i]
lines[i] = (
    "**الاختبارات.** إحدى وعشرون وحدة Rust في `src-tauri/src/lib.rs` — تسعة لمسار التشغيل "
    "واثنتا عشرة للوحة المشكلات — يهيّئ لها `scripts/rust-env.ps1` بيئة MSVC نفسها التي "
    "يستخدمها `scripts/tauri.ps1`. خمسة سجلات حقيقية محفوظة حرفيًا في "
    "`src-tauri/tests/fixtures/`: ثلاثة لتشغيل المخرجات (طبع كله، وطبع ثم فشل داخل البرنامج، "
    "ولم يطبع شيئًا)، وواحد لكتلة أخطاء legacy بشفرتها `E20001` وإحداثيها، وواحد لكتلة "
    "`(Arena):` كما يطبعها مسار arena بحروفه المشوَّهة ونقطته العربية السليمة. البقية على "
    "حالات مركَّبة: CRLF، والفاصل الأربعيني الذي لا يجوز أن ينقسم، والفاصل الزائد الذي يُعَدّ "
    "ولا يُهمل، وسطر البوابة `[GATE-OBL]`، وسطر المكتبة `[UNSUPPORTED: …]`، والجملة التي تتكرر."
)

# --- 2. New paragraph after the live-test paragraph, before "## الحدود الحالية".
anchor = [i for i, l in enumerate(lines) if "DEBT-E2E-04" in l]
assert len(anchor) == 1, anchor
j = anchor[0]
assert lines[j + 1] == "", repr(lines[j + 1])
new = """
**لوحة المشكلات.** لا تستدعي الواجهة محللًا لأنها لا تملك ما تستدعيه: لا `--check` عند المترجم،
ولا `--json`، ولا مرحلة تبني البرنامج ولا تشغّله (قيس على حلقة الوسائط في `src/main.rs`)، وربط كرت
المترجم داخل التطبيق ممنوع للأسباب المكتوبة في «الحدود الحالية». فاللوحة تقرأ السجل الذي يطبعه
المترجم فعلًا، وتقول ما فيه فقط. تعرف أربعة أشكال مقيسة: سطر `[errorE20001] …` بشفرته وكلامه
حرفيًا، و`--> ملف:سطر:عمود` بعده، وكتلة `(Arena):` وما تحتها من نقاط، و`[GATE-OBL] code=… status=Failed`.
وما لا تفعله هو الأهم: لا تخترع موضعًا. هذا المترجم يطبع `1:1` لكل خطأ مهما كان سطره
(DEBT-E2E-06؛ خطأان في السطرين 2 و3 جاءا كلاهما `1:1`)، فاللوحة تعرض الرقم وتسمّيه رجوعيًا صراحة
بدل أن ترفع علامة على أول المحرر. ومسار arena — وهو الافتراضي في المحرر — لا يعطي شفرة ولا موضعا
أطلاقًا (DEBT-E2E-05)، فتعرض كلامه وتذكر غياب الموضع بدل إسكاته. والسطور التي تتكلم عن المكتبة
القياسية داخل المترجم نفسه (`[UNSUPPORTED: …]` و`[UNCLASSIFIED: …]` و`[GATE-DIAG]`) تُعَدّ ولا
تُدرَج، لأن مئات منها كانت ستغطي السطر الوحيد الذي يخص برنامجك، وعددها معروض فلا تُخفى. وأما الجملة
التي تتكرر فمشكلة واحدة بعدد، والفشل الذي لا تقرأ اللوحة منه شيئًا يقول «لم يقرأ المحرر شيئًا من
سجل المترجم، لذلك لا يقول إن البرنامج سليم» — ولا يقول «لا مشاكل» أبدًا؛ هذا الفرق تثبته وحدة
`a_log_the_extractor_cannot_read_is_not_reported_as_a_clean_program`، وأما أسماء حقول JSON التي
تقرأها الواجهة فمثبّتة بوحدة مستقلة لأن إعادة تسمية حقل في كسر صامت في المتصفح.
"""
lines[j + 1:j + 1] = new.split("\n")

io.open(P, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("README updated; lines:", len(lines))
