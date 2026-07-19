import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = Path(r"C:\Users\user\AppData\Local\Temp\kilo\stress_ownership")
OUT_DIR.mkdir(parents=True, exist_ok=True)

CASES = [
    {
        "name": "valid_struct_move_two_strings",
        "expect": "valid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص ملاحظة: نص }
دالة المعالجه() {
    متغير ملف1 = ملف_بيانات { معرف: 1 اسم: "أ" ملاحظة: "ب" }
    متغير ملف2 = ملف1
    اطبع_عدد(ملف2.معرف)
    اطبع_نص(ملف2.اسم)
    اطبع_نص(ملف2.ملاحظة)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_nested_struct_move",
        "expect": "valid",
        "code": r"""
هيكل شخص { اسم: نص عمر: عدد }
هيكل شركة { مدير: شخص مقر: نص }
دالة المعالجه() {
    متغير ش1 = شركة { مدير: شخص { اسم: "أحمد" عمر: 40 } مقر: "الرياض" }
    متغير ش2 = ش1
    اطبع_نص(ش2.مدير.اسم)
    اطبع_عدد(ش2.مدير.عمر)
    اطبع_نص(ش2.مقر)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_partial_field_move_then_other_field",
        "expect": "valid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 7 اسم: "سري" }
    متغير الاسم = ملف.اسم
    اطبع_عدد(ملف.معرف)
    اطبع_نص(الاسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_returned_struct_with_strings",
        "expect": "valid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة انشاء() -> ملف_بيانات {
    متغير ملف = ملف_بيانات { معرف: 9 اسم: "مرجع" }
    أرجع ملف
}
دالة المعالجه() {
    متغير ملف = انشاء()
    اطبع_عدد(ملف.معرف)
    اطبع_نص(ملف.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_function_takes_struct_by_value",
        "expect": "valid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة يستهلك(م: ملف_بيانات) {
    اطبع_عدد(م.معرف)
    اطبع_نص(م.اسم)
}
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 11 اسم: "دالة" }
    يستهلك(ملف)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_borrow_scope_ends_before_mutation",
        "expect": "valid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    {
        متغير ب = &أ
        اطبع_عدد(*ب)
    }
    أ = 20
    اطبع_عدد(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "valid_mutable_borrow_then_use_after",
        "expect": "valid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    {
        متغير ب = &mut أ
        *ب = 30
    }
    اطبع_عدد(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_direct_use_after_move",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    متغير ب = أ
    اطبع_عدد(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_string_use_after_move",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = "أصلية"
    متغير ب = أ
    اطبع_نص(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_struct_use_after_move",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() {
    متغير ملف1 = ملف_بيانات { معرف: 1 اسم: "أ" }
    متغير ملف2 = ملف1
    اطبع_نص(ملف1.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_field_use_after_field_move",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 1 اسم: "أ" }
    متغير الاسم = ملف.اسم
    اطبع_نص(ملف.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_reassign_moved_var",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    متغير ب = أ
    أ = 99
    اطبع_عدد(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_return_moved_var",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() -> عدد {
    متغير أ = 10
    متغير ب = أ
    أرجع أ
}
دالة الرئيسيه() -> عدد { أرجع 0 }
""",
    },
    {
        "name": "invalid_move_while_borrowed",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    متغير ب = &أ
    متغير ج = أ
    اطبع_عدد(ج)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_mutate_while_borrowed",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    متغير ب = &أ
    أ = 20
    اطبع_عدد(أ)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_double_mutable_borrow",
        "expect": "invalid",
        "code": r"""
دالة المعالجه() {
    متغير أ = 10
    متغير ب = &mut أ
    متغير ج = &mut أ
    *ب = 1
    *ج = 2
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_struct_move_while_borrowed",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 1 اسم: "أ" }
    متغير ر = &ملف
    متغير ملف2 = ملف
    اطبع_عدد(ملف2.معرف)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_function_consumes_then_use",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة يستهلك(م: ملف_بيانات) {
    اطبع_عدد(م.معرف)
}
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 1 اسم: "أ" }
    يستهلك(ملف)
    اطبع_نص(ملف.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_function_consumes_field_then_use_field",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة يطبع(ن: نص) {
    اطبع_نص(ن)
}
دالة المعالجه() {
    متغير ملف = ملف_بيانات { معرف: 1 اسم: "أ" }
    يطبع(ملف.اسم)
    اطبع_نص(ملف.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_nested_field_use_after_move",
        "expect": "invalid",
        "code": r"""
هيكل شخص { اسم: نص عمر: عدد }
هيكل شركة { مدير: شخص مقر: نص }
دالة المعالجه() {
    متغير ش = شركة { مدير: شخص { اسم: "أحمد" عمر: 40 } مقر: "الرياض" }
    متغير الاسم = ش.مدير.اسم
    اطبع_نص(ش.مدير.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
    {
        "name": "invalid_return_struct_after_field_move",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() -> ملف_بيانات {
    متغير ملف = ملف_بيانات { معرف: 1 اسم: "أ" }
    متغير الاسم = ملف.اسم
    أرجع ملف
}
دالة الرئيسيه() -> عدد { أرجع 0 }
""",
    },
    {
        "name": "invalid_assign_struct_after_field_move",
        "expect": "invalid",
        "code": r"""
هيكل ملف_بيانات { معرف: عدد اسم: نص }
دالة المعالجه() {
    متغير ملف1 = ملف_بيانات { معرف: 1 اسم: "أ" }
    متغير الاسم = ملف1.اسم
    متغير ملف2 = ملف1
    اطبع_نص(ملف2.اسم)
}
دالة الرئيسيه() -> عدد { المعالجه(); أرجع 0 }
""",
    },
]

ERROR_MARKERS = [
    "❌ أخطاء",
    "أخطاء في MIR/NLL",
    "خطأ ملكية",
    "خطأ دلالي",
    "Use of moved value",
    "تم نقله",
    "منقول",
    "استخدام متغير منقول",
]

def build_binary():
    binary = ROOT / "target" / "debug" / "shahin.exe"
    if not binary.exists():
        subprocess.run(["cargo", "build", "--bin", "shahin"], cwd=ROOT, check=True)
    return binary

def has_error(output: str) -> bool:
    return any(marker in output for marker in ERROR_MARKERS)

def run_case(binary: Path, case):
    path = OUT_DIR / f"{case['name']}.wtd"
    path.write_text(textwrap.dedent(case["code"]).strip() + "\n", encoding="utf-8")
    proc = subprocess.run([str(binary), str(path)], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=90)
    combined = proc.stdout + proc.stderr
    compiler_had_error = has_error(combined)
    exe_rc = None
    exe_output = ""
    if not compiler_had_error:
        exe = ROOT / "output.exe"
        if exe.exists():
            exe_proc = subprocess.run([str(exe)], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", timeout=20)
            exe_rc = exe_proc.returncode
            exe_output = exe_proc.stdout + exe_proc.stderr
    return {
        "compiler_rc": proc.returncode,
        "compiler_had_error": compiler_had_error,
        "exe_rc": exe_rc,
        "exe_output": exe_output,
        "compiler_output": combined,
        "output_file": OUT_DIR / f"{case['name']}.log",
    }

def main():
    binary = build_binary()
    results = []
    for case in CASES:
        result = run_case(binary, case)
        expected = case["expect"]
        if expected == "valid":
            ok = result["compiler_rc"] == 0 and not result["compiler_had_error"] and result["exe_rc"] == 0
            status = "PASS" if ok else "FAIL"
        else:
            ok = result["compiler_had_error"]
            status = "PASS" if ok else "FAIL_FALSE_NEGATIVE"
        if expected == "valid" and result["exe_rc"] not in (None, 0):
            status = "CRASH"
        results.append((case["name"], expected, status, result))
        log_path = OUT_DIR / f"{case['name']}.log"
        log_path.write_text(
            f"compiler_rc={result['compiler_rc']}\ncompiler_had_error={result['compiler_had_error']}\nexe_rc={result['exe_rc']}\n--- compiler stdout/stderr ---\n{result['compiler_output']}\n--- executable stdout/stderr ---\n{result['exe_output']}\n",
            encoding="utf-8",
        )

    print("name|expected|status|compiler_error|exe_rc")
    print("---|---|---|---|---")
    for name, expected, status, result in results:
        print(f"{name}|{expected}|{status}|{result['compiler_had_error']}|{result['exe_rc']}")

    failures = [r for r in results if not r[2].startswith("PASS")]
    if failures:
        print(f"\nFAILED: {len(failures)}")
        for name, expected, status, _ in failures:
            print(f"- {status}: {name}")
        return 1
    print("\nALL STRESS CASES PASSED")
    return 0

if __name__ == "__main__":
    sys.exit(main())
