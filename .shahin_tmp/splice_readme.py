import io

path = r"A:/wtd/wtd/shahin_ide/README.md"
lines = io.open(path, encoding="utf-8").read().split("\n")


def find(prefix, start=0):
    for i in range(start, len(lines)):
        if lines[i].startswith(prefix):
            return i
    raise SystemExit("missing: " + prefix.encode("ascii", "backslashreplace").decode())


run_section = io.open(r"A:/wtd/.shahin_tmp/readme_run.md", encoding="utf-8").read().rstrip("\n").split("\n")

# --- replace the "compiler run" section body (heading kept, next heading is the boundary)
h = find("## ")
h = find("## \u062a\u0634\u063a\u064a\u0644 \u0627\u0644\u0645\u062a\u0631\u062c\u0645")  # "## تشغيل المترجم"
nxt = find("## ", h + 1)
lines[h:nxt] = run_section + [""]

# --- insert the derived-lexicon section before the tests heading
lex = """## معجم المترجم

جداول التلوين والإكمال في `src/shahinLexicon.generated.js` **مولَّدة من ملفات المترجم**، لا مكتوبة بخط اليد. السلطات التي تُقرأ: `src/lexer.rs` (الكلمات المحجوزة وأسماء أنواع `Token::Type`)، `src/lsp/symbols.rs`، `src/semantic/mod.rs` (`string_to_type`)، `src/ownership.rs` (`ParamOwnership::from_type_annotation`)، `src/arena_to_mir.rs` (بدلات خيار/نتيجة/نجاح/فشل)، `src/builtin_registry.rs` (السمات والدوال المبنية)، و`src/stdlib/*.sha` (أسماء `خارجي دالة`).

- بعد أي إضافة في المترجم: `npm run lexicon:gen` ثم راجع الفرق.
- `npm run test:lexicon` تفشل في ثلاث حالات: إن كان الملف المولَّد أقدم من مصدره؛ إن لم تُصنَّف كلمة من أي سلطة في المولَّد؛ أو إذا اختلف حرف تطبيع واحد عن `Lexer::normalize_char`.
- التطبيع هو ما يفعله المترجم حرفيًا: الألفات الثلاث إلى `ا`، `ة` إلى `ه`، `ى` إلى `ي`، **والحركات تبقى** جزءًا من الاسم ولا تُحذف. `src/shahinLexiconCore.js` هو الجزء المكتوب يدويًا، وعليه تقارن الاختبارات.
- الأسماء التي لا يستطيع مُجزّئ الكلمات أن يطابقها (مثل `عدد عشري` المكوّن من كلمتين) تخرج في `UNMATCHABLE_ENTRIES` مبيَّنة، لا مدفونة في جدول يوحي بأنها مدعومة.
""".rstrip("\n").split("\n")

t = find("## \u0627\u0644\u0627\u062e\u062a\u0628\u0627\u0631\u0627\u062a")  # "## الاختبارات"
lines[t:t] = lex + [""]

# --- the rust-side log-split tests are part of the suite too
i = find("npm run test:lexicon")
lines[i:i] = [
    "npm run test:tauri  # \u0627\u0644\u062c\u0627\u0646\u0628 \u0627\u0644\u0645\u0643\u062a\u0648\u0628 \u0628\u0644\u063a\u0629 Rust: \u062a\u0642\u0633\u064a\u0645 \u0633\u062c\u0644 \u0627\u0644\u0645\u062a\u0631\u062c\u0645 \u0639\u0644\u0649 \u0633\u0627\u0628\u0642\u064a\u0646 \u062d\u0642\u064a\u0642\u064a\u064a\u0646"
]

io.open(path, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("README spliced")
