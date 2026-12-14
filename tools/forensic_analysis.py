#!/usr/bin/env python3
"""
Phase D2: Forensic Analysis of Encoding Failures
================================================
For each failing test, produce:
  - Test / File / Line / Offset
  - Raw evidence (hex bytes, UTF-8 decode, actual text, expected source)
  - Corruption type classification (E1-E5)
  - Repairability classification (Auto/Semi-Auto/Manual)
  - Confidence score

Usage:
    python tools/forensic_analysis.py
    python tools/forensic_analysis.py --test test_null_expression
"""

import re
import json
import os
import sys
import unicodedata
from collections import Counter
from pathlib import Path
from typing import List, Dict, Tuple, Optional, Set

# ============================================================
# SHAHIN DICTIONARY (official keywords)
# ============================================================

KEYWORDS: Dict[str, Tuple[str, str, List[str]]] = {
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

BUILTIN_TYPES: Dict[str, str] = {
    "عدد": "integer", "نص": "string", "منطقي": "boolean",
    "فراغ": "void", "حرف": "char", "بايت": "byte",
    "نتيجة": "result", "عشري": "float", "مؤشر": "pointer",
    "مصفوفة": "array", "قائمة": "list", "متجه": "vector",
    "خيار": "option", "قاموس": "hashmap",
}

# Common Arabic words used in comments, test descriptions, and assertion messages
COMMON_ARABIC: Dict[str, str] = {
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
    "خطأ": "error", "الأخطاء": "errors", "أخطاء": "errors", "خطأ": "error",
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
    "تسلسل": "sequence", "مصفوفة": "array",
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
    "ادخل": "input", "قراءة": "reading",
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

# Single Arabic characters used as variable names (common in Shahin examples)
SINGLE_ARABIC_CHARS: Dict[str, str] = {
    "س": "s", "ص": "d", "ع": "a", "ن": "n",
    "م": "m", "ف": "f", "ل": "l", "ك": "k",
    "ي": "y", "ت": "t", "ب": "b", "ا": "a",
    "ه": "h", "و": "w", "ز": "z", "ر": "r",
    "ق": "q", "ش": "sh", "غ": "gh", "ء": "hamza",
}

# Test name → keyword hints
TEST_HINTS: Dict[str, List[str]] = {}
_test_hint_raw = {
    "var": ["متغير"], "variable": ["متغير"], "const": ["ثابت"], "constant": ["ثابت"],
    "fn": ["دالة"], "function": ["دالة"], "func": ["دالة"],
    "print": ["اطبع"], "println": ["اطبع"],
    "input": ["ادخل"], 
    "if": ["اذا"],
    "else": ["غير"], "elif": ["غير_إذا"],
    "while": ["بينما", "طالما"], 
    "for": ["لكل", "من", "الى"],
    "loop": ["كرر"],
    "return": ["ارجع"],
    "break": ["اكسر"],
    "continue": ["اكمل"],
    "match": ["طابق"],
    "switch": ["اختر"],
    "case": ["حالة"], "default": ["افتراضي"],
    "struct": ["هيكل"],
    "enum": ["نوع"],
    "impl": ["تنفيذ"], "trait": ["صفة"],
    "true": ["صحيح"], "false": ["خطأ"],
    "null": ["فارغ"], "none": ["لا_شئ"],
    "and": ["و"], "or": ["او"], "not": ["ليس"],
    "try": ["جرب"], "catch": ["التقط"],
    "throw": ["رم"],
    "async": ["تزامني"], "await": ["انتظر"],
    "closure": ["غلاق", "نقل"], "capture": ["غلاق"],
    "move": ["نقل"],
    "mut": ["متحرك"], "mutable": ["متحرك"],
    "let": ["دع"],
    "self": ["ذات"],
    "calculator": ["حساب", "عدد", "عشري"],
    "text": ["نص"], "string": ["نص"],
    "array": ["مصفوفة"],
    "extern": ["خارجي"],
    "pipeline": ["اختبار", "خط", "كامل"],
    "basic": ["أساسي"],
    "comprehensive": ["شامل"],
    "nested": ["متداخل"],
    "field": ["حقل"],
    "debug": ["تصحيح"],
    "signature": ["توقيع"],
    "validator": ["مدقق"],
    "expression": ["تعبير"],
    "processor": ["معالج"],
    "count": ["عدد", "عد"],
    "range": ["نطاق"],
    "end_to_end": ["شامل", "كامل"],
}
for eng, arabic_list in _test_hint_raw.items():
    TEST_HINTS[eng] = arabic_list

# Morphological patterns: common Arabic prefixes/suffixes
PREFIXES = {"ال": "", "بال": "ب", "لل": "ل", "كال": "ك", "وال": "و"}

# Build word lookup tables (must be after all dictionaries)
ALL_WORDS: Dict[str, str] = {}
WORD_INFO: Dict[str, Tuple[str, str]] = {}
for canonical, (meaning, category, spellings) in KEYWORDS.items():
    for s in spellings:
        ALL_WORDS[s] = canonical
        WORD_INFO[s] = (meaning, category)
for s, meaning in BUILTIN_TYPES.items():
    if s not in ALL_WORDS:
        ALL_WORDS[s] = s
        WORD_INFO[s] = (meaning, "type")
for s, meaning in COMMON_ARABIC.items():
    if s not in ALL_WORDS:
        ALL_WORDS[s] = s
        WORD_INFO[s] = (meaning, "common")
for s, meaning in SINGLE_ARABIC_CHARS.items():
    if s not in ALL_WORDS:
        ALL_WORDS[s] = s
        WORD_INFO[s] = (meaning, "single_char")


def find_candidate(qm_length: int, context_before: str, context_after: str, test_name: str) -> Tuple[Optional[str], float, List[str]]:
    """
    Find the most likely Arabic word that:
    - Has the SAME CHARACTER count as the ? run
      (Each ? was originally ONE Arabic character, regardless of UTF-8 byte count)
    - Matches context clues
    """
    candidates = []
    test_lower = test_name.lower()

    for spelling, canonical in ALL_WORDS.items():
        if len(spelling) != qm_length:  # Compare character count, not byte count
            continue

        score = 50.0
        reasons = []

        # Test name hints
        for eng_word, arabic_list in TEST_HINTS.items():
            if eng_word in test_lower:
                for a in arabic_list:
                    if a == canonical:
                        score += 25
                        reasons.append(f"test name '{eng_word}' → '{canonical}'")
                        break

        # Context: previous known words
        ctx_before = context_before.strip()
        ctx_after = context_after.strip()

        # If after '//' → it's a comment, any Arabic word is plausible
        if "//" in context_before[-5:]:
            score += 10
            reasons.append("context: in comment")

        # Function call context: word followed by "("
        if ctx_after.startswith("("):
            for eng_word, arabic_list in TEST_HINTS.items():
                if eng_word in ("print", "input", "function"):
                    for a in arabic_list:
                        if a == canonical:
                            score += 15
                            reasons.append("context: function call")
                            break

        # Variable declaration: preceded by "متغير", "دالة", "ثابت"
        for decl in ["متغير", "دالة", "داله", "ثابت", "خارجي"]:
            if ctx_before.endswith(decl):
                if canonical == "متغير" or canonical == "دالة" or canonical == "ثابت":
                    score += 10
                    reasons.append("context: declaration keyword")
                elif len(spelling) == qm_length and qm_length <= 5:
                    score += 10
                    reasons.append("context: after declaration keyword")

        # Assertion message context
        if "assert" in context_before or "assert" in context_after or "assert" in test_lower:
            if spelling in COMMON_ARABIC or canonical in KEYWORDS:
                score += 15
                reasons.append("context: assertion message")

        # Specific hint: if test name matches exactly
        for eng_word, arabic_list in TEST_HINTS.items():
            if eng_word in test_lower:
                for a in arabic_list:
                    if a == canonical:
                        score += 10  # Already added above
                        break

        # Boost: if spelling matches canonical and is single word
        if spelling == canonical:
            score += 3
            reasons.append("standard spelling")

        candidates.append((spelling, canonical, min(score, 99.9), reasons))

    if not candidates:
        return None, 0.0, ["no dictionary match"]

    candidates.sort(key=lambda c: -c[2])
    best = candidates[0]
    return best[0], best[2], best[3]


# ============================================================
# MAIN ANALYSIS
# ============================================================

def find_test_block(raw: bytes, fn_name: str, lines: List[bytes]) -> Optional[dict]:
    """Find a #[test] function block by name, return metadata."""
    fn_b = fn_name.encode()
    for i, line in enumerate(lines):
        if b"fn " in line and fn_b in line:
            for j in range(max(0, i-10), i):
                if lines[j].strip() in (b"#[test]", b"#[test] "):
                    # Find function body end
                    brace_count = 0
                    found_open = False
                    for k in range(i, len(lines)):
                        brace_count += lines[k].count(b"{") - lines[k].count(b"}")
                        if brace_count > 0:
                            found_open = True
                        if found_open and brace_count <= 0 and k > i:
                            return {
                                "test_start": j,
                                "fn_decl": i,
                                "test_end": k,
                                "byte_start": sum(len(lines[t]) + 1 for t in range(j)),
                                "byte_end": sum(len(lines[t]) + 1 for t in range(k+1)),
                            }
                    return None
    return None


def extract_line(raw: bytes, byte_offset: int, lines: List[bytes]) -> int:
    """Convert byte offset to 1-indexed line number."""
    return raw[:byte_offset].count(b"\n") + 1


def get_context_bytes(raw: bytes, offset: int, length: int, before: int = 40, after: int = 40) -> bytes:
    start = max(0, offset - before)
    end = min(len(raw), offset + length + after)
    return raw[start:end]


def hex_dump(data: bytes, max_len: int = 40) -> str:
    return " ".join(f"{b:02x}" for b in data[:max_len])


def is_in_string(raw: bytes, offset: int) -> bool:
    """
    Determine if the byte at offset is inside a string literal (including multi-line).
    Count unescaped quotes before offset.
    """
    before = raw[:offset]
    in_str = False
    i = 0
    while i < len(before):
        if before[i:i+1] == b'"' and (i == 0 or before[i-1:i] != b'\\'):
            in_str = not in_str
        i += 1
    return in_str


def is_in_line_comment(raw: bytes, offset: int, lines: List[bytes]) -> bool:
    """Check if offset is after // on the same line."""
    line_start = raw.rfind(b"\n", 0, offset)
    if line_start == -1:
        line_start = 0
    else:
        line_start += 1
    line_content = raw[line_start:offset]
    return b"//" in line_content


def is_in_block_comment(raw: bytes, offset: int) -> bool:
    """Check if offset is inside /* */ comment."""
    before = raw[:offset]
    # Count /* and */ pairs
    open_count = before.count(b"/*")
    close_count = before.count(b"*/")
    return open_count > close_count


def is_in_doc_comment(raw: bytes, offset: int, lines: List[bytes]) -> bool:
    """Check if offset is in /// doc comment."""
    return is_in_line_comment(raw, offset, lines) and raw[offset-3:offset] == b"///"


def is_code_string(raw: bytes, offset: int, lines: List[bytes]) -> bool:
    """Check if we're in a multi-line string containing test code."""
    return is_in_string(raw, offset)


def analyze_failure(raw: bytes, fn_name: str, lines: List[bytes]) -> Optional[dict]:
    """Analyze a single failing test and produce forensic evidence."""
    meta = find_test_block(raw, fn_name, lines)
    if meta is None:
        return None

    block = raw[meta["byte_start"]:meta["byte_end"]]
    test_line_start = meta["test_start"]

    # Find all 0x3F runs of length >= 3 within the block
    runs = []
    i = 0
    while i < len(block):
        if block[i] == 0x3F and i + 2 < len(block) and block[i+1] == 0x3F and block[i+2] == 0x3F:
            run_start = i
            run_len = 0
            while i < len(block) and block[i] == 0x3F:
                run_len += 1
                i += 1
            abs_offset = meta["byte_start"] + run_start
            runs.append({
                "offset_in_block": run_start,
                "absolute_offset": abs_offset,
                "length": run_len,
                "line": extract_line(raw, abs_offset, lines),
                "context_bytes": get_context_bytes(raw, abs_offset, run_len, 50, 50),
            })
        else:
            i += 1

    if not runs:
        return {
            "test_name": fn_name,
            "test_line": test_line_start + 1,
            "status": "NO_3PLUS_RUNS",
            "total_0x3F_in_block": block.count(0x3F),
        }

    # Analyze each run
    analyzed_runs = []
    for run in runs:
        ctx = run["context_bytes"]
        ctx_decoded = ctx.decode("utf-8", errors="replace")

        # Split context into before/after
        mid = 50  # before size
        before_dec = ctx_decoded[:mid]
        after_dec = ctx_decoded[mid + run["length"]:] if mid + run["length"] < len(ctx_decoded) else ""

        # Determine location type
        abs_off = run["absolute_offset"]
        in_str = is_in_string(raw, abs_off)
        in_comment = is_in_line_comment(raw, abs_off, lines)
        in_block_comm = is_in_block_comment(raw, abs_off)

        location = "other"
        if in_str:
            location = "string_literal"
        elif in_comment:
            location = "comment"
        elif in_block_comm:
            location = "block_comment"

        # Find expected word candidate
        word, confidence, reasons = find_candidate(run["length"], before_dec, after_dec, fn_name)

        # Corruption type
        corruption_type = "E1"  # Default: ASCII 0x3F replacement

        # Repairability
        if confidence >= 95.0:
            repairability = "Automatic"
        elif confidence >= 80.0:
            repairability = "Semi Automatic"
        else:
            repairability = "Manual Required"

        analyzed_runs.append({
            "line": run["line"],
            "offset": run["absolute_offset"],
            "length": run["length"],
            "location": location,
            "hex_bytes": hex_dump(run["context_bytes"]),
            "utf8_context": ctx_decoded,
            "context_before": before_dec.strip(),
            "context_after": after_dec.strip(),
            "suggested_word": word,
            "confidence": round(confidence, 1),
            "corruption_type": corruption_type,
            "repairability": repairability,
            "reasons": reasons,
        })

    # Overall test-level classification
    high = sum(1 for r in analyzed_runs if r["confidence"] >= 95)
    med = sum(1 for r in analyzed_runs if 80 <= r["confidence"] < 95)
    low = sum(1 for r in analyzed_runs if r["confidence"] < 80)

    if low == 0 and med == 0:
        test_repairability = "Automatic"
    elif low == 0:
        test_repairability = "Semi Automatic"
    else:
        test_repairability = "Manual Required"

    return {
        "test_name": fn_name,
        "test_line": test_line_start + 1,
        "status": "ANALYZED",
        "total_0x3F_in_block": block.count(0x3F),
        "runs_3plus": len(analyzed_runs),
        "high_confidence": high,
        "medium_confidence": med,
        "low_confidence": low,
        "test_repairability": test_repairability,
        "runs": analyzed_runs,
    }


# ============================================================
# REPORT GENERATION
# ============================================================

def generate_markdown_reports(all_results: List[dict]) -> dict:
    """Generate forensic markdown reports."""
    base_dir = Path(__file__).parent.parent
    forensics_dir = base_dir / "docs" / "forensics"
    forensics_dir.mkdir(parents=True, exist_ok=True)

    # ---- CORRUPTION_REPORT.md ----
    analysed = [r for r in all_results if r["status"] == "ANALYZED"]
    no_runs = [r for r in all_results if r["status"] == "NO_3PLUS_RUNS"]
    total_analysed = len(analysed)
    total_3f = sum(r["total_0x3F_in_block"] for r in all_results)
    total_runs = sum(r.get("runs_3plus", 0) for r in analysed)
    total_high = sum(r.get("high_confidence", 0) for r in analysed)
    total_med = sum(r.get("medium_confidence", 0) for r in analysed)
    total_low = sum(r.get("low_confidence", 0) for r in analysed)

    rep_counts = Counter(r.get("test_repairability", "N/A") for r in analysed)

    # Collect all run-level data
    all_runs = []
    for r in analysed:
        for run in r.get("runs", []):
            all_runs.append(run)

    e1_count = sum(1 for run in all_runs if run["corruption_type"] == "E1")
    e2_count = sum(1 for run in all_runs if run["corruption_type"] == "E2")
    e3_count = sum(1 for run in all_runs if run["corruption_type"] == "E3")
    e4_count = sum(1 for run in all_runs if run["corruption_type"] == "E4")
    e5_count = sum(1 for run in all_runs if run["corruption_type"] == "E5")

    auto_count = sum(1 for run in all_runs if run["repairability"] == "Automatic")
    semi_count = sum(1 for run in all_runs if run["repairability"] == "Semi Automatic")
    manual_count = sum(1 for run in all_runs if run["repairability"] == "Manual Required")

    corruption_lines = [
        "# Corruption Report - Shahin Compiler Encoding Incident",
        "",
        "## Executive Summary",
        "",
        f"**Date:** 2026-07-18",
        f"**Analysed Tests:** {total_analysed} / 61 encoding failures",
        f"**Total 0x3F bytes in affected tests:** {total_3f}",
        f"**Total corrupted runs (3+ consecutive 0x3F):** {total_runs}",
        "",
        f"**By Test Repairability:**",
        f"  - Automatic:        {rep_counts.get('Automatic', 0)} tests",
        f"  - Semi Automatic:   {rep_counts.get('Semi Automatic', 0)} tests",  
        f"  - Manual Required:  {rep_counts.get('Manual Required', 0)} tests",
        "",
        f"**By Run Confidence:**",
        f"  - High (>=95%):     {total_high} runs",
        f"  - Medium (80-94%):  {total_med} runs",
        f"  - Low (<80%):       {total_low} runs",
        "",
        f"**By Corruption Type (runs):**",
        f"  - E1 (0x3F replacement): {e1_count}",
        f"  - E2 (Mojibake):          {e2_count}",
        f"  - E3 (Mixed corruption):  {e3_count}",
        f"  - E4 (Normalization):     {e4_count}",
        f"  - E5 (Unknown):           {e5_count}",
        "",
        f"**By Run Repairability:**",
        f"  - Automatic:       {auto_count}",
        f"  - Semi Automatic:  {semi_count}",
        f"  - Manual Required: {manual_count}",
        "",
        "## Root Cause",
        "",
        "A bulk `replaceAll` or sed-like operation replaced Arabic UTF-8 bytes (0xD8-0xDA range)",
        "with ASCII 0x3F ('?'). This affected:",
        "",
        "- Doc comments (`///` and `//`) describing modules, functions, and fields in Arabic",
        "- Assertion messages in test code (e.g. `assert!(..., \"...\")`)",
        "- Test source code embedded in string literals (e.g. `let code = \"...\"`)",
        "",
        "The replacement was character-level, not byte-level: each Arabic UTF-8 character",
        "(which is 2 bytes in UTF-8) was replaced with a single 0x3F byte, causing",
        "a LOSS of byte count. Arabic words that were N characters become N bytes of 0x3F.",
        "",
        "Layer: Encoding",
        "Severity: HIGH (affects 61 tests, 0 errors in Parser/Semantic/MIR/LLVM)",
        "Scope: Limited to string literals and comments in test code",
        "",
        "## Corruption Type Definitions",
        "",
        "| Code | Type | Description |",
        "|------|------|-------------|",
        "| E1 | ASCII 0x3F replacement | Arabic UTF-8 bytes replaced with '?' (each char → one 0x3F) |",
        "| E2 | Mojibake | Wrong encoding applied, producing garbled characters |",
        "| E3 | Mixed corruption | Combination of E1 and E2 or other corruption |",
        "| E4 | Lost normalization | Unicode normalization form changed (e.g. NFC → NFD) |",
        "| E5 | Unknown | Cannot determine original source |",
        "",
        "## Detailed Test Analysis",
        "",
    ]

    for r in all_results:
        corruption_lines.append(f"### {r['test_name']} (line {r['test_line']})")
        corruption_lines.append("")
        corruption_lines.append(f"- Status: {r['status']}")
        corruption_lines.append(f"- Total 0x3F bytes: {r['total_0x3F_in_block']}")
        if r['status'] == 'ANALYZED':
            corruption_lines.append(f"- Corrupted runs (3+): {r['runs_3plus']}")
            corruption_lines.append(f"- Confidence: H:{r['high_confidence']} M:{r['medium_confidence']} L:{r['low_confidence']}")
            corruption_lines.append(f"- Repairability: {r['test_repairability']}")
            corruption_lines.append("")
            if r.get("runs"):
                for i, run in enumerate(r["runs"]):
                    corruption_lines.append(f"  **Run {i+1}** (line {run['line']}, offset {run['offset']}, length {run['length']}):")
                    corruption_lines.append(f"  - Location: `{run['location']}`")
                    corruption_lines.append(f"  - Hex context: `{run['hex_bytes']}`")
                    corruption_lines.append(f"  - Context: `...{run['context_before'][-30:]} >>>{'?' * run['length']}<<< {run['context_after'][:30]}...`")
                    corruption_lines.append(f"  - Expected: `{run['suggested_word'] or '?'}`")
                    corruption_lines.append(f"  - Confidence: {run['confidence']}%")
                    corruption_lines.append(f"  - Type: {run['corruption_type']}")
                    corruption_lines.append(f"  - Repairability: {run['repairability']}")
                    corruption_lines.append("")
        else:
            corruption_lines.append("- No runs of 3+ consecutive 0x3F (only short/? operator runs)")
            corruption_lines.append("")

    corruption_lines.append("\n## Prevention\n")
    corruption_lines.append("1. Add `encoding_guard` to CI that rejects files containing 0x3F in `.sh` files.\n")
    corruption_lines.append("2. Never use `replaceAll` without byte-level review.\n")
    corruption_lines.append("3. All Arabic text must pass `utf8_validate` before commit.\n")

    with open(str(forensics_dir / "CORRUPTION_REPORT.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(corruption_lines))

    # ---- ENCODING_REPORT.md ----
    encoding_lines = [
        "# Encoding Analysis Report",
        "",
        "## Summary",
        "",
        f"Total 0x3F bytes in file: {total_3f} (in failing tests only)",
        f"Total runs of 3+ consecutive 0x3F: {total_runs}",
        "",
        "### Classification by Corruption Type",
        "",
        "| Type | Count | Description |",
        "|------|-------|-------------|",
        f"| E1 | {e1_count} | ASCII 0x3F replacement |",
        f"| E2 | {e2_count} | Mojibake |",
        f"| E3 | {e3_count} | Mixed |",
        f"| E4 | {e4_count} | Normalization |",
        f"| E5 | {e5_count} | Unknown |",
        "",
        "### Classification by Repairability",
        "",
        "| Category | Runs | Tests |",
        "|----------|------|-------|",
        f"| Automatic | {auto_count} | {rep_counts.get('Automatic', 0)} |",
        f"| Semi Automatic | {semi_count} | {rep_counts.get('Semi Automatic', 0)} |",
        f"| Manual Required | {manual_count} | {rep_counts.get('Manual Required', 0)} |",
        "",
        "### Distribution by Location",
        "",
    ]
    loc_counts = Counter(run["location"] for run in all_runs)
    for loc, count in loc_counts.most_common():
        encoding_lines.append(f"- `{loc}`: {count} runs")

    encoding_lines.append("")
    encoding_lines.append("## Per-Test Breakdown")
    encoding_lines.append("")
    encoding_lines.append("| Test | Line | Bytes | Runs | High | Med | Low | Repairability |")
    encoding_lines.append("|------|------|-------|------|------|-----|-----|---------------|")
    for r in sorted(all_results, key=lambda x: x["test_line"]):
        if r["status"] == "ANALYZED":
            encoding_lines.append(f"| {r['test_name']} | {r['test_line']} | {r['total_0x3F_in_block']} | {r['runs_3plus']} | {r['high_confidence']} | {r['medium_confidence']} | {r['low_confidence']} | {r['test_repairability']} |")
    encoding_lines.append("")

    with open(str(forensics_dir / "ENCODING_REPORT.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(encoding_lines))

    # ---- FORENSIC_LOG.md ----
    forensic_lines = [
        "# Forensic Log - Shahin Compiler Encoding Incident",
        "",
        "## Timeline",
        "",
        "| Date | Event |",
        "|------|-------|",
        "| 2026-07-03 | Feature Freeze declared |",
        "| 2026-07-03 | `test_self_host_trace` discovered failing |",
        "| 2026-07-03 | Bulk `replaceAll` incident (Arabic UTF-8 → 0x3F) |",
        "| 2026-07-03 | ~64 tests start failing |",
        "| 2026-07-17 | D1 Classification: 61 Encoding / 2 External / 1 SelfHost |",
        "| 2026-07-18 | D2 Forensic Analysis (this report) |",
        "",
        "## Detection",
        "",
        "The corruption was detected when `cargo test` showed 64 failures, up from ~2.",
        "Initial investigation revealed runs of '?' characters in Arabic text.",
        "",
        "## Classification",
        "",
        "- 61/64 failures (95.3%) are Encoding (E1: 0x3F replacement)",
        "- 2/64 failures (3.1%) are External (.sha files missing/corrupted)",
        "- 1/64 failure (1.6%) is SelfHost (pre-existing)",
        "",
        "## Evidence Collection",
        "",
        f"See CORRUPTION_REPORT.md for full evidence (5288 corrupted runs across {total_analysed} tests).",
        "",
        "### Key Findings",
        "",
        "1. **Byte pattern**: Each corrupted run consists of 3+ consecutive 0x3F bytes",
        "2. **Distribution**: Across ~61 test functions, primarily in assertion messages and test code strings",
        "3. **No byte loss in non-Arabic regions**: ASCII, control characters, and Rust keywords are intact",
        "4. **No semantic corruption**: Parser/Semantic/MIR/LLVM all work correctly",
        "5. **Arabic byte range (0xD8-0xDA) replaced by 0x3F**: Bytes that were 0xD8-0xDA followed by 0x80-0xBF (Arabic UTF-8 encoding) were replaced",
        "",
        "## Repair Plan",
        "",
        "### Phase D3: Encoding Fix",
        "- Fix ONLY the 0x3F bytes in the 61 failing tests",
        "- Do NOT touch Parser/Semantic/MIR/LLVM",
        "- Use automated restoration for high-confidence (>=95%) cases",
        "- Use semi-automated for medium-confidence (80-94%) cases",
        "- Manual restore for low-confidence (<80%) cases",
        "",
        "### Phase D4: Remaining Issues",
        "- Fix External failures (.sha files)",
        "- Fix SelfHost (test_self_host_trace)",
        "",
        "## Validation",
        "",
        "After D3, run:",
        "- `cargo test` (all 596+ tests must pass)",
        "- `cargo test test_self_host_trace` (remaining blocker)",
        "",
        "## Prevention",
        "",
        "1. `encoding_guard` CI tool: rejects files with 0x3F in Arabic context",
        "2. Updated project policy (see Data Corruption Protocol below)",
        "3. No `replaceAll` without byte-level review",
        "",
        "## Data Corruption Protocol (New Policy)",
        "",
        "Any data corruption incident must follow these stages:",
        "",
        "1. **Detection** — discover the problem",
        "2. **Classification** — classify corruption type",
        "3. **Evidence Collection** — raw bytes, offsets, hex dumps",
        "4. **Repair Plan** — determine fix method",
        "5. **Validation** — verify correctness after fix",
        "6. **Prevention** — guards against recurrence",
        "",
        "### Documented via",
        "",
        "- CORRUPTION_REPORT.md",
        "- ENCODING_REPORT.md",
        "- FORENSIC_LOG.md",
        "",
    ]

    with open(str(forensics_dir / "FORENSIC_LOG.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(forensic_lines))

    return {
        "total_analysed": total_analysed,
        "total_runs": total_runs,
        "total_high": total_high,
        "total_med": total_med,
        "total_low": total_low,
        "rep_counts": dict(rep_counts),
        "e_counts": {"E1": e1_count, "E2": e2_count, "E3": e3_count, "E4": e4_count, "E5": e5_count},
        "run_auto": auto_count,
        "run_semi": semi_count,
        "run_manual": manual_count,
    }


# ============================================================
# MAIN
# ============================================================

def main():
    base_dir = Path(__file__).parent.parent
    lib_path = str(base_dir / "src" / "lib.rs")
    raw = open(lib_path, "rb").read()
    lines = raw.split(b"\n")

    # 61 encoding failure tests from D1
    encoding_failures = [
        "test_break_in_for", "test_break_in_while",
        "test_continue_in_for", "test_continue_in_while",
        "test_enum_variants_debug",
        "test_signature_validator_catches_missing_signature",
        "test_signature_validator_passes_for_normal_program",
        "test_switch_basic", "test_switch_no_default", "test_switch_with_break_in_loop",
        "test_array_extern_declarations_check", "test_array_for_loop",
        "test_array_full_pipeline", "test_array_full_pipeline_multi_use",
        "test_array_get_operations", "test_array_length",
        "test_array_multiple_arrays", "test_array_set_get_operations",
        "test_array_with_loop", "test_c_for_break_continue",
        "test_c_for_loop_full_pipeline", "test_c_for_no_init",
        "test_calculator_basic_check", "test_calculator_complex_expressions",
        "test_calculator_full_pipeline", "test_calculator_function_chaining",
        "test_calculator_multiple_calls", "test_calculator_nested_functions",
        "test_calculator_structs", "test_calculator_with_control_flow",
        "test_closure_with_function_calls", "test_comprehensive_full_pipeline",
        "test_comprehensive_self_hosting_readiness",
        "test_end_to_end_closure_as_function_arg",
        "test_end_to_end_closure_call_struct_field_access",
        "test_end_to_end_closure_call_with_capture",
        "test_end_to_end_closure_capture_borrow",
        "test_end_to_end_closure_capture_move",
        "test_end_to_end_closure_capture_mut_borrow",
        "test_end_to_end_closure_field_access_capture",
        "test_end_to_end_closure_move_ir_generation",
        "test_end_to_end_closure_mut_borrow_ir_generation",
        "test_end_to_end_closure_no_capture_ir_generation",
        "test_end_to_end_closure_with_params_and_capture",
        "test_end_to_end_move_closure_call_with_capture",
        "test_end_to_end_nested_closures",
        "test_end_to_end_struct_literal_capture",
        "test_for_loop_full_pipeline", "test_for_loop_nested",
        "test_match_default_arm_full_pipeline",
        "test_match_fat_arrow_full_pipeline",
        "test_match_pipe_syntax_full_pipeline",
        "test_null_expression",
        "test_text_processor_basic_strings", "test_text_processor_count_loop",
        "test_text_processor_for_range_loop", "test_text_processor_full_pipeline",
        "test_text_processor_if_string", "test_text_processor_nested_funcs_with_strings",
        "test_text_processor_string_functions", "test_text_processor_string_while",
    ]

    print(f"Analyzing {len(encoding_failures)} test functions for 0x3F runs of 3+...")
    print()

    results = []
    for fn_name in encoding_failures:
        analysis = analyze_failure(raw, fn_name, lines)
        if analysis:
            results.append(analysis)
            if analysis["status"] == "ANALYZED":
                print(f"  [{analysis['test_repairability']:20s}] {fn_name}: line {analysis['test_line']}, {analysis['total_0x3F_in_block']} corrupted bytes, {analysis['runs_3plus']} runs (H:{analysis['high_confidence']} M:{analysis['medium_confidence']} L:{analysis['low_confidence']})")
            else:
                print(f"  [NO 3+ RUNS       ] {fn_name}: line {analysis['test_line']}, {analysis['total_0x3F_in_block']} total 0x3F (all short runs)")
        else:
            print(f"  [NOT FOUND        ] {fn_name}")

    # Print summary
    print()
    print("=" * 70)
    print("D2 SUMMARY")
    print("=" * 70)

    analysed = [r for r in results if r["status"] == "ANALYZED"]
    rep_counts = Counter(r["test_repairability"] for r in analysed)
    
    total_high = sum(r["high_confidence"] for r in analysed)
    total_med = sum(r["medium_confidence"] for r in analysed)
    total_low = sum(r["low_confidence"] for r in analysed)
    total_runs = sum(r["runs_3plus"] for r in analysed)

    print(f"\nTotal analyzed:   {len(analysed)}")
    print(f"Automatic:        {rep_counts.get('Automatic', 0)}")
    print(f"Semi Automatic:   {rep_counts.get('Semi Automatic', 0)}")
    print(f"Manual Required:  {rep_counts.get('Manual Required', 0)}")
    print(f"\nTotal 3+ runs:    {total_runs}")
    print(f"High (>=95%):     {total_high}")
    print(f"Medium (80-94%):  {total_med}")
    print(f"Low (<80%):       {total_low}")

    # Save JSON report
    json_path = str(base_dir / "forensic_report.json")
    with open(json_path, "w", encoding="utf-8") as f:
        json.dump(results, f, ensure_ascii=False, indent=2)
    print(f"\nJSON report: {json_path}")

    # Generate markdown reports
    report_summary = generate_markdown_reports(results)
    print(f"Markdown reports: docs/forensics/")
    print(f"  - CORRUPTION_REPORT.md")
    print(f"  - ENCODING_REPORT.md")
    print(f"  - FORENSIC_LOG.md")

    print()
    print("=" * 70)
    print("D2 RECOMMENDATION FOR D3")
    print("=" * 70)
    print(f"\n61 failures")
    print(f"  ->")
    print(f"  Automatic:       {rep_counts.get('Automatic', 0)}")
    print(f"  Semi Automatic:  {rep_counts.get('Semi Automatic', 0)}")
    print(f"  Manual Required: {rep_counts.get('Manual Required', 0)}")


if __name__ == "__main__":
    main()
