# -*- coding: utf-8 -*-
"""Repair two earlier README lines whose Arabic came out of a splice wrong."""
import io

path = r"A:\wtd\wtd\shahin_ide\README.md"
lines = io.open(path, encoding="utf-8").read().split("\n")

i = [n for n, l in enumerate(lines) if l.startswith("npm run test:tauri  #")]
assert len(i) == 1, i
lines[i[0]] = (
    "npm run test:tauri  # شقّ سجل المترجم عن مخرجات البرنامج، محكومًا على ثلاثة سجلات حقيقية"
)

j = [n for n, l in enumerate(lines) if l.startswith("**الاختبارات.**")]
assert len(j) == 1, j
lines[j[0]] = (
    "**الاختبارات.** تسعة اختبارات Rust في `src-tauri/src/lib.rs` يهيّئ لها "
    "`scripts/rust-env.ps1` بيئة MSVC نفسها التي يستخدمها `scripts/tauri.ps1`؛ ثلاثة منها تعمل "
    "على سجلات حقيقية محفوظة حرفيًا في `src-tauri/tests/fixtures/` — تشغيل طبع مخرجاته كاملة، "
    "وآخر طبع شيئًا ثم فشل داخل البرنامج، وثالث لم يطبع شيئًا — والباقي على حالات مركّبة: "
    "CRLF، والفاصل الأربعيني الذي لا يجوز أن ينقسم، والفاصل الزائد الذي يُعَدّ ولا يُهمل."
)

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("repaired lines at %s %s" % (i[0], j[0]))
