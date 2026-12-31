//! B26 — the remaining obstacles: #22, #30 and #53-T7.
//!
//! This target is the only code B26 adds (see `PREREGISTRATION_B26.md`). It
//! does not touch the compiler: it pins what the frozen B25B pair already
//! measures and restores the independent `llc` witness the #53 fix removed.
//!
//! * **#22** (`array[i].field = …`): the historical Arena divergence
//!   (`1,7,2` vs `42,7,2`) is not reproducible; both routes print `42/7/2`
//!   and Accept. The nested path `m[0].location.city` stays fail-closed on
//!   Arena (`AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED`).
//! * **#30** (consumption diagnostic surface): B26 pinned the historical
//!   divergence — Legacy `OGA-UAM-USE` (gate diagnostic) and Arena
//!   `E-USE-AFTER-MOVE` (shared ownership model). Slice #30 unified the
//!   shared consumption code to `E30003` while the gate-layer `OGA-UAM-USE`
//!   stays a separate fixed namespace (see
//!   AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md). C03 now pins the
//!   post-#30 surface: the Legacy gate-only route keeps `[OGA-UAM-USE]` and
//!   never prints `[E30003]`, while Arena prints `[E30003]`.
//! * **#53-T7** (independent `llc` witness): the mixed-width `or` defect lost
//!   its live witness when it was fixed. This target adds a static IR type
//!   checker over the *produced* `.ll` plus an independent `llc` run on the
//!   emitted modules and on a deliberately malformed module carrying the
//!   exact #53 signature.
//!
//! **Declared limit of the static checker:** it checks scalar and scalar
//! pointer types (`iN`, `float`, `double`, `ptr`, `iN*`) only. Composite,
//! aggregate, named (`%T`) and vector types, unknown opcodes, and any value
//! whose type cannot be inferred from the module are skipped — a skipped
//! instruction is *not* a claim of safety. The checker is an immunity
//! witness for the known #53 class, not a general LLVM verifier.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const INDEXED_SCALAR: &str = r#"هيكل حساب { رصيد: عدد, علامة: عدد }
دالة رئيسية() -> عدد {
    متغير حسابات = [حساب { رصيد: 7, علامة: 7 }, حساب { رصيد: 2, علامة: 3 }];
    حسابات[0].رصيد = 42;
    اطبع_عدد(حسابات[0].رصيد);
    اطبع_عدد(حسابات[0].علامة);
    اطبع_عدد(حسابات[1].رصيد);
    ارجع 0
}
"#;

const NESTED_INDEXED: &str = r#"هيكل موقع { مدينة: نص }
هيكل شخص { اسم: نص, موقع: موقع }
دالة رئيسية() -> عدد {
    متغير م = [شخص { اسم: "أ", موقع: موقع { مدينة: "س" } }];
    م[0].موقع.مدينة = "ق";
    اطبع(م[0].موقع.مدينة);
    اطبع(م[0].اسم);
    ارجع 0
}
"#;

const CONDITIONAL_MOVE: &str = r#"دالة probe(ب: عدد) -> عدد {
    متغير اصل = "payload"
    اذا (ب > 0) {
        متغير منقول = اصل
        اطبع(منقول)
    }
    اطبع(اصل)
    ارجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    ارجع 0
}
"#;

const BOOLEAN_CHAIN: &str = r#"دالة فحص(ح: عدد) -> منطقي {
    ارجع ح == 32 أو ح == 9 أو ح == 10 أو ح == 13
}
دالة رئيسية() -> عدد {
    اذا (فحص(13)) {
        اطبع_عدد(1)
    }
    ارجع 0
}
"#;

const LOOPS_AND_CALLS: &str = r#"دالة جمع(أ: عدد, ب: عدد) -> عدد {
    ارجع أ + ب
}
دالة رئيسية() -> عدد {
    متغير مجموع = 0
    متغير ع = 0
    طالما (ع < 5) {
        مجموع = جمع(مجموع, ع)
        ع = ع + 1
    }
    اذا (مجموع == 10) {
        اطبع_عدد(مجموع)
    }
    ارجع 0
}
"#;

struct Compiled {
    dir: tempfile::TempDir,
    code: i32,
    text: String,
    ir: String,
}

impl Compiled {
    fn artifact(&self) -> PathBuf {
        self.dir.path().join("output.exe")
    }

    fn ir_path(&self) -> PathBuf {
        self.dir.path().join("output.exe.ll")
    }
}

fn compile(source: &str, name: &str, arena: bool) -> Compiled {
    let dir = tempfile::tempdir().expect("B26 workspace");
    let path = dir.path().join(name);
    fs::write(&path, source).expect("write B26 source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        command.arg("--arena");
    }
    let output = command.output().expect("run Shahin");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let text = format!("{stdout}\n{stderr}");
    let ir = fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_default();
    Compiled {
        dir,
        code: output.status.code().unwrap_or(-99),
        text,
        ir,
    }
}

fn route(arena: bool) -> &'static str {
    if arena {
        "arena"
    } else {
        "legacy"
    }
}

fn printed_numbers(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| line == &"42" || line == &"7" || line == &"2" || line == &"1")
        .map(str::to_string)
        .collect()
}

// ---------------------------------------------------------------------------
// Static IR type checker (the #53-T7 immunity witness).
// ---------------------------------------------------------------------------

fn toks(line: &str) -> Vec<&str> {
    line.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect()
}

const BINOPS: &[&str] = &[
    "add", "sub", "mul", "sdiv", "udiv", "srem", "urem", "shl", "lshr", "ashr", "and", "or", "xor",
    "fadd", "fsub", "fmul", "fdiv", "frem",
];

const CASTS: &[&str] = &[
    "zext",
    "trunc",
    "sext",
    "bitcast",
    "ptrtoint",
    "inttoptr",
    "fptrunc",
    "fpext",
    "fptosi",
    "fptoui",
    "sitofp",
    "uitofp",
    "addrspacecast",
];

/// A scalar or scalar-pointer LLVM type (`i1`, `i64`, `i8*`, `float`, `ptr`).
fn scalar_type(t: &str) -> Option<&str> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let base = t.trim_end_matches('*');
    let int = base.len() > 1
        && base.as_bytes()[0] == b'i'
        && base[1..].bytes().all(|b| b.is_ascii_digit());
    if int || matches!(base, "half" | "float" | "double" | "ptr" | "void") {
        Some(t)
    } else {
        None
    }
}

#[derive(Clone)]
struct Signature {
    ret: Option<String>,
    params: Vec<Option<String>>,
    /// The `%name` of each parameter, when the IR names it.
    param_names: Vec<Option<String>>,
}

fn parse_signature(line: &str) -> Option<(String, Signature)> {
    let rest = line
        .strip_prefix("define ")
        .or_else(|| line.strip_prefix("declare "))?;
    let at = rest.find('@')?;
    let open = rest[at..].find('(')? + at;
    let close = rest.rfind(')')?;
    if close < open {
        return None;
    }
    let name = rest[at + 1..open].trim().to_string();
    let head: Vec<&str> = rest[..at].split_whitespace().collect();
    let ret = head.last().and_then(|t| scalar_type(t)).map(str::to_string);
    let mut params = Vec::new();
    let mut param_names = Vec::new();
    for param in rest[open + 1..close].split(',') {
        let t = toks(param);
        if t.is_empty() || t[0] == "..." {
            continue;
        }
        params.push(scalar_type(t[0]).map(str::to_string));
        param_names.push(
            t.get(1)
                .filter(|name| name.starts_with('%'))
                .map(|name| name.to_string()),
        );
    }
    Some((
        name,
        Signature {
            ret,
            params,
            param_names,
        },
    ))
}

struct CallInfo {
    ret: Option<String>,
    name: String,
    args: Vec<(Option<String>, String)>,
}

fn parse_call(rest: &str) -> Option<CallInfo> {
    let at = rest.find('@')?;
    let head: Vec<&str> = rest[..at].split_whitespace().collect();
    let ret = head.last().and_then(|t| scalar_type(t)).map(str::to_string);
    let open = rest[at..].find('(')? + at;
    let close = rest.rfind(')')?;
    if close < open {
        return None;
    }
    let name = rest[at + 1..open].trim().to_string();
    let mut args = Vec::new();
    for arg in rest[open + 1..close].split(',') {
        let t = toks(arg);
        if t.is_empty() || t[0] == "..." {
            continue;
        }
        let ty = scalar_type(t[0]).map(str::to_string);
        let value = t.get(1).map(|s| s.to_string()).unwrap_or_default();
        args.push((ty, value));
    }
    Some(CallInfo { ret, name, args })
}

struct Checker {
    locals: HashMap<String, String>,
    sigs: HashMap<String, Signature>,
    cur_ret: Option<String>,
    findings: Vec<String>,
}

impl Checker {
    fn new() -> Self {
        Self {
            locals: HashMap::new(),
            sigs: HashMap::new(),
            cur_ret: None,
            findings: Vec::new(),
        }
    }

    fn report(&mut self, kind: &str, line: &str) {
        self.findings.push(format!("{kind}: {line}"));
    }

    /// Checks one operand against `expected`. Untyped integer constants take
    /// the context type; `true`/`false` are `i1`; `null` is any pointer; an
    /// unknown local (produced by a skipped composite instruction) is not
    /// checked and therefore not claimed safe.
    fn check_operand(&mut self, operand: &str, expected: &str, kind: &str, line: &str) {
        let actual = if operand.starts_with('%') {
            match self.locals.get(operand) {
                Some(ty) => ty.clone(),
                None => return,
            }
        } else if operand == "true" || operand == "false" {
            "i1".to_string()
        } else if operand == "null" {
            if expected.ends_with('*') || expected == "ptr" {
                return;
            }
            "null".to_string()
        } else if operand.trim_start_matches('-').parse::<i64>().is_ok() {
            return;
        } else {
            return;
        };
        if actual != expected {
            self.report(kind, line);
        }
    }

    fn check_call(&mut self, info: &CallInfo, line: &str) {
        if let Some(sig) = self.sigs.get(&info.name).cloned() {
            if sig.params.len() == info.args.len() && sig.params.iter().all(Option::is_some) {
                for (index, (arg_ty, _)) in info.args.iter().enumerate() {
                    if let Some(arg_ty) = arg_ty {
                        if let Some(Some(param_ty)) = sig.params.get(index) {
                            if arg_ty != param_ty {
                                self.report("call argument type mismatch", line);
                            }
                        }
                    }
                }
            }
        }
        for (arg_ty, value) in &info.args {
            if let Some(arg_ty) = arg_ty {
                self.check_operand(value, arg_ty, "call argument type mismatch", line);
            }
        }
    }

    fn run(mut self, ir: &str) -> Vec<String> {
        for raw in ir.lines() {
            let line = raw.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('}') {
                self.cur_ret = None;
                continue;
            }
            if line.starts_with("define ") || line.starts_with("declare ") {
                if let Some((name, sig)) = parse_signature(line) {
                    if line.starts_with("define ") {
                        // Names are function-scoped: entering a definition drops
                        // the previous body's locals and registers its typed
                        // parameters, so two functions reusing `%h` for
                        // different types cannot produce a false finding.
                        self.cur_ret = sig.ret.clone();
                        self.locals.clear();
                        for (param_name, param_ty) in sig.param_names.iter().zip(sig.params.iter())
                        {
                            if let (Some(param_name), Some(param_ty)) = (param_name, param_ty) {
                                self.locals.insert(param_name.clone(), param_ty.clone());
                            }
                        }
                    }
                    self.sigs.insert(name, sig);
                }
                continue;
            }
            if line.starts_with('%') && line.contains(" = type ") {
                continue;
            }
            if line.starts_with('@')
                || line.starts_with("source_filename")
                || line.starts_with("target ")
                || line.starts_with("attributes ")
                || line.starts_with('!')
                || line.ends_with(':')
            {
                continue;
            }

            if let Some(eq) = line.find(" = ") {
                let lhs = line[..eq].trim().to_string();
                if !lhs.starts_with('%') {
                    continue;
                }
                let rest = line[eq + 3..].trim();
                let t = toks(rest);
                let mut at = 0;
                while at < t.len() && matches!(t[at], "tail" | "musttail" | "notail") {
                    at += 1;
                }
                let op = match t.get(at) {
                    Some(op) => *op,
                    None => continue,
                };

                if op == "icmp" || op == "fcmp" {
                    if let Some(ty) = t.get(at + 2).and_then(|s| scalar_type(s)) {
                        let ty = ty.to_string();
                        if let (Some(a), Some(b)) = (t.get(at + 3), t.get(at + 4)) {
                            self.check_operand(a, &ty, "compare operand type mismatch", line);
                            self.check_operand(b, &ty, "compare operand type mismatch", line);
                        }
                        self.locals.insert(lhs, "i1".to_string());
                    }
                    continue;
                }
                if BINOPS.contains(&op) {
                    let mut ty_at = at + 1;
                    while ty_at < t.len()
                        && matches!(t[ty_at], "nuw" | "nsw" | "exact" | "fast" | "nneg")
                    {
                        ty_at += 1;
                    }
                    if let Some(ty) = t.get(ty_at).and_then(|s| scalar_type(s)) {
                        let ty = ty.to_string();
                        if let (Some(a), Some(b)) = (t.get(ty_at + 1), t.get(ty_at + 2)) {
                            self.check_operand(a, &ty, "binop operand type mismatch", line);
                            self.check_operand(b, &ty, "binop operand type mismatch", line);
                        }
                        self.locals.insert(lhs, ty);
                    }
                    continue;
                }
                if op == "load" {
                    let mut ty_at = at + 1;
                    while ty_at < t.len() && matches!(t[ty_at], "volatile" | "atomic") {
                        ty_at += 1;
                    }
                    if let Some(ty) = t.get(ty_at).and_then(|s| scalar_type(s)) {
                        let ty = ty.to_string();
                        if let Some(ptr_ty) = t.get(ty_at + 1) {
                            let expected_ptr = format!("{ty}*");
                            if scalar_type(ptr_ty).is_some() && *ptr_ty != expected_ptr {
                                self.report("load pointer type mismatch", line);
                            }
                            if let Some(pointer) = t.get(ty_at + 2) {
                                self.check_operand(
                                    pointer,
                                    ptr_ty,
                                    "load pointer type mismatch",
                                    line,
                                );
                            }
                        }
                        self.locals.insert(lhs, ty);
                    }
                    continue;
                }
                if op == "alloca" {
                    if let Some(ty) = t.get(at + 1).and_then(|s| scalar_type(s)) {
                        self.locals.insert(lhs, format!("{ty}*"));
                    }
                    continue;
                }
                if CASTS.contains(&op) {
                    if let (Some(src), Some(value)) =
                        (t.get(at + 1).and_then(|s| scalar_type(s)), t.get(at + 2))
                    {
                        let src = src.to_string();
                        self.check_operand(value, &src, "cast source type mismatch", line);
                        if let Some(dst) = t.get(at + 4).and_then(|s| scalar_type(s)) {
                            self.locals.insert(lhs, dst.to_string());
                        }
                    }
                    continue;
                }
                if op == "select" {
                    if let Some(cond_ty) = t.get(at + 1).and_then(|s| scalar_type(s)) {
                        if cond_ty != "i1" {
                            self.report("select condition type mismatch", line);
                        }
                        if let Some(cond) = t.get(at + 2) {
                            self.check_operand(cond, "i1", "select condition type mismatch", line);
                        }
                    }
                    if let (Some(ty), Some(value)) =
                        (t.get(at + 3).and_then(|s| scalar_type(s)), t.get(at + 4))
                    {
                        let ty = ty.to_string();
                        self.check_operand(value, &ty, "select arm type mismatch", line);
                        self.locals.insert(lhs, ty);
                    }
                    continue;
                }
                if op == "call" {
                    if let Some(info) = parse_call(rest) {
                        let ret = info.ret.clone();
                        self.check_call(&info, line);
                        if let Some(ret) = ret {
                            self.locals.insert(lhs, ret);
                        }
                    }
                    continue;
                }
                continue;
            }

            let t = toks(line);
            match t.first().copied() {
                Some("store") => {
                    if let Some(ty) = t.get(1).and_then(|s| scalar_type(s)) {
                        let ty = ty.to_string();
                        if let Some(value) = t.get(2) {
                            self.check_operand(value, &ty, "store value type mismatch", line);
                        }
                        if let Some(ptr_ty) = t.get(3) {
                            if *ptr_ty != format!("{ty}*") {
                                self.report("store pointee type mismatch", line);
                            }
                            if let Some(pointer) = t.get(4) {
                                self.check_operand(
                                    pointer,
                                    ptr_ty,
                                    "store pointer type mismatch",
                                    line,
                                );
                            }
                        }
                    }
                }
                Some("ret") => {
                    if let Some(cur) = self.cur_ret.clone() {
                        match t.get(1).copied() {
                            Some("void") => {
                                if cur != "void" {
                                    self.report("return type mismatch", line);
                                }
                            }
                            Some(ty) => {
                                if let Some(ty) = scalar_type(ty) {
                                    if ty != cur {
                                        self.report("return type mismatch", line);
                                    }
                                    if let Some(value) = t.get(2) {
                                        self.check_operand(
                                            value,
                                            ty,
                                            "return value type mismatch",
                                            line,
                                        );
                                    }
                                }
                            }
                            None => {}
                        }
                    }
                }
                Some("br") => {
                    if let Some(ty) = t.get(1) {
                        if *ty != "label" {
                            if *ty != "i1" {
                                self.report("branch condition type mismatch", line);
                            }
                            if let Some(cond) = t.get(2) {
                                self.check_operand(
                                    cond,
                                    "i1",
                                    "branch condition type mismatch",
                                    line,
                                );
                            }
                        }
                    }
                }
                Some("switch") => {
                    if let (Some(ty), Some(cond)) = (t.get(1), t.get(2)) {
                        if let Some(ty) = scalar_type(ty) {
                            let ty = ty.to_string();
                            self.check_operand(cond, &ty, "switch condition type mismatch", line);
                        }
                    }
                }
                Some("call") => {
                    if let Some(info) = parse_call(line) {
                        self.check_call(&info, line);
                    }
                }
                _ => {}
            }
        }
        self.findings
    }
}

fn ir_type_findings(ir: &str) -> Vec<String> {
    Checker::new().run(ir)
}

// ---------------------------------------------------------------------------
// Independent llc harness (the #53-T7 class witness).
// ---------------------------------------------------------------------------

fn llc_path() -> PathBuf {
    // The bundled tarball may be extracted either with or without an extra
    // nesting level. Resolve the layout that actually exists and honour
    // SHAHIN_LLVM_PREFIX (the same variable `setup_env.ps1` exports), instead
    // of hard-coding one nesting that made both cells die with
    // `run llc: Os { code: 3 }`.
    const DIR: &str = "clang+llvm-18.1.0-x86_64-pc-windows-msvc";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(prefix) = std::env::var_os("SHAHIN_LLVM_PREFIX") {
        candidates.push(PathBuf::from(prefix));
    }
    candidates.push(root.join(DIR));
    candidates.push(root.join(DIR).join(DIR));
    for base in candidates {
        #[cfg(target_os = "windows")]
        let name = "llc.exe";
        #[cfg(not(target_os = "windows"))]
        let name = "llc";
        let llc = base.join("bin").join(name);
        if llc.is_file() {
            return llc;
        }
    }
    // Fall back to a system llc on PATH (Linux/POSIX).
    #[cfg(not(target_os = "windows"))]
    {
        let llc = PathBuf::from("llc");
        if std::process::Command::new(&llc).arg("--version").output().is_ok() {
            return llc;
        }
    }
    panic!(
        "llc.exe not found: set SHAHIN_LLVM_PREFIX or extract the bundled LLVM (looked in {}/bin and {}/{}/bin)",
        DIR, DIR, DIR
    )
}

fn run_llc(ir: &Path, tag: &str) -> Output {
    let object = ir.parent().unwrap().join(format!("{tag}.obj"));
    Command::new(llc_path())
        .arg("-filetype=obj")
        .arg(ir)
        .arg("-o")
        .arg(&object)
        .env("TEMP", ir.parent().unwrap())
        .env("TMP", ir.parent().unwrap())
        .env("TMPDIR", ir.parent().unwrap())
        .output()
        .expect("run llc")
}

fn classify_llc(output: &Output) -> &'static str {
    if output.status.success() {
        "CLEAN-RUN"
    } else {
        "CODEGEN-LLC"
    }
}

const MALFORMED_MIXED_WIDTH: &str = "define i64 @bad(i64 %h) {\n\
entry:\n\
  %c = icmp eq i64 %h, 32\n\
  %b = or i64 %h, %c\n\
  ret i64 %b\n\
}\n";

fn assert_finding(ir: &str, marker: &str) {
    let findings = ir_type_findings(ir);
    assert!(
        findings.iter().any(|f| f.starts_with(marker)),
        "expected `{marker}` in {findings:?} for:\n{ir}"
    );
}

// ---------------------------------------------------------------------------
// #22 — the indexed scalar field store is identical on both routes.
// ---------------------------------------------------------------------------

#[test]
fn c01_indexed_scalar_field_store_is_identical_on_both_routes() {
    for arena in [false, true] {
        let compiled = compile(INDEXED_SCALAR, "c01_indexed.sha", arena);
        assert_eq!(
            compiled.code,
            0,
            "c01 {} must compile: {}",
            route(arena),
            compiled.text
        );
        assert!(
            compiled.text.contains("[GATE-REPORT] verdict=Accept"),
            "c01 {} must be Accept: {}",
            route(arena),
            compiled.text
        );
        assert_eq!(
            printed_numbers(&compiled.text),
            ["42", "7", "2"],
            "c01 {}: the #22 witness must print 42/7/2:\n{}",
            route(arena),
            compiled.text
        );
        assert!(
            compiled.artifact().exists(),
            "c01 {} artifact",
            route(arena)
        );
    }
}

#[test]
fn c02_nested_indexed_field_path_stays_fail_closed_on_arena() {
    let compiled = compile(NESTED_INDEXED, "c02_nested.sha", true);
    assert_ne!(
        compiled.code, 0,
        "c02: the nested indexed field path must stay Reject on Arena:\n{}",
        compiled.text
    );
    assert!(
        compiled
            .text
            .contains("AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED"),
        "c02: the rejection must name the unsupported projection path:\n{}",
        compiled.text
    );
    assert!(
        !compiled.artifact().exists(),
        "c02: a rejected program must not produce an executable"
    );
}

// ---------------------------------------------------------------------------
// #30 — the consumption diagnostic surface: measured divergence, declared.
// ---------------------------------------------------------------------------

#[test]
fn c03_consumption_diagnostic_surface_divergence_is_pinned() {
    let legacy = compile(CONDITIONAL_MOVE, "c03_move_legacy.sha", false);
    assert_eq!(legacy.code, 1, "c03 legacy: {}", legacy.text);
    assert!(
        legacy.text.contains("[OGA-UAM-USE]"),
        "c03 legacy: the gate diagnostic identity is OGA-UAM-USE:\n{}",
        legacy.text
    );
    assert!(
        !legacy.text.contains("[E30003]"),
        "c03 legacy: the shared consumption code must not appear on the gate-only Legacy surface:\n{}",
        legacy.text
    );

    let arena = compile(CONDITIONAL_MOVE, "c03_move_arena.sha", true);
    assert_eq!(arena.code, 1, "c03 arena: {}", arena.text);
    assert!(
        arena.text.contains("[E30003]"),
        "c03 arena: the unified consumption identity is E30003:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains("[OGA-UAM-USE]"),
        "c03 arena: the Legacy gate code must not appear on the Arena surface"
    );
}

#[test]
fn c04_consumption_rejection_is_same_verdict_and_no_artifact() {
    for arena in [false, true] {
        let compiled = compile(CONDITIONAL_MOVE, "c04_move.sha", arena);
        assert_eq!(
            compiled.code,
            1,
            "c04 {}: use-after-move must be rc=1:\n{}",
            route(arena),
            compiled.text
        );
        assert!(
            !compiled.artifact().exists(),
            "c04 {}: a rejected program must not produce an executable",
            route(arena)
        );
        if arena {
            assert!(
                compiled
                    .text
                    .contains("[SH-UNI-WALK] verdict=reject diags=1"),
                "c04 arena: exactly one ownership diagnostic:\n{}",
                compiled.text
            );
        } else {
            assert!(
                compiled.text.contains("[GATE-REPORT] verdict=Reject")
                    && compiled
                        .text
                        .contains("code=OGA-UAM name=use-after-move status=Failed"),
                "c04 legacy: the gate must reject on the genuine UAM obligation:\n{}",
                compiled.text
            );
        }
    }
}

// ---------------------------------------------------------------------------
// #53-T7 — static IR type immunity over the produced modules.
// ---------------------------------------------------------------------------

#[test]
fn c05_static_checker_accepts_emitted_boolean_chain_ir() {
    for arena in [false, true] {
        let compiled = compile(BOOLEAN_CHAIN, "c05_chain.sha", arena);
        assert_eq!(
            compiled.code,
            0,
            "c05 {} must compile so its IR can be inspected:\n{}",
            route(arena),
            compiled.text
        );
        assert!(
            !compiled.ir.trim().is_empty(),
            "c05 {}: the compiler must keep output.exe.ll",
            route(arena)
        );
        let findings = ir_type_findings(&compiled.ir);
        assert!(
            findings.is_empty(),
            "c05 {}: the emitted boolean-chain IR must be type-consistent: {findings:?}",
            route(arena)
        );
        assert!(
            compiled.ir.contains("or i1") || compiled.ir.contains("or i64"),
            "c05 {}: the chain must reach the emitter as a boolean or:\n{}",
            route(arena),
            compiled.ir
        );
    }
}

#[test]
fn c06_static_checker_detects_mixed_width_and_or_xor() {
    for (op, ty, value) in [
        ("or", "i64", "i1"),
        ("and", "i64", "i1"),
        ("xor", "i64", "i1"),
    ] {
        let ir = format!(
            "define i64 @m(i64 %h, {value} %c) {{\n\
entry:\n\
  %b = {op} {ty} %h, %c\n\
  ret i64 %b\n\
}}\n"
        );
        assert_finding(&ir, "binop operand type mismatch");
    }
}

#[test]
fn c07_static_checker_detects_return_width_mismatch() {
    let ir = "define i64 @m(i1 %c) {\n\
entry:\n\
  ret i1 %c\n\
}\n";
    assert_finding(ir, "return type mismatch");
}

#[test]
fn c08_static_checker_detects_icmp_operand_mismatch() {
    let ir = "define i1 @m(i64 %h, i1 %c) {\n\
entry:\n\
  %x = icmp eq i64 %h, %c\n\
  ret i1 %x\n\
}\n";
    assert_finding(ir, "compare operand type mismatch");
}

#[test]
fn c09_static_checker_detects_store_pointee_mismatch() {
    let ir = "define void @m(i64 %v, i1* %p) {\n\
entry:\n\
  store i64 %v, i1* %p\n\
  ret void\n\
}\n";
    assert_finding(ir, "store pointee type mismatch");
}

#[test]
fn c10_static_checker_detects_call_argument_mismatch() {
    let ir = "declare void @g(i64)\n\
define void @m(i1 %c) {\n\
entry:\n\
  call void @g(i1 %c)\n\
  ret void\n\
}\n";
    assert_finding(ir, "call argument type mismatch");
}

#[test]
fn c11_static_checker_accepts_emitted_ir_for_loops_and_calls() {
    for arena in [false, true] {
        let compiled = compile(LOOPS_AND_CALLS, "c11_loops.sha", arena);
        assert_eq!(
            compiled.code,
            0,
            "c11 {} must compile:\n{}",
            route(arena),
            compiled.text
        );
        let findings = ir_type_findings(&compiled.ir);
        assert!(
            findings.is_empty(),
            "c11 {}: loop/call IR must be type-consistent: {findings:?}",
            route(arena)
        );
        assert!(
            compiled.ir.contains("call "),
            "c11 {}: the witness must contain a call",
            route(arena)
        );
    }
}

#[test]
fn c12_llc_rejects_malformed_module_with_the_53_signature() {
    let dir = tempfile::tempdir().expect("c12 workspace");
    let path = dir.path().join("malformed_mixed_width.ll");
    fs::write(&path, MALFORMED_MIXED_WIDTH).expect("write malformed module");
    let output = run_llc(&path, "malformed");
    assert_eq!(
        classify_llc(&output),
        "CODEGEN-LLC",
        "c12: the harness must still observe the CODEGEN-LLC class on a known-bad module"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("defined with type 'i1' but expected 'i64'"),
        "c12: llc must reproduce the exact #53 signature:\n{stderr}"
    );
}

#[test]
fn c13_llc_accepts_every_emitted_module_in_the_cell_set() {
    for (name, source) in [
        ("c13_chain.sha", BOOLEAN_CHAIN),
        ("c13_loops.sha", LOOPS_AND_CALLS),
    ] {
        for arena in [false, true] {
            let compiled = compile(source, name, arena);
            assert_eq!(
                compiled.code,
                0,
                "c13 {} {name} must compile:\n{}",
                route(arena),
                compiled.text
            );
            assert!(compiled.ir_path().exists(), "c13: output.exe.ll missing");
            let output = run_llc(&compiled.ir_path(), "emitted");
            assert_eq!(
                classify_llc(&output),
                "CLEAN-RUN",
                "c13 {} {name}: llc must accept the emitted module:\n{}",
                route(arena),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn c14_static_checker_detects_branch_condition_mismatch() {
    let ir = "define void @m(i64 %c) {\n\
entry:\n\
  br i1 %c, label %a, label %b\n\
a:\n\
  ret void\n\
b:\n\
  ret void\n\
}\n";
    assert_finding(ir, "branch condition type mismatch");
}
