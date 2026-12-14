#!/usr/bin/env python3
"""
D3.4: Generate official language dictionary from forensic analysis dictionary.
Output: docs/language_dictionary.json
"""

import json
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding='utf-8', errors='replace')

# ============================================================
# SOURCE DICTIONARIES (from forensic_analysis.py)
# ============================================================

KEYWORDS = {
    "دالة":      ("function", "declaration", ["دالة", "داله", "وظيفة", "وظيفه", "وظايف", "عمل"]),
    "متغير":     ("variable", "declaration", ["متغير"]),
    "ثابت":      ("constant", "declaration", ["ثابت"]),
    "خارجي":     ("external", "declaration", ["خارجي"]),
    "عام":       ("public", "declaration", ["عام"]),
    "استورد":    ("import", "declaration", ["استورد"]),
    "غير_امن":   ("unsafe", "declaration", ["غير_امن", "مباشر"]),
    "اطبع":      ("print", "io", ["اطبع"]),
    "ادخل":      ("input", "io", ["ادخل"]),
    "اذا":       ("if", "control", ["اذا", "إذا"]),
    "غير_إذا":   ("else_if", "control", ["غير_إذا"]),
    "غير":       ("else", "control", ["غير", "والا", "وإلا"]),
    "ارجع":      ("return", "control", ["ارجع", "أعد", "اعد", "رجع"]),
    "اكسر":      ("break", "control", ["اكسر"]),
    "اكمل":      ("continue", "control", ["أكمل", "اكمل"]),
    "بينما":     ("while", "loop", ["بينما"]),
    "طالما":     ("while", "loop", ["طالما"]),
    "كرر":       ("repeat", "loop", ["كرر"]),
    "لكل":       ("for", "loop", ["لكل", "لِ"]),
    "من":        ("from", "loop", ["من"]),
    "الى":       ("to", "loop", ["الي", "إلى", "الی", "إلي"]),
    "صحيح":      ("true", "bool", ["صحيح", "صح", "نعم"]),
    "خطأ":       ("false", "bool", ["خطأ", "خطا", "لا", "كاذب"]),
    "فارغ":      ("null", "bool", ["فارغ"]),
    "لا_شئ":     ("none", "bool", ["لا_شئ"]),
    "بعض":       ("some", "bool", ["بعض"]),
    "و":         ("and", "logical", ["و"]),
    "او":        ("or", "logical", ["او", "أو"]),
    "ليس":       ("not", "logical", ["ليس"]),
    "هيكل":      ("struct", "type", ["هيكل", "هيكلة", "هيكله", "هياكل"]),
    "نوع":       ("enum", "type", ["نوع"]),
    "طابق":      ("match", "type", ["طابق", "مطابقه"]),
    "اختر":      ("switch", "type", ["اختر", "حسب"]),
    "حالة":      ("case", "type", ["حالة", "حاله"]),
    "افتراضي":   ("default", "type", ["افتراضي"]),
    "تنفيذ":     ("impl", "type", ["تنفيذ"]),
    "تطبيق":     ("impl_trait", "type", ["تطبيق"]),
    "صفة":       ("trait", "type", ["صفة", "صفه", "واجهة", "واجهه"]),
    "صنف":       ("type_alias", "type", ["صنف"]),
    "جرب":       ("try", "error", ["جرب"]),
    "التقط":     ("catch", "error", ["التقط"]),
    "رم":        ("throw", "error", ["رم", "رمّ"]),
    "كـ":        ("as", "coercion", ["كـ", "ك"]),
    "تزامني":    ("async", "concurrency", ["تزامني", "تزامن"]),
    "انتظر":     ("await", "concurrency", ["انتظر"]),
    "غلاق":      ("closure", "closure", ["غلاق"]),
    "نقل":       ("move", "closure", ["نقل"]),
    "دع":        ("let", "pattern", ["دع"]),
    "متحرك":     ("mutable", "mut_ref", ["متحرك"]),
    "ذات":       ("self", "receiver", ["ذات"]),
}

BUILTIN_TYPES = {
    "عدد": "integer", "نص": "string", "منطقي": "boolean",
    "فراغ": "void", "حرف": "char", "بايت": "byte",
    "نتيجة": "result", "عشري": "float", "مؤشر": "pointer",
    "مصفوفة": "array", "قائمة": "list", "متجه": "vector",
    "خيار": "option", "قاموس": "hashmap",
}

COMMON_ARABIC = {
    "اختبار": "test", "اختبارات": "tests",
    "الاختبار": "the_test", "هذا": "this",
    "هذه": "this_f", "حساب": "calculate", "حاسبة": "calculator",
    "أساسي": "basic", "أساسية": "basic_f",
    "بسيط": "simple", "بسيطة": "simple_f",
    "متقدم": "advanced", "متقدمة": "advanced_f",
    "نص": "text", "نصوص": "texts",
    "عدد": "number", "أعداد": "numbers", "عددين": "two_numbers", "رقم": "digit",
    "عشري": "float", "صحيح": "integer",
    "قيمة": "value", "القيمة": "the_value", "قيم": "values",
    "مصفوفة": "array", "المصفوفة": "the_array",
    "دالة": "function", "الدالة": "the_function", "دوال": "functions",
    "متغير": "variable", "المتغير": "the_variable", "متغيرات": "variables",
    "ثابت": "constant", "الثابت": "the_constant",
    "نتيجة": "result", "النتيجة": "the_result", "نتائج": "results",
    "خطأ": "error", "الأخطاء": "errors", "أخطاء": "errors",
    "فشل": "failed", "نجاح": "success",
    "يساوي": "equals", "متوقع": "expected", "فعلي": "actual",
    "يحتوي": "contains", "يحتوي_على": "contains_on",
    "معاملات": "parameters", "المعاملات": "the_parameters", "معامل": "parameter",
    "نوع": "type", "النوع": "the_type",
    "حقل": "field", "حقول": "fields",
    "عملية": "operation", "عمليات": "operations",
    "طابقي": "match", "مطابقة": "matching",
    "كرر": "repeat", "تكرار": "repetition",
    "شرط": "condition", "شروط": "conditions",
    "حالة": "case", "حالات": "cases",
    "افتراضي": "default", "افتراضية": "default_f",
    "ابتدائي": "initial", "قيمة_ابتدائية": "initial_value",
    "حسابي": "arithmetic",
    "استدعاء": "call", "استدعاءات": "calls", "مندوب": "callback",
    "تعبير": "expression", "تعابير": "expressions",
    "متداخل": "nested", "متداخلة": "nested_f",
    "متسلسل": "chained", "متسلسلة": "chained_f",
    "شامل": "comprehensive",
    "كامل": "full", "كاملة": "full_f", "الكامل": "the_full",
    "معالج": "processor", "معالجة": "processing",
    "الأساسي": "basic", "الأساسية": "basic_f",
    "مثال": "example", "أمثلة": "examples",
    "تقارن": "compare", "مقارن": "comparison",
    "تحقق": "verify", "تحقق_من": "verify_of",
    "سلسلة": "string", "السلسلة": "the_string",
    "تسلسل": "sequence",
    "متجه": "vector", "قائمة": "list",
    "مؤشر": "pointer", "مرجع": "reference",
    "مكرر": "iterator",
    "إدخال": "input", "إخراج": "output",
    "ملف": "file", "ملفات": "files",
    "كتابة": "writing", "قراءة": "reading",
    "تزامن": "concurrency", "تزامني": "async",
    "غلاق": "closure",
    "نقل": "move", "اقتراض": "borrow", "اقترض": "borrow",
    "متحرك": "mutable",
    "غير": "change", "تغيير": "changing",
    "موجود": "exists", "غير_موجود": "not_exists",
    "توقيع": "signature", "تواقيع": "signatures",
    "مدقق": "validator", "تدقيق": "validation",
    "مفقود": "missing", "ناقص": "incomplete",
    "عادي": "normal", "عادية": "normal_f",
    "متغيرات_محلية": "local_variables",
    "استخدام": "use", "استعمال": "usage",
    "صحيح": "correct", "صحيحة": "correct_f",
    "خاطئ": "wrong", "خاطئة": "wrong_f",
    "معدوم": "null", "فارغ": "empty",
    "بعض": "some", "لا_شيء": "nothing",
    "متى": "when", "اذا": "if",
    "وإلا": "otherwise", "و": "and", "أو": "or", "او": "or",
    "الى": "to", "من": "from", "في": "in", "على": "on",
    "مع": "with", "عن": "about", "بين": "between",
    "لكل": "for_each", "بينما": "while", "طالما": "as_long_as",
    "ارجع": "return", "اعادة": "returning",
    "اطبع": "print", "طباعة": "printing",
    "ادخل": "input",
    "استورد": "import", "استيراد": "importing",
    "عام": "public", "خاص": "private",
    "ثنائي": "binary", "أحادي": "unary",
    "مقارنة": "comparison", "منطقي": "logical",
    "مجموع": "sum", "طرح": "subtract", "ضرب": "multiply", "قسمة": "division",
    "جذر": "root", "تربيعي": "square",
    "الوقت": "time", "التاريخ": "date",
    "الحالي": "current", "السابق": "previous", "التالي": "next",
    "مفصل": "detailed", "تفصيلي": "detailed",
    "سريع": "fast", "سريعة": "fast_f",
    "طويل": "long", "طويلة": "long_f", "قصير": "short", "قصيرة": "short_f",
}

SINGLE_ARABIC_CHARS = {
    "س": "s", "ص": "d", "ع": "a", "ن": "n",
    "م": "m", "ف": "f", "ل": "l", "ك": "k",
    "ي": "y", "ت": "t", "ب": "b", "ا": "a",
    "ه": "h", "و": "w", "ز": "z", "ر": "r",
    "ق": "q", "ش": "sh", "غ": "gh", "ء": "hamza",
}


# ============================================================
# BUILD DICTIONARY
# ============================================================

dictionary = {}

# Keywords
for canonical, (meaning, category, spellings) in KEYWORDS.items():
    entry = {
        "type": "keyword",
        "canonical": canonical,
        "meaning_en": meaning,
        "category": category,
        "spellings": spellings,
    }
    dictionary[canonical] = entry

# Built-in types
for s, meaning in BUILTIN_TYPES.items():
    if s not in dictionary:
        dictionary[s] = {
            "type": "builtin",
            "canonical": s,
            "meaning_en": meaning,
            "category": "type",
        }

# Common Arabic
for s, meaning in COMMON_ARABIC.items():
    if s not in dictionary:
        dictionary[s] = {
            "type": "common",
            "canonical": s,
            "meaning_en": meaning,
            "category": "general",
        }

# Single chars
for s, meaning in SINGLE_ARABIC_CHARS.items():
    if s not in dictionary:
        dictionary[s] = {
            "type": "variable",
            "canonical": s,
            "meaning_en": meaning,
            "category": "single_char",
        }

# Write JSON
json_path = Path(__file__).parent.parent / "docs" / "language_dictionary.json"
with open(json_path, "w", encoding="utf-8") as f:
    json.dump(dictionary, f, ensure_ascii=False, indent=2)

print(f"Dictionary written: {json_path}")
print(f"Entries: {len(dictionary)}")
print(f"  Keywords:  {len(KEYWORDS)}")
print(f"  Builtins:  {len(BUILTIN_TYPES)}")
print(f"  Common:    {len(COMMON_ARABIC)}")
print(f"  Single:    {len(SINGLE_ARABIC_CHARS)}")
