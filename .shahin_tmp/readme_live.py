# -*- coding: utf-8 -*-
"""Splice the live-test documentation into shahin_ide/README.md."""
import io

path = r"A:\wtd\wtd\shahin_ide\README.md"
lines = io.open(path, encoding="utf-8").read().split("\n")

fixes = {
    "يُستدعي": "يستدعي",
    "وحيدا": "وحده",
    "تبقى في أي من اللوحين": "تبقى في أي من اللوحين",
    "عبر": "تحت",
    "عنوان الذاكرة": "عنوان الذاكرة",
}

cmd = "npm run test:tauri  #"
i = [n for n, l in enumerate(lines) if l.startswith(cmd)]
assert len(i) == 1, i
lines.insert(
    i[0] + 1,
    "npm run test:tauri:live  # اختباران حيّان يستدعيان المترجم المبنيّ فعلا (`#[ignore]`)",
)

head = "**الاختبارات.**"
j = [n for n, l in enumerate(lines) if l.startswith(head)]
assert len(j) == 1, j
para = (
    "اختباران حيّان آخران خلف `npm run test:tauri:live`: يستدعيان `run_shahin_code` نفسها التي "
    "يستدعيها التطبيق، بلا نافذة Tauri، على مترجم مبنيّ فعلا. يثبت الاول ان نص البرنامج يقع في "
    "`program_stdout` وحده وان اسطر الفاصل لا تبقى في احدى اللوحتين، ويثبت الثاني ان فشلا في "
    "الترجمة لا يبلَّغ كبرنامج اكتمل. اما ثالث ما يثبته الاول فانه لا يكتب شيئا في جذر المستودع: "
    "`output.exe` يبقى بالحجم ووقت التعديل كما وجده، تقارنا بالحجم والوقت معا من `fs::metadata` "
    "لا بوقت يشتق من ساعة الحائط، لان الاشتقاق كان يعطي فرقا من مللي ثانية على ملف لم يمس. "
    "المترجم المستخدم هو الاحدث تحت `target/`؛ ان كان فريق آخر يبني الان فثبت `SHAHIN_BIN` قبل "
    "الامر، فقيمة غير صالحة تبلغ خطأ صريحا بدل ان تتجاهل. هذا الاختبار هو الذي كشف DEBT-E2E-04: "
    "`اطبع(\"نص\")` في مسار arena يطبع عنوان الذاكرة بدل النص، بخروج صفر وبلا اشارة الى ان "
    "الطابع الخطا اختير."
)
lines[j[0] + 1:j[0] + 1] = ["", para]

anchor = "`src/lsp`"
k = [n for n, l in enumerate(lines) if anchor in l]
assert len(k) == 1, k
lines[k[0]] = (
    "- يوجد في المترجم وحدة `src/lsp` صدّرت `check_for_lsp` ولم تُوصَّل بالمحرر بعد. السبب مقيس "
    "لا تأجيلي: ربط كرت المترجم داخل الـIDE يستدعي `build.rs` الذي يولّد `crt_stub/*.obj` و"
    "`dummy_libs/*.lib` في شجرة المصدر نفسها ويضخّ حجاج رابط المترجم في رابط التطبيق؛ وقراءة "
    "الأعمدة من نص السجل تعميم، لأن صيغتها غير موحّدة (`السطر N، العمود M` في "
    "`ownership_gate.rs:514`، و`سطر N` بلا عمود في `borrow_check.rs:2811`). ما ينقص سطر في "
    "المترجم يطبع تشخيصات `check_for_lsp` بصيغة آلية (`--check --json`)."
)

out = "\n".join(lines)
io.open(path, "w", encoding="utf-8", newline="").write(out)
print("ok lines=%d at=%s" % (len(lines), [i[0], j[0], k[0]]))
