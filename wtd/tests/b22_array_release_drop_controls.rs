//! B22 — ten controls for deep destruction before a canonical whole-array release.
//!
//! Frozen basis: `PREREGISTRATION_B22.md` (`d33c6c9a…`) and addenda A1/A2
//! (`cf545ca6…` / `8d65b6bb…`). The controls run on both front ends where the
//! shape already reaches the backend. The independent allocation-counter witness is ignored
//! in the normal suite and must be run explicitly in Debug and Release.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use shahin::mir::{Constant, MirFunction, Mutability, Operand, Place, Projection, Terminator};
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, ObligationStatus, OwnershipForward, OwnershipInput,
    OGA_ELEMENT_BORROW_CONFLICT, OGA_RELEASE_UNMODELED,
};
use shahin::type_id::make_compiler_type_id;
use shahin::type_properties::TypePropertyMap;

const STR_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ", "ب"]
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const EMPTY_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = []
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const STRUCT_RELEASE: &str = r#"هيكل صندوق {
    اسم: نص
}
دالة رئيسية() -> عدد {
    متغير م: مصفوفة<صندوق> = [صندوق { اسم: "أ" }]
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const ALIAS_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ", "ب"]
    متغير ن = م
    مصفوفة_حرر(ن)
    أرجع 0
}
"#;

const NESTED_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ب"]]
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const NESTED_ALIAS_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ب"]]
    متغير ن = م
    مصفوفة_حرر(ن)
    أرجع 0
}
"#;

const PUSH_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = []
    متغير صف = ["أ", "ب"]
    مصفوفة_اضف(م, صف)
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const PUSH_THEN_READ_ORIGINAL: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = []
    متغير صف = ["أ", "ب"]
    مصفوفة_اضف(م, صف)
    مصفوفة_حرر(م)
    اطبع(صف[0])
    أرجع 0
}
"#;

const PRIMITIVE_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<عدد> = [1, 2]
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const ARRAY2D_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = مصفوفة_ثنائية_جديدة(2, 2)
    مصفوفة_ثنائية_حرر(م)
    أرجع 0
}
"#;

const PROJECTED_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<نص> = ["أ"]
    مصفوفة_حرر(م[0])
    أرجع 0
}
"#;

const READ_AFTER_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = [1, 2]
    مصفوفة_حرر(م)
    متغير ن = مصفوفة_طول(م)
    أرجع ن
}
"#;

const DOUBLE_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = [1, 2]
    مصفوفة_حرر(م)
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const UNANNOTATED_EMPTY_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م = []
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

const UNSUPPORTED_EMPTY_RELEASE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<خيار<نص>> = []
    مصفوفة_حرر(م)
    أرجع 0
}
"#;

struct Compilation {
    dir: tempfile::TempDir,
    code: i32,
    text: String,
    ir: String,
}

impl Compilation {
    fn artifact(&self) -> PathBuf {
        self.dir.path().join("output.exe")
    }
}

fn route(arena: bool) -> &'static str {
    if arena {
        "arena"
    } else {
        "legacy"
    }
}

fn compile(source: &str, name: &str, arena: bool, stop_at_ir: bool) -> Compilation {
    let dir = tempfile::tempdir().expect("B22 workspace");
    let source_path = dir.path().join(name);
    fs::write(&source_path, source).expect("write B22 source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source_path)
        .args(["--dump-gate-report"])
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        command.arg("--arena");
    }
    if stop_at_ir {
        command.args(["--stop-after", "ir"]);
    }
    let output = command.output().expect("run Shahin");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let ir =
        fs::read_to_string(dir.path().join("output.exe.ll")).unwrap_or_else(|_| stdout.clone());
    Compilation {
        dir,
        code: output.status.code().unwrap_or(-99),
        text: format!("{stdout}\n{stderr}"),
        ir,
    }
}

fn assert_accept(compiled: &Compilation, arena: bool, control: &str) {
    assert_eq!(
        compiled.code,
        0,
        "{} {} must compile: {}",
        control,
        route(arena),
        compiled.text
    );
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "{} {} must be accepted: {}",
        control,
        route(arena),
        compiled.text
    );
}

fn main_body(ir: &str) -> &str {
    let start = ir
        .find("define i64 @shahin_main()")
        .unwrap_or_else(|| panic!("missing shahin_main IR"));
    let rest = &ir[start..];
    let end = rest
        .find("\n}\n")
        .unwrap_or_else(|| panic!("unterminated shahin_main IR"));
    &rest[..end]
}

fn release_drop_body(ir: &str) -> &str {
    let body = main_body(ir);
    let start = body
        .find("b22_release_drop_")
        .unwrap_or_else(|| panic!("missing B22 release-drop branch"));
    let relative_end = body[start..]
        .find("b22_release_skip_")
        .unwrap_or_else(|| panic!("missing B22 release-skip label"));
    &body[start..start + relative_end]
}

fn assert_no_free_with_drop(ir: &str, arena: bool) {
    assert!(
        !ir.contains("call void @shahin_array_free_with_drop("),
        "{}: B22 must not call free_with_drop",
        route(arena)
    );
}

fn assert_recursive_release(ir: &str, arena: bool) {
    let body = main_body(ir);
    let drop = release_drop_body(ir);
    assert!(
        drop.contains("call i64 @shahin_array_length("),
        "{}: no element sweep",
        route(arena)
    );
    assert!(
        drop.contains("call i8* @shahin_array_element_ptr("),
        "{}: no element access",
        route(arena)
    );
    assert!(
        drop.contains("call void @shahin_free("),
        "{}: no payload destruction",
        route(arena)
    );
    let shallow = body
        .rfind("call void @shahin_array_free(")
        .expect("the existing shallow free must remain");
    let done = body
        .find("array_drop_done_")
        .expect("the recursive sweep must finish");
    assert!(
        done < shallow,
        "{}: shallow free precedes deep destruction",
        route(arena)
    );
    assert_no_free_with_drop(ir, arena);
}

fn toolchain() -> (PathBuf, PathBuf, std::ffi::OsString) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let llvm = root
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc")
        .join("clang+llvm-18.1.0-x86_64-pc-windows-msvc");
    let w64 = root.join("w64devkit");
    assert!(llvm.join("bin").is_dir() && w64.join("bin").is_dir());
    let mut paths = vec![llvm.join("bin"), w64.join("bin")];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path = std::env::join_paths(paths).expect("toolchain PATH");
    (llvm, w64, path)
}

fn run_tool(tool: &Path, args: &[&OsStr], work: &Path, path: &std::ffi::OsStr) {
    let output = Command::new(tool)
        .args(args)
        .current_dir(work)
        .env("PATH", path)
        .env("TEMP", work)
        .env("TMP", work)
        .env("TMPDIR", work)
        .output()
        .expect("run bundled tool");
    assert!(
        output.status.success(),
        "{} failed: {}",
        tool.display(),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn b22_01_string_elements_are_destroyed_before_the_shallow_free() {
    for arena in [false, true] {
        let compiled = compile(STR_RELEASE, "b22_01.sha", arena, true);
        assert_accept(&compiled, arena, "C1");
        assert_recursive_release(&compiled.ir, arena);
        assert_eq!(
            main_body(&compiled.ir)
                .matches("call void @shahin_array_free(")
                .count(),
            1,
            "{}: exactly one outer release",
            route(arena)
        );
    }
}

#[test]
fn b22_02_empty_array_keeps_annotation_and_checks_null_before_length() {
    for arena in [false, true] {
        let compiled = compile(EMPTY_RELEASE, "b22_02.sha", arena, true);
        assert_accept(&compiled, arena, "C2");
        let body = main_body(&compiled.ir);
        let null_check = body
            .find("icmp eq i8*")
            .expect("the outer handle needs a null check");
        let length = body
            .find("call i64 @shahin_array_length(")
            .expect("the typed sweep still reads the length");
        assert!(
            null_check < length,
            "{}: NULL guard must precede length",
            route(arena)
        );
        assert!(body[null_check..length].contains(", null"));
        assert!(body[null_check..length].contains("b22_release_skip_"));
        assert_recursive_release(&compiled.ir, arena);
    }

    // Addendum A1: no annotation means no guessed element type, and a known
    // but unsupported element type must fail closed rather than fall back to
    // the old shallow release.
    let unannotated_legacy = compile(
        UNANNOTATED_EMPTY_RELEASE,
        "b22_02_unknown_legacy.sha",
        false,
        true,
    );
    assert_accept(&unannotated_legacy, false, "C2 unannotated Legacy boundary");
    let body = main_body(&unannotated_legacy.ir);
    assert!(!body.contains("b22_release_"));
    assert!(!body.contains("shahin_array_length("));
    assert_eq!(body.matches("call void @shahin_array_free(").count(), 1);

    let unannotated_arena = compile(
        UNANNOTATED_EMPTY_RELEASE,
        "b22_02_unknown_arena.sha",
        true,
        false,
    );
    assert!(
        !unannotated_arena.artifact().exists(),
        "Arena must not guess an empty-array element type: {}",
        unannotated_arena.text
    );
    assert!(
        unannotated_arena.text.contains("B22:"),
        "Arena empty Unknown must fail closed: {}",
        unannotated_arena.text
    );

    for arena in [false, true] {
        let compiled = compile(
            UNSUPPORTED_EMPTY_RELEASE,
            "b22_02_optional.sha",
            arena,
            false,
        );
        assert!(
            !compiled.artifact().exists(),
            "{}: unsupported release emitted an artifact: {}",
            route(arena),
            compiled.text
        );
        assert!(
            compiled.text.contains("B22:"),
            "{}: missing controlled B22 refusal: {}",
            route(arena),
            compiled.text
        );
    }
}

#[test]
fn b22_03_boxed_struct_fields_and_boxes_are_destroyed() {
    for arena in [false, true] {
        let compiled = compile(STRUCT_RELEASE, "b22_03.sha", arena, true);
        assert_accept(&compiled, arena, "C3");
        assert_recursive_release(&compiled.ir, arena);
        let drop = release_drop_body(&compiled.ir);
        assert_eq!(
            drop.matches("call void @shahin_free(").count(),
            2,
            "{}: the field payload and its box must both be freed",
            route(arena)
        );
        assert!(drop.contains("bitcast i8* %"));
    }
}

#[test]
fn b22_04_alias_release_has_one_owner_sweep_and_no_second_destruction() {
    for arena in [false, true] {
        let compiled = compile(ALIAS_RELEASE, "b22_04.sha", arena, true);
        assert_accept(&compiled, arena, "C4");
        assert_recursive_release(&compiled.ir, arena);
        assert_eq!(
            main_body(&compiled.ir)
                .matches("call void @shahin_array_free(")
                .count(),
            1,
            "{}: alias closure must prevent a second outer destruction",
            route(arena)
        );
    }
}

#[test]
fn b22_05_nested_literal_recursively_destroys_both_rows_on_legacy() {
    let compiled = compile(NESTED_RELEASE, "b22_05.sha", false, true);
    assert_accept(&compiled, false, "C5");
    assert_recursive_release(&compiled.ir, false);
    assert_eq!(
        release_drop_body(&compiled.ir)
            .matches("call void @shahin_array_free(")
            .count(),
        1,
        "C5: one recursive row-free call site must execute for each row"
    );
    assert!(
        release_drop_body(&compiled.ir)
            .matches("call i64 @shahin_array_length(")
            .count()
            >= 2,
        "C5: the outer and inner row sweeps must both be present"
    );

    let arena = compile(NESTED_RELEASE, "b22_05_arena.sha", true, false);
    assert!(
        !arena.artifact().exists(),
        "C5 must not claim Arena nested-literal support: {}",
        arena.text
    );
    // Measured 2026-12-11: Arena refuses this shape at the literal-destination
    // boundary before release lowering runs, so the stable capability-gap tag
    // is `AO-ARENA-ARRAY-LITERAL-DESTINATION` (the previous
    // `AO-ARENA-NESTED-ARRAY-RELEASE-UNSUPPORTED-01` guard no longer exists in
    // the shipping binary). The fail-closed property being pinned is unchanged:
    // no artifact, and the refusal names the lowering gap.
    assert!(
        arena.text.contains("AO-ARENA-ARRAY-LITERAL-DESTINATION"),
        "C5: Arena must explain the exact lowering capability gap: {}",
        arena.text
    );

    // A local alias must not erase the nested-literal origin and bypass C5.
    let alias = compile(NESTED_ALIAS_RELEASE, "b22_05_alias_arena.sha", true, false);
    assert!(
        !alias.artifact().exists(),
        "C5: alias must not bypass the Arena nested-literal release guard: {}",
        alias.text
    );
    assert!(
        alias.text.contains("AO-ARENA-ARRAY-LITERAL-DESTINATION"),
        "C5: alias refusal must retain the stable capability-gap tag: {}",
        alias.text
    );
}

#[test]
fn b22_06_cloned_push_payload_is_covered_by_the_recursive_release_ir() {
    for arena in [false, true] {
        let compiled = compile(PUSH_RELEASE, "b22_06.sha", arena, true);
        assert_accept(&compiled, arena, "C6");
        assert_recursive_release(&compiled.ir, arena);
        assert_eq!(
            release_drop_body(&compiled.ir)
                .matches("call void @shahin_array_free(")
                .count(),
            1,
            "{}: the clone owned by the outer array must be destroyed",
            route(arena)
        );
    }
}

#[test]
fn b22_07_primitive_ir_is_unchanged_and_2d_stays_outside_the_hook() {
    for arena in [false, true] {
        let primitive = compile(PRIMITIVE_RELEASE, "b22_07_primitive.sha", arena, true);
        assert_accept(&primitive, arena, "C7 primitive");
        let body = main_body(&primitive.ir);
        assert!(!body.contains("b22_release_"));
        assert!(!body.contains("shahin_array_length("));
        assert!(!body.contains("shahin_array_element_ptr("));
        assert!(!body.contains("call void @shahin_free("));
        assert_eq!(body.matches("call void @shahin_array_free(").count(), 1);
        assert_no_free_with_drop(&primitive.ir, arena);

        let array2d = compile(ARRAY2D_RELEASE, "b22_07_2d.sha", arena, true);
        assert_accept(&array2d, arena, "C7 2D");
        let body = main_body(&array2d.ir);
        assert!(body.contains("@shahin_array2d_free("));
        assert!(!body.contains("@shahin_array_free("));
        assert!(!body.contains("b22_release_"));
        assert_no_free_with_drop(&array2d.ir, arena);
    }
}

fn release_only_function(argument: Operand) -> MirFunction {
    let ty = make_compiler_type_id(0);
    let mut mir = MirFunction::new();
    for _ in 0..2 {
        mir.add_local(ty, Mutability::Mutable, None);
    }
    mir.add_block();
    mir.add_block();
    mir.param_count = 0;
    mir.blocks[0].terminator = Terminator::Call {
        func: Operand::Constant(ty, Constant::String("shahin_array_free".into())),
        args: vec![argument],
        destination: None,
        target: 1,
        unwind: 1,
        return_type: Some(ty),
    };
    mir.blocks[1].terminator = Terminator::Return { value: None };
    mir
}

fn b22_gate_input() -> OwnershipInput {
    OwnershipInput {
        type_props: TypePropertyMap::new(),
        receiver_kinds: HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(CanonicalBorrowTable::default()),
        canonical_move: Some(CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        }),
    }
}

#[test]
fn b22_08_projected_release_remains_an_evidence_gap_with_no_artifact() {
    // Addendum A2: the source indexed read is materialized by Legacy lowering
    // into simple local 1 (Str), so its actual end-to-end refusal is the
    // existing nested-base element evidence gap, not OGA-RELEASE-UNMODELED.
    let legacy = compile(PROJECTED_RELEASE, "b22_08_legacy.sha", false, false);
    assert_eq!(
        legacy.code, 2,
        "Legacy projected release must be Unavailable (actual={}): {}",
        legacy.code, legacy.text
    );
    assert!(
        legacy.text.contains("verdict=Unavailable"),
        "{}",
        legacy.text
    );
    assert!(
        legacy.text.contains("OGA-ELEMENT-EVIDENCE-GAP"),
        "C8 must retain the measured source-level gap, not relabel it: {}",
        legacy.text
    );
    assert!(!legacy.artifact().exists());

    let arena = compile(PROJECTED_RELEASE, "b22_08_arena.sha", true, false);
    assert_ne!(
        arena.code, 0,
        "Arena projected release must not compile: {}",
        arena.text
    );
    assert!(
        !arena.artifact().exists(),
        "Arena projected release emitted an artifact: {}",
        arena.text
    );

    // The release authority itself is proved separately at MIR shape level:
    // neither a projected Copy nor a Move may become a new canonical release.
    let ty = make_compiler_type_id(0);
    let projected = release_only_function(Operand::Copy(
        ty,
        Place::Local {
            local: 0,
            projection: vec![Projection::Field(0)],
        },
    ));
    let moved = release_only_function(Operand::Move(ty, Place::local_only(0)));

    for (label, mir) in [("projected", projected), ("move", moved)] {
        let report = OwnershipForward::new(b22_gate_input()).evaluate(std::slice::from_ref(&mir));
        let obligation = report
            .obligations
            .iter()
            .find(|item| item.code == OGA_ELEMENT_BORROW_CONFLICT)
            .expect("the release-bearing function must emit the element obligation");
        assert_eq!(
            obligation.status,
            ObligationStatus::Unavailable,
            "C8: a {label} release operand is an evidence gap: {}",
            obligation.reason
        );
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.code == OGA_RELEASE_UNMODELED),
            "C8: the {label} shape must name OGA-RELEASE-UNMODELED: {:?}",
            report.diagnostics
        );
        assert!(
            obligation
                .reason
                .contains("release candidates=1 validated=0 unavailable=1 violations=0"),
            "C8: the {label} release counters changed: {}",
            obligation.reason
        );
    }
}

#[test]
fn b22_09_use_after_release_and_double_release_remain_rejected() {
    for (source, name) in [
        (READ_AFTER_RELEASE, "b22_09_read.sha"),
        (DOUBLE_RELEASE, "b22_09_double.sha"),
    ] {
        for arena in [false, true] {
            let compiled = compile(source, name, arena, false);
            assert_eq!(
                compiled.code,
                1,
                "{} {}: {}",
                name,
                route(arena),
                compiled.text
            );
            assert!(
                compiled.text.contains("verdict=Reject"),
                "{}",
                compiled.text
            );
            assert!(compiled.text.contains("OGA-UAM-USE"), "{}", compiled.text);
            assert!(
                !compiled.artifact().exists(),
                "{} emitted an artifact",
                name
            );
        }
    }
}

#[test]
fn b22_10_no_free_with_drop_and_canonical_release_counters_are_unchanged() {
    for source in [STR_RELEASE, EMPTY_RELEASE, STRUCT_RELEASE, ALIAS_RELEASE] {
        for arena in [false, true] {
            let compiled = compile(source, "b22_10.sha", arena, true);
            assert_accept(&compiled, arena, "C10");
            assert_no_free_with_drop(&compiled.ir, arena);
            assert!(
                compiled
                    .text
                    .contains("release candidates=1 validated=1 unavailable=0 violations=0"),
                "{}: canonical release counters changed: {}",
                route(arena),
                compiled.text
            );
        }
    }
}

#[test]
#[ignore = "requires bundled Windows LLVM/w64devkit; run explicitly"]
fn b22_runtime_witness_tracked_allocations_return_to_zero() {
    let (llvm, w64, path) = toolchain();
    let cases: &[(&str, &str, &[bool])] = &[
        ("string", STR_RELEASE, &[false, true]),
        ("empty", EMPTY_RELEASE, &[false, true]),
        ("struct", STRUCT_RELEASE, &[false, true]),
        ("alias", ALIAS_RELEASE, &[false, true]),
        ("nested", NESTED_RELEASE, &[false]),
        ("push", PUSH_RELEASE, &[false]),
        ("push_then_read_original", PUSH_THEN_READ_ORIGINAL, &[false]),
    ];

    for (name, source, routes) in cases {
        for &arena in *routes {
            let dir = tempfile::tempdir().expect("runtime witness workspace");
            let work = dir.path();
            let source_path = work.join("input.sha");
            fs::write(&source_path, source).expect("write runtime source");
            let mut compiler = Command::new(env!("CARGO_BIN_EXE_shahin"));
            compiler
                .arg(&source_path)
                .current_dir(work)
                .env("PATH", &path)
                .env("SHAHIN_LLVM_PREFIX", &llvm)
                .env("SHAHIN_W64DEVKIT", &w64)
                .env("TEMP", work)
                .env("TMP", work)
                .env("TMPDIR", work);
            if arena {
                compiler.arg("--arena");
            }
            let built: Output = compiler.output().expect("compile runtime witness");
            assert!(
                built.status.success(),
                "runtime {name} {}: {}",
                route(arena),
                String::from_utf8_lossy(&built.stderr)
            );
            assert!(work.join("output.exe.obj").exists());
            assert!(work.join("output.exe_runtime.obj").exists());

            fs::write(
                work.join("driver.c"),
                r#"#include <stdint.h>
#include <stdio.h>
extern int64_t shahin_main(void);
extern int64_t shahin_get_allocated_memory(void);
int main(void) {
    int64_t before = shahin_get_allocated_memory();
    int64_t result = shahin_main();
    int64_t after = shahin_get_allocated_memory();
    printf("MEM before=%lld result=%lld after=%lld\n",
           (long long)before, (long long)result, (long long)after);
    return result == 0 ? 0 : 2;
}
"#,
            )
            .expect("write independent driver");
            run_tool(
                &w64.join("bin").join("objcopy.exe"),
                &[
                    OsStr::new("--redefine-sym=main=generated_main"),
                    OsStr::new("output.exe.obj"),
                    OsStr::new("probe.obj"),
                ],
                work,
                &path,
            );
            run_tool(
                &w64.join("bin").join("gcc.exe"),
                &[
                    OsStr::new("driver.c"),
                    OsStr::new("probe.obj"),
                    OsStr::new("output.exe_runtime.obj"),
                    OsStr::new("-Wl,--defsym,__chkstk=___chkstk_ms"),
                    OsStr::new("-lm"),
                    OsStr::new("-o"),
                    OsStr::new("memory.exe"),
                ],
                work,
                &path,
            );
            let measured = Command::new(work.join("memory.exe"))
                .current_dir(work)
                .output()
                .expect("run allocation witness");
            assert!(
                measured.status.success(),
                "runtime {name} {} failed",
                route(arena)
            );
            let stdout = String::from_utf8_lossy(&measured.stdout).replace("\r\n", "\n");
            let expected = "MEM before=0 result=0 after=0\n";
            if *name == "push_then_read_original" {
                assert!(
                    stdout.starts_with(&format!("أ\n{expected}")),
                    "runtime {name}: {stdout}"
                );
            } else {
                assert_eq!(
                    stdout,
                    expected,
                    "runtime {name} {}: {stdout}",
                    route(arena)
                );
            }
            println!("B22 runtime {name} {}: {}", route(arena), stdout.trim());
        }
    }
}
