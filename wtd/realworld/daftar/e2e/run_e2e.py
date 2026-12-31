# -*- coding: utf-8 -*-
"""RWQ-01 — مدقّق خارجي لتطبيق «دفتر».

يبني التطبيق على المسارين (Legacy و Arena)، يشغّل اختبارات الحزمة، ثم يقود
سيناريو المستخدم الكامل وحالات الأخطاء عبر عمليات output.exe منفصلة، ويقارن
المخرجات والملفات بين المسارين. يكتب النتائج إلى evidence/.

هذا الملف أداة تحقق خارجية بلغة Python فقط، وليس جزءًا من وظائف التطبيق.
"""
import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent
REPO = PROJECT.parents[1]

SUSPICIOUS = [
    "String Index Error",
    "خطأ في الوصول",
    "panic",
    "Panic",
    "Traceback",
    "Segmentation fault",
    "Access violation",
    "stack overflow",
]

EXIT_USAGE = 2
EXIT_MISSING = 3
EXIT_IO = 4
EXIT_CORRUPT = 5
EXIT_OVERFLOW = 6

MSG_USAGE_LINE = "الاستخدام: دفتر <المسار> <أمر> [وسائط]"
MSG_CORRUPT = "خطأ: ملف السجلات تالف\n"
MSG_READ_FAIL = "خطأ: تعذر قراءة ملف السجلات\n"
MSG_WRITE_FAIL = "خطأ: تعذر حفظ ملف السجلات\n"
MSG_ID_OVERFLOW = "خطأ: تجاوز الحد الأقصى للمعرف\n"
MSG_INCOME_OVERFLOW = "خطأ: تجاوز نطاق إجمالي الدخل\n"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def make_env(tmp: Path) -> dict:
    env = os.environ.copy()
    llvm = REPO / "clang+llvm-18.1.0-x86_64-pc-windows-msvc"
    if not (llvm / "bin").is_dir():
        alt = llvm / "clang+llvm-18.1.0-x86_64-pc-windows-msvc"
        if (alt / "bin").is_dir():
            llvm = alt
    w64 = REPO / "w64devkit"
    if os.environ.get("SHAHIN_LLVM_PREFIX"):
        llvm = Path(os.environ["SHAHIN_LLVM_PREFIX"])
    if os.environ.get("SHAHIN_W64DEVKIT"):
        w64 = Path(os.environ["SHAHIN_W64DEVKIT"])
    env["SHAHIN_LLVM_PREFIX"] = str(llvm)
    env["SHAHIN_W64DEVKIT"] = str(w64)
    stdlib = REPO / "src" / "stdlib"
    if stdlib.is_dir() and "SHAHIN_STDLIB_DIR" not in env:
        env["SHAHIN_STDLIB_DIR"] = str(stdlib)
    env["PATH"] = f"{llvm / 'bin'}{os.pathsep}{w64 / 'bin'}{os.pathsep}{env.get('PATH', '')}"
    env["TEMP"] = str(tmp)
    env["TMP"] = str(tmp)
    env["TMPDIR"] = str(tmp)
    return env


def run_proc(cmd, cwd: Path, env: dict, timeout: int = 240):
    p = subprocess.run(
        [str(c) for c in cmd],
        cwd=str(cwd),
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    return {"rc": p.returncode, "stdout": p.stdout or "", "stderr": p.stderr or ""}


def copy_project(dst: Path) -> None:
    ignore = shutil.ignore_patterns(
        "e2e", "evidence", "__pycache__", "output.exe", "output.exe.ll",
        "output.exe.obj", "output.exe_runtime.obj", "*.tmp", "rwq_t*_tmp.json",
    )
    shutil.copytree(PROJECT, dst, ignore=ignore)


def json_text(records) -> str:
    return json.dumps(records, ensure_ascii=False, separators=(",", ":"))


def rec(id_, kind, amount, desc):
    return {"المعرف": id_, "النوع": kind, "المبلغ": amount, "الوصف": desc}


def no_crash(outputs):
    bad = []
    for text in outputs:
        for marker in SUSPICIOUS:
            if marker in text:
                bad.append(marker)
    return bad


def clean_tail(text: str, count: int = 12):
    lines = [l for l in text.splitlines() if l.strip()]
    return lines[-count:]


def build_route(tag: str, shahin: Path, base: Path, env: dict, arena: bool):
    route_flag = ["--arena"] if arena else []
    out = {"route": tag, "arena": arena}

    # 1) direct translation with gate report
    build_dir = base / f"build_{tag}"
    copy_project(build_dir)
    src = build_dir / "src" / "main.sha"
    cmd = [shahin] + route_flag + [src, "--dump-gate-report"]
    res = run_proc(cmd, build_dir, env, timeout=180)
    exe = build_dir / "output.exe"
    marker = "تم تجميع الملف التنفيذي بنجاح"
    gate_lines = [
        l for l in (res["stdout"] + "\n" + res["stderr"]).splitlines()
        if any(k in l for k in ["GATE-REPORT", "verdict=", "SH-UNI-WALK"])
    ]
    out["translation"] = {
        "cmd": [str(c) for c in cmd],
        "rc": res["rc"],
        "marker_present": marker in res["stdout"],
        "exe_exists": exe.exists(),
        "exe_size": exe.stat().st_size if exe.exists() else 0,
        "ownership_gate_accept": any(
            l.strip() == "[GATE-REPORT] verdict=Accept" for l in gate_lines
        ),
        "gate_lines": gate_lines[:20],
        "auto_run_tail": clean_tail(res["stdout"], 10),
        "stderr_tail": clean_tail(res["stderr"], 8),
    }
    out["translation"]["ok"] = (
        out["translation"]["marker_present"]
        and out["translation"]["exe_exists"]
        and out["translation"]["ownership_gate_accept"]
    )

    # 2) package build probe (records the auto-run/tool behavior as observed)
    pkg_build_dir = base / f"pkg_build_{tag}"
    copy_project(pkg_build_dir)
    cmd_pb = [shahin, "--pkg", "build"] + route_flag
    res_pb = run_proc(cmd_pb, pkg_build_dir, env, timeout=180)
    pb_exe = pkg_build_dir / "output.exe"
    out["pkg_build"] = {
        "cmd": [str(c) for c in cmd_pb],
        "rc": res_pb["rc"],
        "marker_present": marker in res_pb["stdout"],
        "exe_exists": pb_exe.exists(),
        "exe_size": pb_exe.stat().st_size if pb_exe.exists() else 0,
        "stdout_tail": clean_tail(res_pb["stdout"], 10),
        "stderr_tail": clean_tail(res_pb["stderr"], 6),
    }
    out["pkg_build"]["compiled_ok"] = (
        out["pkg_build"]["marker_present"] and out["pkg_build"]["exe_exists"]
    )

    # 3) package tests
    test_dir = base / f"tests_{tag}"
    copy_project(test_dir)
    cmd_t = [shahin, "--pkg", "test"] + route_flag
    res_t = run_proc(cmd_t, test_dir, env, timeout=600)
    summary_line = None
    tests_passed = -1
    tests_failed = -1
    test_markers = []
    for line in res_t["stdout"].splitlines():
        m = re.search(r"النتيجة:\s*(\d+)\s*ناجح[،,]\s*(\d+)\s*فاشل", line)
        if m:
            summary_line = line.strip()
            tests_passed = int(m.group(1))
            tests_failed = int(m.group(2))
        if ("✅ " in line or "❌ " in line) and line.rstrip().endswith(".sha"):
            test_markers.append(line.strip())
    out["pkg_test"] = {
        "cmd": [str(c) for c in cmd_t],
        "rc": res_t["rc"],
        "summary_line": summary_line,
        "passed": tests_passed,
        "failed": tests_failed,
        "test_markers": test_markers,
        "stderr_tail": clean_tail(res_t["stderr"], 8),
        "ok": res_t["rc"] == 0 and tests_passed >= 6 and tests_failed == 0,
        "no_crash": not no_crash([res_t["stdout"], res_t["stderr"]]),
    }

    if not out["translation"]["ok"]:
        out["scenario"] = {"steps": [], "ok": False, "passed": 0, "failed": 1,
                           "failures": ["translation failed"]}
        out["errors"] = {"cases": [], "ok": False, "passed": 0, "failed": 1,
                         "failures": ["translation failed"]}
        out["encoding"] = {"steps": [], "ok": False, "passed": 0, "failed": 1,
                           "failures": ["translation failed"]}
        return out, None

    # 4) user scenario over separate processes
    data_root = base / f"data_{tag}"
    data_root.mkdir()
    scenario = run_scenario(exe, data_root, env)
    out["scenario"] = scenario

    # 5) error matrix
    err_root = base / f"errors_{tag}"
    err_root.mkdir()
    out["errors"] = run_error_matrix(exe, err_root, env)

    # 6) encoding/quoting round-trip
    enc_root = base / f"encoding_{tag}"
    enc_root.mkdir()
    out["encoding"] = run_encoding(exe, enc_root, env)

    return out, exe


def run_scenario(exe: Path, root: Path, env: dict):
    ledger = root / "دفتر الحسابات.json"
    steps = []

    def step(name, args, expected_rc, expected_stdout, records=None, expect_missing=False):
        proc = run_proc([exe] + args, root, env, timeout=60)
        failures = []
        if proc["rc"] != expected_rc:
            failures.append(f"rc={proc['rc']} expected={expected_rc}")
        if proc["stdout"] != expected_stdout:
            failures.append("stdout mismatch")
        if proc["stderr"] != "":
            failures.append(f"stderr not empty: {proc['stderr']!r}")
        crashes = no_crash([proc["stdout"], proc["stderr"]])
        if crashes:
            failures.append(f"crash markers: {crashes}")
        file_content = None
        file_exists = ledger.exists()
        if expect_missing:
            if file_exists:
                failures.append("file should not exist")
        elif records is not None:
            if not file_exists:
                failures.append("file missing")
            else:
                file_content = ledger.read_text(encoding="utf-8")
                expected_text = json_text(records)
                if file_content != expected_text:
                    failures.append("file text mismatch")
                try:
                    parsed = json.loads(file_content)
                    if parsed != records:
                        failures.append("parsed JSON mismatch")
                except Exception as e:  # noqa: BLE001
                    failures.append(f"JSON parse error: {e}")
        entry = {
            "name": name,
            "args_after_ledger": args[1:],
            "rc": proc["rc"],
            "stdout": proc["stdout"],
            "stderr": proc["stderr"],
            "file_exists": file_exists,
            "file_content": file_content,
            "failures": failures,
            "ok": not failures,
        }
        steps.append(entry)
        return entry

    L = str(ledger)
    r1 = rec(1, "دخل", 250, "راتب شهر ديسمبر")
    r2_old = rec(2, "مصروف", 40, "قهوة ☕")
    r2_new = rec(2, "مصروف", 55, "قهوة وحلوى")
    r3 = rec(3, "دخل", 10, "مكافأة")

    step("initial_view_missing", [L, "اعرض"], 0, "لا توجد سجلات\n", expect_missing=True)
    step("add_1", [L, "أضف", "دخل", "250", "راتب شهر ديسمبر"], 0,
         "تمت الإضافة: #1\n", [r1])
    step("add_2", [L, "أضف", "مصروف", "40", "قهوة ☕"], 0,
         "تمت الإضافة: #2\n", [r1, r2_old])
    step("view_after_restart", [L, "اعرض"], 0,
         "#1 | دخل | 250 | راتب شهر ديسمبر\n#2 | مصروف | 40 | قهوة ☕\n",
         [r1, r2_old])
    step("edit_2", [L, "عدّل", "2", "مصروف", "55", "قهوة وحلوى"], 0,
         "تم تعديل السجل: #2\n", [r1, r2_new])
    step("view_after_edit", [L, "اعرض"], 0,
         "#1 | دخل | 250 | راتب شهر ديسمبر\n#2 | مصروف | 55 | قهوة وحلوى\n",
         [r1, r2_new])
    step("search_hit", [L, "ابحث", "قهوة"], 0,
         "#2 | مصروف | 55 | قهوة وحلوى\n", [r1, r2_new])
    step("search_miss", [L, "ابحث", "غير_موجود"], 0,
         "لا توجد نتائج\n", [r1, r2_new])
    step("summary", [L, "مجموع"], 0,
         "عدد السجلات: 2\nإجمالي الدخل: 250\nإجمالي المصروف: 55\nالرصيد: 195\n",
         [r1, r2_new])
    step("delete_1", [L, "احذف", "1"], 0,
         "تم حذف السجل: #1\n", [r2_new])
    step("view_after_delete", [L, "اعرض"], 0,
         "#2 | مصروف | 55 | قهوة وحلوى\n", [r2_new])
    step("add_3", [L, "أضف", "دخل", "10", "مكافأة"], 0,
         "تمت الإضافة: #3\n", [r2_new, r3])
    step("delete_3", [L, "احذف", "3"], 0,
         "تم حذف السجل: #3\n", [r2_new])
    step("delete_2", [L, "احذف", "2"], 0,
         "تم حذف السجل: #2\n", [])
    step("view_empty", [L, "اعرض"], 0,
         "لا توجد سجلات\n", [])
    step("view_empty_restart", [L, "اعرض"], 0,
         "لا توجد سجلات\n", [])
    step("summary_empty", [L, "مجموع"], 0,
         "عدد السجلات: 0\nإجمالي الدخل: 0\nإجمالي المصروف: 0\nالرصيد: 0\n", [])

    passed = sum(1 for s in steps if s["ok"])
    failed = len(steps) - passed
    return {
        "steps": steps,
        "passed": passed,
        "failed": failed,
        "ok": failed == 0,
        "failures": [f"{s['name']}: {s['failures']}" for s in steps if not s["ok"]],
    }


def run_error_matrix(exe: Path, root: Path, env: dict):
    valid1 = json_text([rec(1, "دخل", 100, "سجل صالح")])
    cases = []
    gap_cases = []
    counter = [0]

    def add_case(name, setup, args_after, expected_rc, expected_stdout,
                 content=None, unchanged=False, expect_missing=False,
                 ledger_rel="دفتر.json", gap=False,
                 gap_classification="stdlib", gap_detail=None):
        counter[0] += 1
        d = root / f"{counter[0]:02d}_{name}"
        d.mkdir(parents=True)
        ledger = d / ledger_rel
        if setup == "write":
            ledger.parent.mkdir(parents=True, exist_ok=True)
            ledger.write_bytes(content if isinstance(content, bytes) else content.encode("utf-8"))
        elif setup == "valid":
            ledger.write_text(valid1, encoding="utf-8")
        elif setup == "dir":
            ledger.mkdir(parents=True)
        # missing/no_parent: nothing created
        args = [str(ledger) if a == "{L}" else a for a in args_after]
        proc = run_proc([exe] + args, d, env, timeout=60)
        crashes = no_crash([proc["stdout"], proc["stderr"]])
        after_sha = None
        if ledger.is_file():
            after_sha = sha256_file(ledger)
        if gap:
            gap_cases.append({
                "name": name,
                "setup": setup,
                "args_after_ledger": args[1:],
                "rc": proc["rc"],
                "stdout": proc["stdout"],
                "stderr": proc["stderr"],
                "file_after_sha256": after_sha,
                "file_after_content": (
                    ledger.read_text(encoding="utf-8") if ledger.is_file() else None
                ),
                "unexpected_success": proc["rc"] == 0 and not crashes,
                "accepted_malformed": (
                    gap_classification == "stdlib"
                    and proc["rc"] == 0
                    and not crashes
                ),
                "crashes": crashes,
                "blocking": True,
                "classification": gap_classification,
                "detail": gap_detail or (
                    "JSON type 2 conflates integer and double; "
                    "جيسون_احصل_عدد truncates double to integer without an is_integer accessor"
                ),
            })
            return
        failures = []
        if proc["rc"] != expected_rc:
            failures.append(f"rc={proc['rc']} expected={expected_rc}")
        if proc["stdout"] != expected_stdout:
            failures.append(f"stdout mismatch: {proc['stdout']!r}")
        if proc["stderr"] != "":
            failures.append(f"stderr not empty: {proc['stderr']!r}")
        if crashes:
            failures.append(f"crash markers: {crashes}")
        if expect_missing:
            if ledger.exists() or ledger.is_dir():
                failures.append("path should not exist")
        elif unchanged:
            if not ledger.is_file():
                failures.append("ledger file disappeared")
            else:
                after_bytes = ledger.read_bytes()
                after_sha = sha256_bytes(after_bytes)
                if after_bytes != (content.encode("utf-8") if isinstance(content, str)
                                   else content if isinstance(content, bytes)
                                   else valid1.encode("utf-8")):
                    failures.append("file changed")
        elif setup == "dir":
            if not ledger.is_dir():
                failures.append("directory path changed")
        cases.append({
            "name": name,
            "setup": setup,
            "args_after_ledger": args[1:],
            "rc": proc["rc"],
            "stdout": proc["stdout"],
            "stderr": proc["stderr"],
            "file_after_sha256": after_sha,
            "failures": failures,
            "ok": not failures,
        })

    corrupt = "{هذا ليس JSON"
    # corrupt / structural file cases (all commands on a corrupt file, then schema variants)
    for cmd_name, extra, rc_out in [
        ("view", ["اعرض"], MSG_CORRUPT),
        ("add", ["أضف", "دخل", "10", "س"], MSG_CORRUPT),
        ("edit", ["عدّل", "1", "دخل", "10", "س"], MSG_CORRUPT),
        ("delete", ["احذف", "1"], MSG_CORRUPT),
        ("search", ["ابحث", "س"], MSG_CORRUPT),
        ("sum", ["مجموع"], MSG_CORRUPT),
    ]:
        add_case(f"corrupt_{cmd_name}", "write", ["{L}"] + extra,
                 EXIT_CORRUPT, rc_out, content=corrupt, unchanged=True)
    add_case("empty_file_view", "write", ["{L}", "اعرض"],
             EXIT_CORRUPT, MSG_CORRUPT, content="", unchanged=True)
    add_case("empty_file_add", "write", ["{L}", "أضف", "دخل", "10", "س"],
             EXIT_CORRUPT, MSG_CORRUPT, content="", unchanged=True)
    add_case("root_object", "write", ["{L}", "اعرض"],
             EXIT_CORRUPT, MSG_CORRUPT, content='{"a":1}', unchanged=True)
    add_case("root_number", "write", ["{L}", "اعرض"],
             EXIT_CORRUPT, MSG_CORRUPT, content="42", unchanged=True)

    schema_bad = [
        ("missing_field", json_text([{"المعرف": 1, "النوع": "دخل", "المبلغ": 5}])),
        ("wrong_id_type", json_text([{"المعرف": "1", "النوع": "دخل", "المبلغ": 5, "الوصف": "أ"}])),
        ("wrong_amount_type", json_text([{"المعرف": 1, "النوع": "دخل", "المبلغ": "5", "الوصف": "أ"}])),
        ("wrong_kind_type", json_text([{"المعرف": 1, "النوع": 3, "المبلغ": 5, "الوصف": "أ"}])),
        ("invalid_kind_value", json_text([rec(1, "تحويل", 5, "أ")])),
        ("zero_amount", json_text([rec(1, "دخل", 0, "أ")])),
        ("negative_amount", json_text([rec(1, "دخل", -5, "أ")])),
        ("duplicate_id", json_text([rec(1, "دخل", 5, "أ"), rec(1, "مصروف", 6, "ب")])),
        ("unsorted_ids", json_text([rec(2, "دخل", 5, "أ"), rec(1, "مصروف", 6, "ب")])),
        ("non_object_item", "[1,2]"),
    ]
    for name, content in schema_bad:
        add_case(f"schema_{name}", "write", ["{L}", "اعرض"],
                 EXIT_CORRUPT, MSG_CORRUPT, content=content, unchanged=True)
    add_case("schema_float_amount", "write", ["{L}", "اعرض"],
             EXIT_CORRUPT, MSG_CORRUPT, unchanged=True,
             content='[{"المعرف":1,"النوع":"دخل","المبلغ":5.5,"الوصف":"أ"}]')
    add_case("schema_float_id", "write", ["{L}", "اعرض"],
             EXIT_CORRUPT, MSG_CORRUPT, unchanged=True,
             content='[{"المعرف":1.0,"النوع":"دخل","المبلغ":5,"الوصف":"أ"}]')
    add_case("schema_float_amount_rewrite", "write",
             ["{L}", "أضف", "دخل", "2", "جديد"],
             EXIT_CORRUPT, MSG_CORRUPT, unchanged=True,
             content='[{"المعرف":1,"النوع":"دخل","المبلغ":5.5,"الوصف":"أ"}]')
    add_case(
        "application_max_id_add",
        "write",
        ["{L}", "أضف", "دخل", "2", "نهاية"],
        EXIT_OVERFLOW,
        MSG_ID_OVERFLOW,
        unchanged=True,
        content='[{"المعرف":9223372036854775807,"النوع":"دخل","المبلغ":5,"الوصف":"أ"}]',
    )
    add_case(
        "application_max_id_add_at_limit",
        "write",
        ["{L}", "أضف", "دخل", "2", "نهاية"],
        0,
        "تمت الإضافة: #9223372036854775807\n",
        content='[{"المعرف":9223372036854775806,"النوع":"دخل","المبلغ":5,"الوصف":"أ"}]',
    )
    add_case(
        "application_sum_overflow",
        "write",
        ["{L}", "مجموع"],
        EXIT_OVERFLOW,
        MSG_INCOME_OVERFLOW,
        unchanged=True,
        content='[{"المعرف":1,"النوع":"دخل","المبلغ":9223372036854775807,"الوصف":"أ"},{"المعرف":2,"النوع":"دخل","المبلغ":1,"الوصف":"ب"}]',
    )
    add_case(
        "application_expense_sum_overflow",
        "write",
        ["{L}", "مجموع"],
        EXIT_OVERFLOW,
        "خطأ: تجاوز نطاق إجمالي المصروف\n",
        unchanged=True,
        content='[{"المعرف":1,"النوع":"مصروف","المبلغ":9223372036854775807,"الوصف":"أ"},{"المعرف":2,"النوع":"مصروف","المبلغ":1,"الوصف":"ب"}]',
    )
    add_case(
        "application_sum_at_limit",
        "write",
        ["{L}", "مجموع"],
        0,
        "عدد السجلات: 1\nإجمالي الدخل: 9223372036854775807\n"
        "إجمالي المصروف: 0\nالرصيد: 9223372036854775807\n",
        unchanged=True,
        content='[{"المعرف":1,"النوع":"دخل","المبلغ":9223372036854775807,"الوصف":"أ"}]',
    )
    add_case("schema_add_missing_field", "write", ["{L}", "أضف", "دخل", "10", "س"],
             EXIT_CORRUPT, MSG_CORRUPT,
             content=json_text([{"المعرف": 1, "النوع": "دخل", "المبلغ": 5}]),
             unchanged=True)

    # missing record / missing file
    for cmd_name, extra, expected in [
        ("edit_missing_id", ["عدّل", "9", "دخل", "5", "س"], "خطأ: السجل #9 غير موجود\n"),
        ("delete_missing_id", ["احذف", "9"], "خطأ: السجل #9 غير موجود\n"),
    ]:
        add_case(f"valid_{cmd_name}", "valid", ["{L}"] + extra,
                 EXIT_MISSING, expected, unchanged=True)
    add_case("missing_file_edit", "missing", ["{L}", "عدّل", "1", "دخل", "5", "س"],
             EXIT_MISSING, "خطأ: السجل #1 غير موجود\n", expect_missing=True)
    add_case("missing_file_delete", "missing", ["{L}", "احذف", "1"],
             EXIT_MISSING, "خطأ: السجل #1 غير موجود\n", expect_missing=True)

    # usage errors (missing file -> must not create)
    usage_line = MSG_USAGE_LINE + "\n"
    usage_cases = [
        ("no_args", [], "عدد الوسائط غير صحيح"),
        ("only_path", ["{L}"], "عدد الوسائط غير صحيح"),
        ("unknown_command", ["{L}", "طار"], "أمر غير معروف"),
        ("add_missing_arg", ["{L}", "أضف", "دخل", "10"], "عدد الوسائط غير صحيح"),
        ("add_extra_arg", ["{L}", "أضف", "دخل", "10", "س", "ز"], "عدد الوسائط غير صحيح"),
        ("view_extra_arg", ["{L}", "اعرض", "ز"], "عدد الوسائط غير صحيح"),
        ("edit_missing_arg", ["{L}", "عدّل", "1", "دخل", "5"], "عدد الوسائط غير صحيح"),
        ("delete_missing_arg", ["{L}", "احذف"], "عدد الوسائط غير صحيح"),
        ("search_missing_arg", ["{L}", "ابحث"], "عدد الوسائط غير صحيح"),
        ("bad_type_add", ["{L}", "أضف", "تحويل", "10", "س"], "نوع غير صالح"),
        ("bad_amount_zero", ["{L}", "أضف", "دخل", "0", "س"], "مبلغ غير صالح"),
        ("bad_amount_negative", ["{L}", "أضف", "دخل", "-5", "س"], "مبلغ غير صالح"),
        ("bad_amount_alpha", ["{L}", "أضف", "دخل", "12abc", "س"], "مبلغ غير صالح"),
        ("bad_amount_space", ["{L}", "أضف", "دخل", " 5", "س"], "مبلغ غير صالح"),
        ("bad_amount_arabic_digits", ["{L}", "أضف", "دخل", "١٢", "س"], "مبلغ غير صالح"),
        ("bad_amount_decimal", ["{L}", "أضف", "دخل", "12.5", "س"], "مبلغ غير صالح"),
        ("bad_amount_overflow", ["{L}", "أضف", "دخل", "9223372036854775808", "س"], "مبلغ غير صالح"),
        ("bad_amount_huge", ["{L}", "أضف", "دخل", "999999999999999999999999", "س"], "مبلغ غير صالح"),
        ("empty_desc_add", ["{L}", "أضف", "دخل", "10", ""], "وصف فارغ"),
        ("bad_id_alpha", ["{L}", "احذف", "abc"], "معرف غير صالح"),
        ("bad_id_zero", ["{L}", "احذف", "0"], "معرف غير صالح"),
        ("bad_id_negative", ["{L}", "احذف", "-1"], "معرف غير صالح"),
        ("bad_id_overflow", ["{L}", "احذف", "9223372036854775808"], "معرف غير صالح"),
        ("empty_search", ["{L}", "ابحث", ""], "نص البحث فارغ"),
    ]
    for name, args, reason in usage_cases:
        add_case(f"usage_{name}", "missing", args, EXIT_USAGE,
                 f"خطأ: {reason}\n" + usage_line, expect_missing=True)
    # usage validation on an existing valid ledger must leave it untouched
    for name, args, reason in [
        ("valid_bad_type_edit", ["{L}", "عدّل", "1", "تحويل", "10", "س"], "نوع غير صالح"),
        ("valid_empty_desc_edit", ["{L}", "عدّل", "1", "دخل", "10", ""], "وصف فارغ"),
        ("valid_bad_amount_edit", ["{L}", "عدّل", "1", "دخل", "0", "س"], "مبلغ غير صالح"),
    ]:
        add_case(f"usage_{name}", "valid", args, EXIT_USAGE,
                 f"خطأ: {reason}\n" + usage_line, unchanged=True)

    # I/O errors
    add_case("unwritable_parent", "missing", ["{L}", "أضف", "دخل", "10", "س"],
             EXIT_IO, MSG_WRITE_FAIL, expect_missing=True,
             ledger_rel="مجلد_غير_موجود/دفتر.json")
    add_case("path_is_dir_view", "dir", ["{L}", "اعرض"],
             EXIT_IO, MSG_READ_FAIL)
    add_case("path_is_dir_add", "dir", ["{L}", "أضف", "دخل", "10", "س"],
             EXIT_IO, MSG_READ_FAIL)

    passed = sum(1 for c in cases if c["ok"])
    failed = len(cases) - passed
    return {
        "cases": cases,
        "passed": passed,
        "failed": failed,
        "ok": failed == 0,
        "failures": [f"{c['name']}: {c['failures']}" for c in cases if not c["ok"]],
        "documented_gaps": gap_cases,
    }


def run_encoding(exe: Path, root: Path, env: dict):
    ledger_dir = root / "بيانات عربية"
    ledger_dir.mkdir()
    ledger = ledger_dir / "دفتر الحسابات.json"
    steps = []

    def do(name, args, expected_rc, expected_stdout, records=None):
        proc = run_proc([exe] + args, root, env, timeout=60)
        failures = []
        if proc["rc"] != expected_rc:
            failures.append(f"rc={proc['rc']} expected={expected_rc}")
        if proc["stdout"] != expected_stdout:
            failures.append(f"stdout mismatch: {proc['stdout']!r}")
        if proc["stderr"] != "":
            failures.append(f"stderr not empty: {proc['stderr']!r}")
        crashes = no_crash([proc["stdout"], proc["stderr"]])
        if crashes:
            failures.append(f"crash markers: {crashes}")
        content = None
        if records is not None:
            if not ledger.is_file():
                failures.append("ledger missing")
            else:
                content = ledger.read_text(encoding="utf-8")
                try:
                    parsed = json.loads(content)
                    if parsed != records:
                        failures.append("parsed JSON mismatch")
                except Exception as e:  # noqa: BLE001
                    failures.append(f"JSON parse error: {e}")
        steps.append({
            "name": name,
            "args_after_path": args[1:],
            "rc": proc["rc"],
            "stdout": proc["stdout"],
            "stderr": proc["stderr"],
            "file_content": content,
            "failures": failures,
            "ok": not failures,
        })

    L = str(ledger)
    desc1 = 'فاتورة "ديسمبر" \\ مهم ☕'
    desc2 = 'قهوة ☕ "خاصة" \\ مسار'
    r1 = rec(1, "دخل", 123, desc1)
    r1e = rec(1, "مصروف", 45, desc2)

    do("add_special_chars", [L, "أضف", "دخل", "123", desc1], 0,
       "تمت الإضافة: #1\n", [r1])
    do("view_special_chars", [L, "اعرض"], 0,
       f"#1 | دخل | 123 | {desc1}\n", [r1])
    do("search_arabic", [L, "ابحث", "ديسمبر"], 0,
       f"#1 | دخل | 123 | {desc1}\n", [r1])
    do("edit_special_chars", [L, "عدّل", "1", "مصروف", "45", desc2], 0,
       "تم تعديل السجل: #1\n", [r1e])
    do("view_after_edit", [L, "اعرض"], 0,
       f"#1 | مصروف | 45 | {desc2}\n", [r1e])
    do("search_after_edit", [L, "ابحث", "خاصة"], 0,
       f"#1 | مصروف | 45 | {desc2}\n", [r1e])
    do("search_emoji", [L, "ابحث", "☕"], 0,
       f"#1 | مصروف | 45 | {desc2}\n", [r1e])

    passed = sum(1 for s in steps if s["ok"])
    failed = len(steps) - passed
    return {
        "steps": steps,
        "passed": passed,
        "failed": failed,
        "ok": failed == 0,
        "failures": [f"{s['name']}: {s['failures']}" for s in steps if not s["ok"]],
    }


def parity(a, b, key_fields):
    left = {item["name"]: item for item in a}
    right = {item["name"]: item for item in b}
    diffs = []
    names = sorted(set(left) | set(right))
    for name in names:
        if name not in left or name not in right:
            diffs.append(f"{name}: missing on one route")
            continue
        for field in key_fields:
            if left[name].get(field) != right[name].get(field):
                diffs.append(f"{name}.{field}: legacy={left[name].get(field)!r} arena={right[name].get(field)!r}")
    return {"equal": not diffs, "diffs": diffs, "count": len(names)}


def main():
    ap = argparse.ArgumentParser(description="RWQ-01 daftar external E2E verifier")
    ap.add_argument("--shahin", default=os.environ.get("SHAHIN_BIN",
                    str(REPO / "target" / "release" / "shahin.exe")))
    ap.add_argument("--out", default=str(PROJECT / "evidence"))
    ap.add_argument("--keep-work", action="store_true")
    args = ap.parse_args()

    shahin = Path(args.shahin).resolve()
    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    if not shahin.is_file():
        print(f"shahin binary not found: {shahin}")
        return 2

    work_root = Path(tempfile.mkdtemp(prefix="rwq_daftar_e2e_"))
    tmp = work_root / "_tmp"
    tmp.mkdir()
    env = make_env(tmp)
    started = datetime.datetime.now().astimezone()
    try:
        routes = {}
        for tag, arena in [("legacy", False), ("arena", True)]:
            res, _exe = build_route(tag, shahin, work_root, env, arena)
            routes[tag] = res
            print(f"[{tag}] translation={res['translation']['ok']} "
                  f"pkg_build_rc={res['pkg_build']['rc']} "
                  f"pkg_build_compiled={res['pkg_build']['compiled_ok']} "
                  f"tests={res['pkg_test']['passed']}/{res['pkg_test']['failed']} "
                  f"scenario={res['scenario']['passed']}/{res['scenario']['failed']} "
                  f"errors={res['errors']['passed']}/{res['errors']['failed']} "
                  f"encoding={res['encoding']['passed']}/{res['encoding']['failed']}")
    finally:
        if args.keep_work:
            print(f"kept work dir: {work_root}")
        else:
            shutil.rmtree(work_root, ignore_errors=True)

    legacy = routes["legacy"]
    arena = routes["arena"]
    parity_scenario = parity(legacy["scenario"]["steps"], arena["scenario"]["steps"],
                             ["rc", "stdout", "stderr", "file_content"])
    parity_errors = parity(legacy["errors"]["cases"], arena["errors"]["cases"],
                           ["rc", "stdout", "stderr", "file_after_sha256"])
    parity_encoding = parity(legacy["encoding"]["steps"], arena["encoding"]["steps"],
                             ["rc", "stdout", "stderr", "file_content"])
    parity_gaps = parity(
        legacy["errors"].get("documented_gaps", []),
        arena["errors"].get("documented_gaps", []),
        [
            "rc", "stdout", "stderr", "file_after_sha256", "file_after_content",
            "unexpected_success", "accepted_malformed", "classification", "detail",
        ],
    )
    parity_all = (
        parity_scenario["equal"]
        and parity_errors["equal"]
        and parity_encoding["equal"]
        and parity_gaps["equal"]
    )

    mechanical_checks_ok = (
        legacy["translation"]["ok"] and arena["translation"]["ok"]
        and legacy["pkg_build"]["compiled_ok"] and arena["pkg_build"]["compiled_ok"]
        and legacy["pkg_test"]["ok"] and arena["pkg_test"]["ok"]
        and legacy["scenario"]["ok"] and arena["scenario"]["ok"]
        and legacy["errors"]["ok"] and arena["errors"]["ok"]
        and legacy["encoding"]["ok"] and arena["encoding"]["ok"]
        and parity_all
    )
    blocking_gaps = sorted({
        gap["name"]
        for route in [legacy, arena]
        for gap in route["errors"].get("documented_gaps", [])
        if gap["blocking"]
    })
    top_ok = mechanical_checks_ok and not blocking_gaps
    qualification_status = (
        "failure" if not mechanical_checks_ok
        else "success_with_gaps" if blocking_gaps
        else "success"
    )

    manifest = {
        "contract": {
            "path": "docs/compiler/RWQ-PREREG-01.md",
            "sha256": sha256_file(REPO / "docs" / "compiler" / "RWQ-PREREG-01.md")
            if (REPO / "docs" / "compiler" / "RWQ-PREREG-01.md").is_file() else None,
        },
        "compiler": {"path": str(shahin), "sha256": sha256_file(shahin),
                     "size": shahin.stat().st_size},
        "app_files": {
            str(p.relative_to(PROJECT)).replace("\\", "/"): sha256_file(p)
            for p in sorted(PROJECT.rglob("*"))
            if p.is_file() and not any(part in ("evidence", "__pycache__")
                                       for part in p.parts)
            and p.suffix in (".sha", ".toml", ".py")
        },
        "started_local": started.isoformat(timespec="seconds"),
        "unhandled_crash_markers": SUSPICIOUS,
    }

    report = {
        "rwq": "RWQ-01",
        "app": "دفتر",
        "contract": manifest["contract"],
        "manifest": manifest,
        "top_level_ok": top_ok,
        "mechanical_checks_ok": mechanical_checks_ok,
        "qualification_status": qualification_status,
        "blocking_gaps": blocking_gaps,
        "routes": routes,
        "parity": {
            "scenario": parity_scenario,
            "errors": parity_errors,
            "encoding": parity_encoding,
            "documented_gaps": parity_gaps,
            "all_equal": parity_all,
        },
        "notes": [
            "direct translation rc is nonzero because the compiler auto-runs output.exe with no arguments; our CLI correctly returns 2 (usage error), and the compiler maps that to rc 1.",
            "pkg_build also compiles but returns nonzero for the same auto-run reason; translation success is judged by the success marker and output.exe presence, then output.exe is driven directly.",
            "error messages are printed to stdout because a public portable stderr API was not available in the measured stdlib.",
        ],
    }

    report_path = out_dir / "e2e_report.json"
    report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    # concise human-readable summary
    lines = []
    lines.append("# RWQ-01 — ملخص المدقّق الخارجي لتطبيق «دفتر»\n")
    lines.append(f"- الوقت المحلي: {started.isoformat(timespec='seconds')}")
    lines.append(f"- المترجم: `{shahin}`")
    lines.append(f"- بصمة المترجم SHA-256: `{manifest['compiler']['sha256']}`")
    lines.append(f"- عقد التسجيل المسبق SHA-256: `{manifest['contract']['sha256']}`")
    verdict_text = {
        "failure": "فشل",
        "success_with_gaps": "نجاح مع فجوات — غير مؤهل لبيتا",
        "success": "نجاح",
    }[qualification_status]
    lines.append(f"- **الحكم: {verdict_text}**")
    lines.append(
        f"- الفحوص التشغيلية: {'اجتازت' if mechanical_checks_ok else 'فشلت'}"
    )
    if blocking_gaps:
        lines.append(f"- الفجوات الحاجبة: {', '.join(blocking_gaps)}")
    lines.append("")
    lines.append("## البناء والاختبارات\n")
    lines.append("| المسار | ترجمة | علامة النجاح | output.exe | `--pkg build` rc | `--pkg build` ترجم | اختبارات ناجحة/فاشلة | `--pkg test` rc |")
    lines.append("|---|---|---|---|---|---|---|---|")
    for tag in ["legacy", "arena"]:
        r = routes[tag]
        lines.append(
            f"| {tag} | {r['translation']['ok']} | {r['translation']['marker_present']} | "
            f"{r['translation']['exe_exists']} | {r['pkg_build']['rc']} | "
            f"{r['pkg_build']['compiled_ok']} | {r['pkg_test']['passed']}/{r['pkg_test']['failed']} | "
            f"{r['pkg_test']['rc']} |"
        )
    lines.append("\n## السيناريوهات\n")
    lines.append("| المسار | سيناريو المستخدم | مصفوفة الأخطاء | الترميز والاقتباس |")
    lines.append("|---|---|---|---|")
    for tag in ["legacy", "arena"]:
        r = routes[tag]
        lines.append(
            f"| {tag} | {r['scenario']['passed']}/{r['scenario']['passed'] + r['scenario']['failed']} | "
            f"{r['errors']['passed']}/{r['errors']['passed'] + r['errors']['failed']} | "
            f"{r['encoding']['passed']}/{r['encoding']['passed'] + r['encoding']['failed']} |"
        )
    lines.append("\n## تطابق المسارين\n")
    lines.append(f"- السيناريو: {'متطابق' if parity_scenario['equal'] else 'مختلف'} ({parity_scenario['count']} خطوة)")
    lines.append(f"- الأخطاء: {'متطابق' if parity_errors['equal'] else 'مختلف'} ({parity_errors['count']} حالة)")
    lines.append(f"- الترميز: {'متطابق' if parity_encoding['equal'] else 'مختلف'} ({parity_encoding['count']} خطوة)")
    lines.append(f"- الفجوات الموثقة: {'متطابقة' if parity_gaps['equal'] else 'مختلفة'} ({parity_gaps['count']} حالة)")
    diffs = parity_scenario["diffs"] + parity_errors["diffs"] + parity_encoding["diffs"]
    if diffs:
        lines.append("\n### فروقات\n")
        for diff in diffs[:40]:
            lines.append(f"- {diff}")
    fails = []
    for tag in ["legacy", "arena"]:
        r = routes[tag]
        for section in ["scenario", "errors", "encoding"]:
            if not r[section]["ok"]:
                for f in r[section]["failures"][:20]:
                    fails.append(f"[{tag}/{section}] {f}")
    if fails:
        lines.append("\n### إخفاقات\n")
        for f in fails[:80]:
            lines.append(f"- {f}")
    if blocking_gaps:
        lines.append("\n### فجوات موثقة حاجبة للتأهيل (مصنفة بين مكتبة وتطبيق)\n")
        for tag in ["legacy", "arena"]:
            for g in routes[tag]["errors"].get("documented_gaps", []):
                lines.append(
                    f"- [{tag}] `{g['name']}`: rc={g['rc']} stdout={g['stdout']!r} "
                    f"(التصنيف: {g['classification']}; {g['detail']})"
                )
    else:
        lines.append("\nلا توجد فجوات موثقة حاجبة للتأهيل في هذا التشغيل.\n")
    lines.append("\nالتفاصيل الكاملة في `evidence/e2e_report.json`.\n")
    (out_dir / "e2e_summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")

    print(f"TOP_LEVEL_OK={top_ok}")
    print(f"report={report_path}")
    return 0 if top_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
