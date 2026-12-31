//! #30 — consumption diagnostic unification controls.
//!
//! Frozen preregistration:
//! `docs/compiler/AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md`.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.
//! P4 is not closed (S5 / M3 part 2 remains) and P5 has not started.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use shahin::ownership_context::{OwnershipDiagKind, OwnershipDiagnostic};

const OLD_CODE: &str = "E-USE-AFTER-MOVE";
const CANONICAL: &str = "E30003";

const P1_CONDITIONAL: &str = r#"دالة probe(ب: عدد) -> عدد {
    متغير اصل = "payload"
    اذا (ب > 0) {
        متغير منقول = اصل
        اطبع(منقول)
    }
    اطبع(اصل)
    أرجع 0
}
دالة main() -> عدد {
    probe(0)
    probe(1)
    أرجع 0
}
"#;

const P2_DIRECT: &str = r#"دالة probe() -> عدد {
    متغير س = "payload"
    متغير ص = س
    اطبع(س)
    أرجع 0
}
"#;

const P3_DOUBLE_REL: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_حرر(م)
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const P4_FIELD: &str = r#"هيكل زوج { اول: نص, ثاني: نص }
دالة رئيسية() -> عدد {
    متغير ز = زوج { اول: "a", ثاني: "b" }
    متغير أ = ز.اول
    اطبع(ز.اول)
    أرجع 0
}
"#;

const F3_ARRAY: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [10, 20]
    متغير ق = 30
    مصفوفة_أضف_نقل(م, ق)
    اطبع(ق)
    أرجع 0
}
"#;

const LOOP_MOVE: &str = r#"دالة foo() {
    متغير س = "نص"
    طالما (صحيح) {
        متغير ض = س
    }
}
"#;

const PARTWHOLEUSE: &str = r#"هيكل ز { ا: نص, ب: نص }
دالة رئيسية() -> عدد {
    متغير ع = ز { ا: "a", ب: "b" }
    متغير أ = ع.ا
    اطبع(ع)
    أرجع 0
}
"#;

const PARTWHOLEMOVE: &str = r#"هيكل ز { ا: نص, ب: نص }
دالة رئيسية() -> عدد {
    متغير ع = ز { ا: "a", ب: "b" }
    متغير أ = ع.ا
    متغير ك = ع
    أرجع 0
}
"#;

const PARTIAL_SIBLING: &str = r#"هيكل ز { ا: نص, ب: نص }
دالة رئيسية() -> عدد {
    متغير ع = ز { ا: "a", ب: "b" }
    متغير أ = ع.ا
    اطبع(ع.ب)
    أرجع 0
}
"#;

const DANGLING_RETURN: &str = r#"دالة مرجع() -> &عدد {
    متغير س = 5
    أرجع &س
}
دالة رئيسية() -> عدد {
    اطبع(*مرجع())
    أرجع 0
}
"#;

struct Cli {
    _dir: tempfile::TempDir,
    rc: i32,
    text: String,
    artifact: bool,
}

fn stdlib_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/stdlib")
}

fn compile(source: &str, name: &str, arena: bool) -> Cli {
    let dir = tempfile::tempdir().expect("B30 workspace");
    let path = dir.path().join(name);
    fs::write(&path, source).expect("write B30 source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path())
        .env("SHAHIN_STDLIB_DIR", stdlib_dir());
    if arena {
        cmd.arg("--arena");
    }
    let output = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact = dir.path().join("output.exe").exists();
    Cli {
        _dir: dir,
        rc: output.status.code().unwrap_or(-99),
        text,
        artifact,
    }
}

fn run_json(path: &Path, arena: bool) -> (i32, String, Value) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg("--check")
        .arg("--json")
        .arg(path)
        .current_dir(path.parent().expect("tempdir parent"))
        .env("SHAHIN_STDLIB_DIR", stdlib_dir());
    let out = cmd.output().expect("run shahin --check --json");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let start = stdout.find('{').expect("JSON object on stdout");
    let value: Value = serde_json::from_str(&stdout[start..]).expect("parse --check --json");
    (out.status.code().unwrap_or(-99), stdout, value)
}

struct CheckBoth {
    legacy_rc: i32,
    legacy_stdout: String,
    legacy_json: Value,
    arena_rc: i32,
    arena_stdout: String,
    arena_json: Value,
}

fn check_json_both(source: &str, name: &str) -> CheckBoth {
    let dir = tempfile::tempdir().expect("B30 json workspace");
    let path = dir.path().join(name);
    fs::write(&path, source).expect("write B30 json source");
    let (legacy_rc, legacy_stdout, legacy_json) = run_json(&path, false);
    let (arena_rc, arena_stdout, arena_json) = run_json(&path, true);
    CheckBoth {
        legacy_rc,
        legacy_stdout,
        legacy_json,
        arena_rc,
        arena_stdout,
        arena_json,
    }
}

fn codes(v: &Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .map(|d| d["code"].as_str().unwrap_or("<non-string>").to_string())
        .collect()
}

fn lsp_codes(source: &str) -> Vec<String> {
    shahin::lsp::lint::analyze(source, "file:///b30.sha")
        .into_iter()
        .map(|d| d.code.unwrap_or_default())
        .collect()
}

// ── controls ─────────────────────────────────────────────────────────────

#[test]
fn b30_legacy_semantic_uam_is_e30003() {
    let out = compile(P2_DIRECT, "b30_p2_legacy.sha", false);
    assert_eq!(out.rc, 1, "legacy p2 must fail:\n{}", out.text);
    assert!(
        out.text.contains("[errorE30003]"),
        "legacy semantic use-after-move must carry errorE30003:\n{}",
        out.text
    );
    assert!(
        out.text.contains("خطأ ملكية: استخدام متغير منقول"),
        "legacy wording must stay the semantic ownership message:\n{}",
        out.text
    );
    assert!(
        !out.text.contains(OLD_CODE),
        "legacy must not mention the retired kebab code:\n{}",
        out.text
    );
    assert!(!out.artifact, "a rejected program must not emit an artifact");
}

#[test]
fn b30_arena_walk_uam_is_e30003() {
    let out = compile(P2_DIRECT, "b30_p2_arena.sha", true);
    assert_eq!(out.rc, 1, "arena p2 must fail:\n{}", out.text);
    assert!(
        out.text.contains("[E30003]"),
        "arena walk bullet must carry [E30003]:\n{}",
        out.text
    );
    assert!(
        out.text.contains("لا يمكن استخدام المتغير «س» بعد نقله (استخدام بعد النقل)."),
        "arena must render the shared display message:\n{}",
        out.text
    );
    assert!(
        out.text.contains("(السطر 4، العمود 14)"),
        "arena must keep the real position:\n{}",
        out.text
    );
    assert!(
        out.text.contains("[SH-UNI-WALK] verdict=reject diags=1"),
        "exactly one ownership diagnostic must be reported:\n{}",
        out.text
    );
    assert!(
        !out.text.contains(OLD_CODE),
        "arena must not mention the retired kebab code:\n{}",
        out.text
    );
    assert!(!out.artifact, "a rejected program must not emit an artifact");
}

#[test]
fn b30_conditional_gate_layer_stays_oga_and_arena_is_e30003() {
    let legacy = compile(P1_CONDITIONAL, "b30_p1_legacy.sha", false);
    assert_eq!(legacy.rc, 1, "legacy p1 must fail:\n{}", legacy.text);
    assert!(
        legacy.text.contains("[OGA-UAM-USE]"),
        "legacy gate diagnostic stays OGA-UAM-USE:\n{}",
        legacy.text
    );
    assert!(
        legacy.text.contains("code=OGA-UAM name=use-after-move status=Failed"),
        "legacy gate obligation must stay named:\n{}",
        legacy.text
    );
    assert!(
        legacy.text.contains("[GATE-REPORT] verdict=Reject"),
        "legacy gate must reject:\n{}",
        legacy.text
    );
    assert!(
        !legacy.text.contains(CANONICAL) && !legacy.text.contains(OLD_CODE),
        "gate-only legacy route must print neither E30003 nor the retired code:\n{}",
        legacy.text
    );

    let arena = compile(P1_CONDITIONAL, "b30_p1_arena.sha", true);
    assert_eq!(arena.rc, 1, "arena p1 must fail:\n{}", arena.text);
    assert!(
        arena.text.contains("[E30003]"),
        "arena must print the unified consumption code:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains("[OGA-UAM-USE]"),
        "the gate-layer code must not leak onto the arena walk surface:\n{}",
        arena.text
    );
    assert!(!arena.text.contains(OLD_CODE));
}

#[test]
fn b30_field_use_after_partial_move_is_e30003_on_both_routes() {
    let legacy = compile(P4_FIELD, "b30_p4_legacy.sha", false);
    assert_eq!(legacy.rc, 1, "legacy p4 must fail:\n{}", legacy.text);
    assert!(
        legacy.text.contains("[errorE30003]"),
        "legacy MIR/NLL moved-field refusal must stay errorE30003:\n{}",
        legacy.text
    );
    assert!(!legacy.text.contains(OLD_CODE));

    let arena = compile(P4_FIELD, "b30_p4_arena.sha", true);
    assert_eq!(arena.rc, 1, "arena p4 must fail:\n{}", arena.text);
    assert!(
        arena.text.contains("[E30003]"),
        "arena moved-field refusal must carry [E30003]:\n{}",
        arena.text
    );
    assert!(
        arena.text.contains("الحقل 'اول' منقول ولا يمكن استخدامه"),
        "the pass's Arabic message must be preserved verbatim:\n{}",
        arena.text
    );
    assert!(
        arena.text.contains("(السطر 5، العمود 14)"),
        "the real position must be preserved:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains("[E-OWNERSHIP]"),
        "moved-field refusal must no longer be E-OWNERSHIP:\n{}",
        arena.text
    );
    assert!(!arena.text.contains(OLD_CODE));
    assert!(!arena.artifact);
}

#[test]
fn b30_loop_move_is_e30003_on_both_routes() {
    let legacy = compile(LOOP_MOVE, "b30_loop_legacy.sha", false);
    assert_eq!(legacy.rc, 1, "legacy loop must fail:\n{}", legacy.text);
    assert!(
        legacy.text.contains("[errorE30003]") && legacy.text.contains("نقل داخل جسم حلقة"),
        "legacy loop refusal must stay errorE30003 with the loop message:\n{}",
        legacy.text
    );
    assert!(!legacy.text.contains(OLD_CODE));

    let arena = compile(LOOP_MOVE, "b30_loop_arena.sha", true);
    assert_eq!(arena.rc, 1, "arena loop must fail:\n{}", arena.text);
    assert!(
        arena.text.contains("[E30003]") && arena.text.contains("نقل داخل جسم حلقة"),
        "arena loop refusal must carry [E30003] with the loop message:\n{}",
        arena.text
    );
    assert!(
        arena.text.contains("(العقدة 6)"),
        "the loop node position must stay honest:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains("[E-OWNERSHIP]"),
        "loop move must no longer be E-OWNERSHIP:\n{}",
        arena.text
    );
    assert!(!arena.text.contains(OLD_CODE));
    assert!(!arena.artifact);
}

#[test]
fn b30_array_call_argument_nll_line_is_e30003() {
    let legacy = compile(F3_ARRAY, "b30_f3_legacy.sha", false);
    assert_eq!(legacy.rc, 1, "legacy f3 must fail:\n{}", legacy.text);
    assert!(
        legacy.text.contains("[errorE30003]"),
        "legacy array-call argument refusal must stay errorE30003:\n{}",
        legacy.text
    );
    assert!(!legacy.text.contains(OLD_CODE));

    let arena = compile(F3_ARRAY, "b30_f3_arena.sha", true);
    assert_eq!(arena.rc, 1, "arena f3 must fail:\n{}", arena.text);
    assert!(
        arena.text.contains("NLL validation failed on Arena MIR:"),
        "arena must fail at the NLL validation stage:\n{}",
        arena.text
    );
    assert!(
        arena.text.contains("[E30003] خطأ ملكية:"),
        "the arena NLL refusal line must be named [E30003]:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains(OLD_CODE),
        "arena must not mention the retired kebab code:\n{}",
        arena.text
    );
}

#[test]
fn b30_check_json_identity_is_e30003_on_both_routes() {
    for (name, source) in [
        ("p1", P1_CONDITIONAL),
        ("p2", P2_DIRECT),
        ("p4", P4_FIELD),
        ("loop", LOOP_MOVE),
    ] {
        let both = check_json_both(source, &format!("b30_json_{name}.sha"));
        assert_eq!(
            both.legacy_stdout, both.arena_stdout,
            "{name}: --check --json must be byte-identical across routes"
        );
        assert_eq!(both.legacy_rc, 1, "{name}: JSON must exit 1 on error");
        assert_eq!(both.arena_rc, 1, "{name}: JSON must exit 1 on error");
        let json_codes = codes(&both.legacy_json);
        assert_eq!(
            json_codes,
            vec![CANONICAL.to_string()],
            "{name}: JSON code must be E30003, got {json_codes:?}"
        );
        assert!(
            !both.legacy_stdout.contains(OLD_CODE),
            "{name}: retired code leaked into JSON"
        );

        let lsp: Vec<String> = shahin::lsp::lint::analyze(source, "file:///b30.sha")
            .into_iter()
            .map(|d| d.code.unwrap_or_default())
            .collect();
        assert_eq!(lsp, json_codes, "{name}: LSP and JSON codes must agree");

        let diags = both.legacy_json["diagnostics"]
            .as_array()
            .expect("diagnostics array");
        let mut json_keys: Vec<(String, i64, i64)> = diags
            .iter()
            .map(|d| {
                (
                    d["code"].as_str().unwrap_or("").to_string(),
                    d["range"]["start"]["line"].as_i64().unwrap(),
                    d["range"]["start"]["character"].as_i64().unwrap(),
                )
            })
            .collect();
        json_keys.sort();
        let mut lsp_keys: Vec<(String, i64, i64)> =
            shahin::lsp::lint::analyze(source, "file:///b30.sha")
                .into_iter()
                .map(|d| {
                    (
                        d.code.unwrap_or_default(),
                        d.range.start_line as i64,
                        d.range.start_character as i64,
                    )
                })
                .collect();
        lsp_keys.sort();
        assert_eq!(lsp_keys, json_keys, "{name}: LSP ranges must match JSON");
    }
}

#[test]
fn b30_check_json_schema_v1_is_unchanged() {
    let both = check_json_both(P2_DIRECT, "b30_schema.sha");
    assert_eq!(both.legacy_rc, 1);
    let v = &both.legacy_json;
    assert_eq!(v["version"], 1, "schema version must stay 1");
    let diags = v["diagnostics"].as_array().expect("diagnostics array");
    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    let expected: BTreeSet<&str> = ["code", "severity", "message", "range", "source"]
        .into_iter()
        .collect();
    let actual: BTreeSet<&str> = d
        .as_object()
        .expect("diagnostic object")
        .keys()
        .map(|k| k.as_str())
        .collect();
    assert_eq!(actual, expected, "diagnostic schema keys drifted: {actual:?}");
    assert_eq!(d["code"], CANONICAL);
    assert_eq!(d["severity"], "error");
    assert_eq!(d["range"]["start"]["line"], 3);
    assert_eq!(d["range"]["start"]["character"], 9);
    assert!(
        !both.legacy_stdout.contains("message_key"),
        "message_key must not be on the wire in #30"
    );
    assert!(
        !both.legacy_stdout.contains(OLD_CODE),
        "retired code leaked into JSON"
    );
}

#[test]
fn b30_identity_table_codes_and_message_keys() {
    let table = [
        (OwnershipDiagKind::UseAfterMove, "E30003", "use-after-move"),
        (
            OwnershipDiagKind::UseAfterPartialMove,
            "E-USE-AFTER-PARTIAL-MOVE",
            "use-after-partial-move",
        ),
        (
            OwnershipDiagKind::BorrowConflict,
            "E-BORROW-CONFLICT",
            "borrow-conflict",
        ),
        (
            OwnershipDiagKind::DanglingReference,
            "E-DANGLING-REFERENCE",
            "dangling-reference",
        ),
        (
            OwnershipDiagKind::UnknownName,
            "E-UNKNOWN-NAME",
            "unknown-name",
        ),
        (OwnershipDiagKind::Other, "E-OWNERSHIP", "ownership-other"),
    ];
    for (kind, code, key) in table {
        assert_eq!(kind.code(), code, "code drifted for {kind:?}");
        assert_eq!(kind.message_key(), key, "message_key drifted for {kind:?}");
        assert!(
            key.chars()
                .all(|c| c.is_ascii_lowercase() || c == '-')
                && !key.starts_with('-')
                && !key.ends_with('-'),
            "message_key must be ASCII kebab-case: {key}"
        );
    }
}

#[test]
fn b30_classifier_expansion_and_negative_boundary() {
    let field = "الحقل 'اول' منقول ولا يمكن استخدامه";
    let loop_msg = "نقل داخل جسم حلقة: قيمة المتغير 'س' تُنقل في كل تكرار، فاستعماله في التكرار التالي استعمالٌ لقيمة منقولة (العقدة 6)";
    for raw in [field, loop_msg] {
        let kind = OwnershipDiagKind::classify(raw);
        assert_eq!(kind, OwnershipDiagKind::UseAfterMove, "raw: {raw}");
        assert_eq!(kind.code(), CANONICAL);
        assert_eq!(kind.message_key(), "use-after-move");
        let diag = OwnershipDiagnostic {
            kind,
            message: raw.to_string(),
            node: None,
        };
        let shown = diag.display_message(&HashMap::new());
        assert_eq!(shown, raw, "pass-through must preserve the message verbatim");
        assert!(
            !shown.contains('{') && !shown.contains("SymbolId"),
            "no engine Debug repr may leak: {shown}"
        );
    }

    let whole = "لا يمكن استخدام 'س' كاملاً بعد نقل حقل منه";
    assert_eq!(OwnershipDiagKind::classify(whole), OwnershipDiagKind::UseAfterPartialMoveWhole);
    assert_eq!(OwnershipDiagKind::classify(whole).code(), "E-OWNERSHIP");

    let partial = "UseAfterPartialMove { variable: \"س\" }";
    assert_eq!(
        OwnershipDiagKind::classify(partial),
        OwnershipDiagKind::UseAfterPartialMove
    );
    assert_eq!(
        OwnershipDiagKind::classify(partial).code(),
        "E-USE-AFTER-PARTIAL-MOVE"
    );

    assert_eq!(
        OwnershipDiagKind::classify("BorrowConflict { place: 1 }"),
        OwnershipDiagKind::BorrowConflict
    );
    assert_eq!(
        OwnershipDiagKind::classify("DanglingReference { local: 1 }"),
        OwnershipDiagKind::DanglingReference
    );
    assert_eq!(
        OwnershipDiagKind::classify("UseOfUndeclaredVariable { name: 1 }"),
        OwnershipDiagKind::UnknownName
    );
}

#[test]
fn b30_partial_and_whole_boundaries_remain_e_ownership() {
    let legacy = compile(PARTWHOLEMOVE, "b30_whole_legacy.sha", false);
    assert_eq!(legacy.rc, 1, "legacy whole-struct move must fail:\n{}", legacy.text);
    assert!(
        legacy.text.contains("[errorE30001]"),
        "legacy whole-struct-after-partial stays E30001:\n{}",
        legacy.text
    );
    assert!(!legacy.text.contains("[errorE30003]"));

    let arena = compile(PARTWHOLEMOVE, "b30_whole_arena.sha", true);
    assert_eq!(arena.rc, 1, "arena whole-struct move must fail:\n{}", arena.text);
    assert!(
        arena.text.contains("[E30001]")
            && arena.text.contains("كاملاً بعد نقل حقل منه"),
        "arena whole-struct-after-partial is unified to E30001 with its message:\n{}",
        arena.text
    );
    assert!(
        !arena.text.contains(CANONICAL),
        "whole-struct-after-partial must not become E30003:\n{}",
        arena.text
    );

    let both = check_json_both(PARTWHOLEMOVE, "b30_whole_json.sha");
    assert_eq!(both.legacy_stdout, both.arena_stdout);
    assert_eq!(codes(&both.legacy_json), vec!["E30001".to_string(), "E-OWNERSHIP".to_string()]);

    let dangle = check_json_both(DANGLING_RETURN, "b30_dangle_json.sha");
    assert_eq!(dangle.legacy_stdout, dangle.arena_stdout);
    assert_eq!(
        codes(&dangle.legacy_json),
        vec!["E-OWNERSHIP".to_string()],
        "dangling-return boundary JSON stays E-OWNERSHIP"
    );
    assert_eq!(
        lsp_codes(DANGLING_RETURN),
        vec!["E-OWNERSHIP".to_string()],
        "dangling-return boundary LSP stays E-OWNERSHIP"
    );

    for arena_route in [false, true] {
        let out = compile(PARTIAL_SIBLING, "b30_sibling.sha", arena_route);
        assert_eq!(
            out.rc, 0,
            "reading a sibling field stays accepted (arena={arena_route}):\n{}",
            out.text
        );
        assert!(!out.text.contains(OLD_CODE));
    }
    let sib = check_json_both(PARTIAL_SIBLING, "b30_sibling_json.sha");
    assert_eq!(sib.legacy_rc, 0);
    assert_eq!(sib.arena_rc, 0);
    assert!(codes(&sib.legacy_json).is_empty());
}

#[test]
fn b30_old_code_absent_from_every_consumption_surface() {
    // (name, source, legacy_cli_has_e30003, arena_cli_has_e30003, json_has_e30003)
    let corpus: &[(&str, &str, bool, bool, bool)] = &[
        ("p1_condmove", P1_CONDITIONAL, false, true, true),
        ("p2_direct", P2_DIRECT, true, true, true),
        ("p3_double_rel", P3_DOUBLE_REL, false, false, false),
        ("p4_field", P4_FIELD, true, true, true),
        ("f3_array", F3_ARRAY, true, true, false),
        ("loop", LOOP_MOVE, true, true, true),
        ("partwholeuse", PARTWHOLEUSE, false, false, false),
        ("partwholemove", PARTWHOLEMOVE, false, false, false),
        ("partial_sibling", PARTIAL_SIBLING, false, false, false),
    ];
    for (name, source, legacy_has, arena_has, json_has) in corpus {
        let legacy = compile(source, &format!("b30_corpus_{name}.sha"), false);
        let arena = compile(source, &format!("b30_corpus_{name}_arena.sha"), true);
        assert!(
            !legacy.text.contains(OLD_CODE) && !arena.text.contains(OLD_CODE),
            "{name}: retired E-USE-AFTER-MOVE must not appear on any CLI route"
        );
        assert_eq!(
            legacy.text.contains(CANONICAL),
            *legacy_has,
            "{name}: legacy CLI E30003 presence drifted:\n{}",
            legacy.text
        );
        assert_eq!(
            arena.text.contains(CANONICAL),
            *arena_has,
            "{name}: arena CLI E30003 presence drifted:\n{}",
            arena.text
        );

        let both = check_json_both(source, &format!("b30_corpus_{name}_json.sha"));
        assert!(
            !both.legacy_stdout.contains(OLD_CODE) && !both.arena_stdout.contains(OLD_CODE),
            "{name}: retired code must not appear in JSON"
        );
        for route in [&both.legacy_json, &both.arena_json] {
            let cs = codes(route);
            assert!(
                cs.iter().all(|c| c != OLD_CODE),
                "{name}: retired code in JSON diagnostics: {cs:?}"
            );
        }
        assert_eq!(
            codes(&both.legacy_json).iter().any(|c| c == CANONICAL),
            *json_has,
            "{name}: JSON E30003 presence drifted: {:?}",
            codes(&both.legacy_json)
        );
        let lsp = lsp_codes(source);
        assert!(
            lsp.iter().all(|c| c != OLD_CODE),
            "{name}: retired code in LSP diagnostics: {lsp:?}"
        );
        assert_eq!(
            lsp.iter().any(|c| c == CANONICAL),
            *json_has,
            "{name}: LSP E30003 presence drifted: {lsp:?}"
        );
    }
}

#[test]
fn b30_fail_closed_no_artifact_on_every_e30003_refusal() {
    let corpus: &[(&str, &str)] = &[
        ("p1_condmove", P1_CONDITIONAL),
        ("p2_direct", P2_DIRECT),
        ("p4_field", P4_FIELD),
        ("f3_array", F3_ARRAY),
        ("loop", LOOP_MOVE),
    ];
    for (name, source) in corpus {
        for arena in [false, true] {
            let out = compile(source, &format!("b30_closed_{name}.sha"), arena);
            assert_ne!(
                out.rc, 0,
                "{name} (arena={arena}): refusal must exit nonzero:\n{}",
                out.text
            );
            assert!(
                !out.artifact,
                "{name} (arena={arena}): a rejected program must not emit output.exe:\n{}",
                out.text
            );
        }
    }
}
