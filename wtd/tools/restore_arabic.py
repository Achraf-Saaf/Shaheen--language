#!/usr/bin/env python3
"""
Shahin lib.rs Arabic Text Restoration Tool v2
=============================================
Phase 2.5: Context-aware analysis of corrupted Arabic in test functions.

Approach:
1. Parse each test function from corrupted lib.rs
2. Find string literals containing ? (corrupted Arabic)
3. Use test name + code structure + known patterns to infer correct Arabic
4. Assign confidence scores (0-100%)
5. Produce structured JSON report for human review

Usage:
    python tools/restore_arabic.py --report [output.json]
    python tools/restore_arabic.py --summary [report.json]
    python tools/restore_arabic.py --html [report.json] [output.html]
"""

import re
import json
import os
import sys
from pathlib import Path
from typing import Dict, List, Tuple, Optional


# ============================================================
# PHASE 1: COMPLETE SHAHIN ARABIC DICTIONARY
# ============================================================

# Canonical keyword dict: { canonical_form: (meaning, category, [spellings]) }
KEYWORDS = {
    "دالة":      ("function", "declaration", ["داله", "دالة", "وظيفه", "وظيه", "وظيفة", "وظايف", "عمل"]),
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
    "كـ":        ("as", "coercion", ["كـ", "ك", "as"]),
    "كـ_غير_آمن":("unsafe_cast", "coercion", ["كـ_غير_آمن"]),
    "تزامني":    ("async", "concurrency", ["تزامني", "تزامن"]),
    "انتظر":     ("await", "concurrency", ["انتظر"]),
    "غلاق":      ("closure", "closure", ["غلاق", "closure", "fn"]),
    "نقل":       ("move", "closure", ["نقل", "move"]),
    "دع":        ("let", "pattern", ["دع"]),
    "اذا_دع":    ("if_let", "pattern", ["اذا_دع"]),
    "بينما_دع":  ("while_let", "pattern", ["بينما_دع"]),
    "متحرك":     ("mutable", "mut_ref", ["متحرك"]),
}

BUILTIN_TYPES = {
    "عدد":      ("integer", ["عدد", "عدد_صحيح", "رقم"]),
    "نص":       ("string", ["نص"]),
    "منطقي":    ("boolean", ["منطقي"]),
    "فراغ":     ("void", ["فراغ"]),
    "حرف":      ("char", ["حرف"]),
    "بايت":     ("byte", ["بايت"]),
    "نتيجة":    ("result", ["نتيجة"]),
    "عشري":     ("float", ["عشري"]),
    "مؤشر":     ("pointer", ["مؤشر"]),
    "مصفوفة":   ("array", ["مصفوفة"]),
    "قائمة":    ("list", ["قائمة"]),
    "متجه":     ("vector", ["متجه"]),
    "خيار":     ("option", ["خيار"]),
    "قاموس":    ("hashmap", ["قاموس"]),
    "عقدة":     ("node", ["عقدة"]),
}

# Common single-letter Arabic identifier names
IDENTIFIERS = ["س", "ص", "ع", "ن", "م", "ط", "ك", "ل", "و", "ح", "ف", "ت", "ي", "ب", "ا", "ر", "د", "ق", "ز", "ش", "غ", "ض", "خ", "ث", "ذ", "ظ"]

# Build lookup: { spelling: (canonical, meaning, category) }
ALL_WORDS: Dict[str, Tuple[str, str, str]] = {}
for canonical, (meaning, category, spellings) in KEYWORDS.items():
    for s in spellings:
        ALL_WORDS[s] = (canonical, meaning, category)
for canonical, (meaning, spellings) in BUILTIN_TYPES.items():
    for s in spellings:
        if s not in ALL_WORDS:
            ALL_WORDS[s] = (canonical, meaning, "type")
for c in IDENTIFIERS:
    if c not in ALL_WORDS:
        ALL_WORDS[c] = (c, "identifier", "identifier")


# ============================================================
# TEST NAME → EXPECTED KEYWORD MAPPING
# ============================================================

# Extract English meaning from test name → likely Arabic
TEST_NAME_KEYWORD_HINTS = {
    "var": "متغير",
    "variable": "متغير",
    "const": "ثابت",
    "constant": "ثابت",
    "fn": "دالة",
    "function": "دالة",
    "func": "دالة",
    "decl": "متغير",
    "declare": "متغير",
    "import": "استورد",
    "extern": "خارجي",
    "external": "خارجي",
    "public": "عام",
    "print": "اطبع",
    "println": "اطبع",
    "input": "ادخل",
    "read": "ادخل",
    "if": "اذا",
    "else": "غير",
    "elif": "غير_إذا",
    "while": "بينما",
    "for": "لكل",
    "from": "من",
    "to": "الى",
    "repeat": "كرر",
    "loop": "كرر",
    "return": "ارجع",
    "break": "اكسر",
    "continue": "اكمل",
    "match": "طابق",
    "switch": "اختر",
    "case": "حالة",
    "default": "افتراضي",
    "struct": "هيكل",
    "enum": "نوع",
    "impl": "تنفيذ",
    "trait": "صفة",
    "type": "صنف",
    "alias": "صنف",
    "true": "صحيح",
    "false": "خطأ",
    "null": "فارغ",
    "none": "لا_شئ",
    "some": "بعض",
    "and": "و",
    "or": "او",
    "not": "ليس",
    "true": "صحيح",
    "try": "جرب",
    "catch": "التقط",
    "throw": "رم",
    "cast": "كـ",
    "as_cast": "كـ",
    "unsafe": "غير_امن",
    "async": "تزامني",
    "await": "انتظر",
    "closure": "غلاق",
    "clos": "غلاق",
    "capture": "غلاق",
    "move": "نقل",
    "let": "دع",
    "if_let": "اذا_دع",
    "while_let": "بينما_دع",
    "mut": "متحرك",
    "mutable": "متحرك",
    "borrow": "متحرك",
    "ref": "متحرك",
}

# Common Shahin code patterns in tests
CODE_PATTERNS = {
    # Function definition
    r"دالة\s+(\w+)": r"????? \1",
    r"داله\s+(\w+)": r"????? \1",
    # Variable declaration  
    r"متغير\s+(\w+)\s*=": r"????? \1 =",
    # Print
    r"اطبع\s*(": r"????? (",
    # Return
    r"ارجع\s+": r"????? ",
    # While
    r"بينما\s*(": r"????? (",
    # If
    r"اذا\s*(": r"???? (",
    "غير_إذا": r"????_???",
}

# Known Shahin error message patterns (from actual code)
ERROR_MESSAGE_PATTERNS: List[Tuple[str, str, float]] = [
    # (arabic_original, corrupted_pattern, confidence_if_pattern_matches)
    ("خطأ في التجميع", "???? ?? ???????", 0.98),
    ("خطأ في التحليل", "???? ?? ???????", 0.85),  # ambiguous with above
    ("خطأ في النوع", "???? ?? ?????", 0.95),
    ("خطأ مطابق", "???? ??????", 0.95),
    ("خطأ في التشغيل", "???? ?? ???????", 0.85),
    ("خطأ في الوصول إلى مصفوفة", "???? ?? ?????? ??? ???????", 0.90),
    ("خطأ في الفهرس", "???? ?? ??????", 0.95),
    ("خطأ في bounds", "???? ?? bounds", 0.98),
    ("خطأ في القيمة", "???? ?? ???????", 0.85),
    ("تحذير: لا يمكن إثبات", "??????: ?? ???? ??????", 0.90),
    ("الرجاء التصريح بنوع", "?????? ????????? ????", 0.90),
    ("النوع غير متوافق", "?????? ???? ????", 0.90),
    ("خطأ في العدد", "???? ?? ?????", 0.80),
    ("لم يتم العثور على المتغير", "?? ???? ?????? ?? ???????", 0.85),
    ("تم بنجاح", "?? ?????", 0.95),
    ("مرحبا بالعالم", "????? ??????", 0.98),
    ("شاهين", "?????", 0.99),
]


# ============================================================
# HELPERS
# ============================================================

def read_file_utf8(path: str) -> str:
    with open(path, "rb") as f:
        raw = f.read()
    if raw[:3] == b"\xef\xbb\xbf":
        raw = raw[3:]
    return raw.decode("utf-8")

def write_file_utf8(path: str, text: str) -> None:
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)

def safe_console(s: str, maxlen: int = 40) -> str:
    if not isinstance(s, str):
        s = str(s)
    result = "".join(c if ord(c) < 128 else "." for c in s)
    if len(result) > maxlen:
        result = result[:maxlen-3] + "..."
    return result

def levenshtein(a: str, b: str) -> int:
    """Simple Levenshtein distance for fuzzy matching."""
    m, n = len(a), len(b)
    dp = [[0]*(n+1) for _ in range(m+1)]
    for i in range(m+1): dp[i][0] = i
    for j in range(n+1): dp[0][j] = j
    for i in range(1, m+1):
        for j in range(1, n+1):
            cost = 0 if a[i-1] == b[j-1] else 1
            dp[i][j] = min(dp[i-1][j]+1, dp[i][j-1]+1, dp[i-1][j-1]+cost)
    return dp[m][n]


# ============================================================
# CORRUPTED TEXT ANALYSIS
# ============================================================

def is_likely_rust_qm(text: str, pos: int) -> bool:
    """Check if a ? at pos is likely Rust code (not corrupted Arabic)."""
    # Check for {:?} format specifier
    before = text[max(0, pos-3):pos]
    if before.endswith("{:") or before.endswith("{:"):
        return True
    # Check for ? operator (at end of expression, before ;)
    after = text[pos+1:pos+5]
    if after.startswith(";") or after.startswith(")") or after.startswith(",") or after.startswith("}"):
        return True
    # Check for ? in doc comment (/**/)
    return False

def extract_string_literals(text: str) -> List[dict]:
    """Extract string literals that contain ? (potential corruption)."""
    results = []
    lines = text.split("\n")
    for line_idx, line in enumerate(lines):
        # Find double-quoted strings
        in_str = False
        str_start = 0
        i = 0
        while i < len(line):
            if line[i] == '"' and (i == 0 or line[i-1] != '\\'):
                if not in_str:
                    in_str = True
                    str_start = i
                else:
                    string_content = line[str_start+1:i]
                    if "?" in string_content and "{:?" not in string_content:
                        results.append({
                            "line": line_idx + 1,
                            "full_line": line.strip(),
                            "str_content": string_content,
                            "str_start": str_start,
                            "str_end": i,
                        })
                    in_str = False
            i += 1
    return results


def find_qm_words(text: str, line: int) -> List[dict]:
    """
    For a given line, find all contiguous ? sequences and try to determine
    what Arabic words they represent.
    """
    lines = text.split("\n")
    if line < 1 or line > len(lines):
        return []
    line_text = lines[line - 1]
    
    # Find all ? runs (contiguous ? characters)
    runs = []
    i = 0
    while i < len(line_text):
        if line_text[i] == "?":
            start = i
            while i < len(line_text) and line_text[i] == "?":
                i += 1
            length = i - start
            # Check if this is Rust ? operator, not corruption
            before_chars = line_text[max(0, start-3):start]
            after_chars = line_text[i:i+3]
            
            is_rust = (
                before_chars.endswith("{:") or  # {:?}
                after_chars.startswith(";") or
                after_chars.startswith(")") or
                after_chars.startswith(",") or
                after_chars.startswith("}") or
                after_chars.startswith("]") or
                before_chars.endswith("?")  # Chained ?
            )
            
            if not is_rust:
                context_before = line_text[max(0, start-15):start].strip()
                context_after = line_text[i:min(len(line_text), i+15)].strip()
                runs.append({
                    "length": length,
                    "col_start": start,
                    "context_before": context_before,
                    "context_after": context_after,
                    "is_rust_operator": False,
                })
        else:
            i += 1
    return runs


def match_qm_to_word(qm_length: int, context_before: str, context_after: str, test_name: str) -> List[dict]:
    """
    Match a ? run to possible Arabic words.
    Returns candidates with confidence scores.
    """
    candidates = []
    
    # Strategy 1: Exact length match with known keywords
    for spelling, (canonical, meaning, category) in ALL_WORDS.items():
        if len(spelling) == qm_length:
            score = 50.0  # Base score
            reasons = []
            
            # Test name hints
            test_lower = test_name.lower()
            # Match English meaning to test name keywords
            for eng_word, arabic in TEST_NAME_KEYWORD_HINTS.items():
                if arabic in (spelling, canonical) and eng_word in test_lower:
                    score += 25
                    reasons.append(f"Test name '{test_name}' contains '{eng_word}' -> '{canonical}'")
                    break
            
            # Context hints (what comes before/after)
            before = context_before.strip()
            after = context_after.strip()
            
            # Likely position in code patterns
            if before.endswith("=") or before.endswith(":"):
                score += 5  # After assign/type
            
            # After keyword like 'متغير', expect 1-char variable
            if canonical == "متغير" and qm_length == 1 and (not after or after.startswith("=") or after.startswith(" ")):
                score += 15
                reasons.append("Context: 'متغير' declaration, single var name")
            
            # After `دالة`, expect function name
            if category == "declaration" and canonical in ("دالة", "داله") and not after.startswith("="):
                score += 10
            
            # Boolean context
            if canonical in ("صحيح", "خطأ") and ("==" in before or "=" in before or "return" in before):
                score += 15
                reasons.append("Context: boolean value expected")
            
            # Before '(' could be function call
            if after.startswith("(") and meaning in ("print", "function"):
                score += 15
                reasons.append("Context: before '(' suggests function call")
            
            # Single-letter identifier in code context
            if category == "identifier" and qm_length == 1 and before and not after.startswith(("(", ")", " ", "")):
                score += 5
            
            # Remove Rust false positives
            if qm_length == 1 and (":?" in before or "? " in context_before):
                continue  # Skip likely Rust format specifiers
            
            if score > 0:
                candidates.append({
                    "word": spelling,
                    "canonical": canonical,
                    "meaning": meaning,
                    "category": category,
                    "score": min(score, 95),  # Cap at 95, extra for exact match
                    "reasons": reasons[:3],
                })
    
    # Strategy 2: Check against known error message patterns
    for arabic_orig, corrupted_pat, conf in ERROR_MESSAGE_PATTERNS:
        # Remove ? from both
        clean_arabic = arabic_orig.replace(" ", "")
        clean_corrupted = corrupted_pat.replace(" ", "")
        # That's too coarse, let's do smarter matching
        if qm_length == len(arabic_orig) and len(corrupted_pat) == len(arabic_orig):
            score = conf * 100
            candidates.append({
                "word": arabic_orig,
                "canonical": arabic_orig,
                "meaning": "error_message",
                "category": "error_pattern",
                "score": score,
                "reasons": [f"Matches known error pattern '{arabic_orig[:20]}...'"],
            })
    
    # Sort by score descending
    candidates.sort(key=lambda c: -c["score"])
    return candidates[:10]


def analyze_test(test_name: str, test_code: str, line_offset: int) -> List[dict]:
    """Analyze a single test function for corrupted Arabic."""
    lines = test_code.split("\n")
    runs = []
    
    for line_idx, line in enumerate(lines):
        # Find ? runs in string literals only
        in_str = False
        str_start = 0
        i = 0
        while i < len(line):
            if line[i] == '"' and (i == 0 or line[i-1] != '\\'):
                if not in_str:
                    in_str = True
                    str_start = i
                else:
                    # End of string - analyze content
                    str_content = line[str_start+1:i]
                    # Find ? runs within the string
                    j = 0
                    while j < len(str_content):
                        if str_content[j] == "?":
                            qm_start = j
                            while j < len(str_content) and str_content[j] == "?":
                                j += 1
                            qm_length = j - qm_start
                            # Skip {:?} alone
                            if qm_length == 1 and j+2 < len(str_content) and str_content[qm_start:qm_start+2] == "?}":
                                continue
                            
                            before_qm = str_content[max(0, qm_start-15):qm_start].strip()
                            after_qm = str_content[j:min(len(str_content), j+15)].strip()
                            
                            candidates = match_qm_to_word(qm_length, before_qm, after_qm, test_name)
                            if candidates:
                                runs.append({
                                    "line": line_offset + line_idx + 1,
                                    "length": qm_length,
                                    "context_before": before_qm,
                                    "context_after": after_qm,
                                    "candidates": candidates,
                                    "best_score": candidates[0]["score"],
                                    "best_word": candidates[0]["word"],
                                    "in_string": True,
                                })
                        else:
                            j += 1
                    in_str = False
            i += 1
    
    return runs


def extract_test_functions(text: str):
    """Extract all test functions with their code blocks."""
    lines = text.split("\n")
    tests = []
    i = 0
    while i < len(lines):
        if re.match(r"^\s*#\[test\]", lines[i]):
            start_line = i
            fn_name = None
            fn_line = None
            for j in range(i + 1, min(i + 5, len(lines))):
                m = re.match(r"^\s*(?:pub\s+)?fn\s+(\w+)", lines[j])
                if m:
                    fn_name = m.group(1)
                    fn_line = j
                    break
            if fn_name:
                brace_count = 0
                found_open = False
                end_line = i
                for k in range(fn_line, len(lines)):
                    brace_count += lines[k].count("{")
                    brace_count -= lines[k].count("}")
                    if brace_count > 0:
                        found_open = True
                    if found_open and brace_count == 0:
                        end_line = k
                        break
                code = "\n".join(lines[i:end_line + 1])
                tests.append({
                    "name": fn_name,
                    "start_line": start_line + 1,
                    "end_line": end_line + 1,
                    "code": code,
                    "abs_start": i,
                    "abs_end": end_line,
                })
                i = end_line + 1
            else:
                i += 1
        else:
            i += 1
    return tests


def classify_confidence(score: float) -> str:
    if score >= 85:
        return "high"
    elif score >= 60:
        return "medium"
    else:
        return "low"


def build_report(lib_path: str, output_path: str) -> dict:
    """Build the complete restoration report."""
    text = read_file_utf8(lib_path)
    tests = extract_test_functions(text)
    
    report = {
        "file": lib_path,
        "total_lines": len(text.split("\n")),
        "total_tests": len(tests),
        "test_analyses": [],
        "statistics": {
            "tests_with_corruption": 0,
            "total_runs": 0,
            "high": 0,
            "medium": 0,
            "low": 0,
            "by_test": {},
        }
    }
    
    for test in tests:
        runs = analyze_test(test["name"], test["code"], test["start_line"])
        if not runs:
            continue
        
        report["statistics"]["tests_with_corruption"] += 1
        report["statistics"]["total_runs"] += len(runs)
        
        # Count by confidence
        test_high = sum(1 for r in runs if classify_confidence(r["best_score"]) == "high")
        test_med = sum(1 for r in runs if classify_confidence(r["best_score"]) == "medium")
        test_low = sum(1 for r in runs if classify_confidence(r["best_score"]) == "low")
        
        report["statistics"]["high"] += test_high
        report["statistics"]["medium"] += test_med
        report["statistics"]["low"] += test_low
        report["statistics"]["by_test"][test["name"]] = {
            "total": len(runs),
            "high": test_high,
            "medium": test_med,
            "low": test_low,
        }
        
        test_entry = {
            "name": test["name"],
            "start_line": test["start_line"],
            "end_line": test["end_line"],
            "overall_confidence": round(sum(r["best_score"] for r in runs) / len(runs), 1) if runs else 0,
            "runs": [{
                "line": r["line"],
                "length": r["length"],
                "context_before": r["context_before"],
                "context_after": r["context_after"],
                "confidence": classify_confidence(r["best_score"]),
                "best_score": r["best_score"],
                "best_word": r["best_word"],
                "candidates": [
                    {"word": c["word"], "score": round(c["score"], 1), "reasons": c.get("reasons", [])}
                    for c in r["candidates"][:5]
                ],
                "approved": False,
                "approved_word": None,
            } for r in runs]
        }
        
        report["test_analyses"].append(test_entry)
    
    # Sort tests: easiest first (highest confidence)
    report["test_analyses"].sort(key=lambda t: -t["overall_confidence"])
    
    with open(output_path, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)
    
    return report


def print_summary(report_path: str):
    """Print a human-readable summary."""
    with open(report_path, "r", encoding="utf-8") as f:
        r = json.load(f)
    
    print(f"File: {r['file']}")
    print(f"Total lines: {r['total_lines']}")
    print(f"Total test functions: {r['total_tests']}")
    print(f"Tests with corruption: {r['statistics']['tests_with_corruption']}")
    print(f"Total ?-runs: {r['statistics']['total_runs']}")
    print(f"High confidence: {r['statistics']['high']}")
    print(f"Medium confidence: {r['statistics']['medium']}")
    print(f"Low confidence: {r['statistics']['low']}")
    print()
    
    # Show first 15 tests
    for ta in r["test_analyses"][:15]:
        hc = r["statistics"]["by_test"][ta["name"]]["high"]
        mc = r["statistics"]["by_test"][ta["name"]]["medium"]
        lc = r["statistics"]["by_test"][ta["name"]]["low"]
        print(f"[{ta['name']}] L{ta['start_line']}-{ta['end_line']} "
              f"conf={ta['overall_confidence']} (H:{hc} M:{mc} L:{lc})")
        
        # Show first few runs
        for run in ta["runs"][:3]:
            safe_before = safe_console(run["context_before"][-20:], 25)
            safe_after = safe_console(run["context_after"][:20], 25)
            best = run.get("best_word", "?")
            safe_best = safe_console(best, 15)
            print(f"  L{run['line']}: [{run['length']}q] ...{safe_before} | {safe_after}  -> '{safe_best}' ({run['confidence']})")
        if len(ta["runs"]) > 3:
            print(f"  ... ({len(ta['runs'])} total runs)")
        print()


def generate_html_report(report_path: str, html_path: str):
    """Generate an interactive HTML review report."""
    with open(report_path, "r", encoding="utf-8") as f:
        r = json.load(f)
    
    html = """<!DOCTYPE html>
<html lang="en">
<head><meta charset="UTF-8"><title>Shahin lib.rs Restoration Report</title>
<style>
body { font-family: monospace; margin: 20px; background: #1e1e1e; color: #d4d4d4; }
h1, h2, h3 { color: #569cd6; }
.stats { background: #252526; padding: 15px; border-radius: 5px; margin: 10px 0; }
.test { background: #252526; padding: 10px; margin: 8px 0; border-left: 3px solid #569cd6; }
.run { margin: 5px 0 5px 20px; padding: 5px; border-left: 2px solid #555; }
.high { color: #4ec9b0; }
.medium { color: #ce9178; }
.low { color: #f44747; }
.cand { margin-left: 15px; font-size: 0.9em; }
.approved { background: #1e3a1e; }
.ctx { color: #9cdcfe; }
</style>
</head>
<body>
<h1>Shahin lib.rs Corruption Restoration Report</h1>
<div class="stats">
<h3>Statistics</h3>
<table border="0">
<tr><td>File:</td><td>%s</td></tr>
<tr><td>Tests with corruption:</td><td>%d</td></tr>
<tr><td>Total ?-runs:</td><td>%d</td></tr>
<tr><td>High confidence:</td><td class="high">%d</td></tr>
<tr><td>Medium confidence:</td><td class="medium">%d</td></tr>
<tr><td>Low confidence:</td><td class="low">%d</td></tr>
</table>
</div>
<h2>Test Analyses (sorted by confidence)</h2>
""" % (
        r["file"],
        r["statistics"]["tests_with_corruption"],
        r["statistics"]["total_runs"],
        r["statistics"]["high"],
        r["statistics"]["medium"],
        r["statistics"]["low"],
    )
    
    for ta in r["test_analyses"]:
        hc = r["statistics"]["by_test"][ta["name"]]["high"]
        mc = r["statistics"]["by_test"][ta["name"]]["medium"]
        lc = r["statistics"]["by_test"][ta["name"]]["low"]
        html += f'<div class="test">'
        html += f'<h3>#{ta["name"]} <span style="font-size:0.8em;color:#888;">L{ta["start_line"]}-{ta["end_line"]}, conf={ta["overall_confidence"]}, H:{hc}/M:{mc}/L:{lc}</span></h3>\n'
        
        for run in ta["runs"]:
            cls = run["confidence"]
            best = run.get("best_word", "?")
            html += f'<div class="run {cls}">'
            html += f'L{run["line"]}: [{run["length"]}q] '
            html += f'<span class="ctx">...{run["context_before"][-30:]}</span> | '
            html += f'<span class="ctx">{run["context_after"][:30]}</span>'
            html += f' -> <strong>{best}</strong> ({cls}, {run["best_score"]})'
            html += '</div>\n'
            
            for c in run["candidates"][:3]:
                reasons = "; ".join(c.get("reasons", []))
                html += f'<div class="cand">Candidate: {c["word"]} (score={c["score"]}) {reasons}</div>\n'
            if len(run["candidates"]) > 3:
                html += f'<div class="cand">... ({len(run["candidates"])} candidates total)</div>\n'
        
        html += '</div>\n'
    
    html += "</body></html>"
    
    with open(html_path, "w", encoding="utf-8") as f:
        f.write(html)
    print(f"HTML report written to {html_path}")


# ============================================================
# MAIN
# ============================================================

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(1)
    
    command = sys.argv[1]
    base_dir = Path(__file__).parent.parent
    lib_path = str(base_dir / "src" / "lib.rs")
    
    if command == "--report":
        output = sys.argv[2] if len(sys.argv) > 2 else str(base_dir / "restore_report.json")
        r = build_report(lib_path, output)
        print(f"Report written to {output}")
        print(f"Tests with corruption: {r['statistics']['tests_with_corruption']}")
        print(f"Total ?-runs: {r['statistics']['total_runs']}")
        print(f"High: {r['statistics']['high']}, Medium: {r['statistics']['medium']}, Low: {r['statistics']['low']}")
    
    elif command == "--summary":
        report_path = sys.argv[2] if len(sys.argv) > 2 else str(base_dir / "restore_report.json")
        print_summary(report_path)
    
    elif command == "--html":
        report_path = sys.argv[2] if len(sys.argv) > 2 else str(base_dir / "restore_report.json")
        html_path = sys.argv[3] if len(sys.argv) > 3 else str(base_dir / "restore_report.html")
        generate_html_report(report_path, html_path)
    
    else:
        print(f"Unknown command: {command}")
        sys.exit(1)
