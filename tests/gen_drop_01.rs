//! GEN-DROP-01: generic specialization must preserve the declared/inferred return contract
//! and must not turn a void generic call into an owning phantom result in its caller.

use std::fs;
use std::hash::{Hash, Hasher};
use std::process::{Command, Output};

fn run_arena(source: &str) -> (Output, String) {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("shahin-gen-drop-01-{}", std::process::id()));
    fs::create_dir_all(&work).expect("create isolated GEN-DROP-01 directory");
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let source_path = work.join(format!("case-{:016x}.sha", hasher.finish()));
    fs::write(&source_path, source).expect("write GEN-DROP-01 fixture");

    let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&source_path)
        .args([
            "--arena",
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ])
        .current_dir(&root)
        .output()
        .expect("run Arena compiler for GEN-DROP-01");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, text)
}

#[test]
fn generic_void_call_does_not_create_phantom_owned_return_and_specialization_drops_value() {
    let source = r#"
دالة استهلاك<ت>(قيمة: ت) {
    متغير محلي = قيمة
}
دالة main() {
    استهلاك::<نص>("generic-owned-value")
}
"#;

    let (output, text) = run_arena(source);
    assert!(
        output.status.success(),
        "a void generic call with a moved owned parameter must pass the Arena ownership gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "expected an Accept verdict:\n{text}"
    );
    assert!(
        text.contains("drop_sites_checked=1"),
        "the concrete Str specialization must carry one checked Drop site:\n{text}"
    );
    assert!(
        text.contains("[GATE-REC-DROP] fn=Some(\"استهلاك__ns\")"),
        "the specialized generic body must emit its concrete Drop record:\n{text}"
    );
    assert!(
        !text.contains("OGA-DROP-MISSING-DROP"),
        "a void call must not create an orphaned owning result local in main:\n{text}"
    );
}

#[test]
fn unannotated_generic_identity_preserves_the_concrete_return_and_drops_at_caller() {
    let source = r#"
دالة الهوية<ت>(قيمة: ت) {
    ارجع قيمة
}
دالة main() {
    متغير نتيجة = الهوية::<نص>("generic-return-value")
}
"#;

    let (output, text) = run_arena(source);
    assert!(
        output.status.success(),
        "an unannotated generic identity must resolve its returned TypeVar and pass the ownership gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "expected an Accept verdict:\n{text}"
    );
    assert!(
        text.contains("[GATE-REC-DROP] fn=Some(\"shahin_main\")"),
        "the concrete returned Str must be dropped by its caller at scope exit:\n{text}"
    );
    assert!(
        text.contains("[GATE-REC-MOVE] fn=Some(\"الهويه__ns\")"),
        "the generic identity must move the returned parameter out of the callee:\n{text}"
    );
    assert!(
        !text.contains("OGA-DROP-MISSING-DROP"),
        "the returned value must have exactly one owner and a verified Drop site:\n{text}"
    );
}

#[test]
fn optional_copy_payload_does_not_receive_a_spurious_drop() {
    let source = r#"
دالة بعض_عدد() -> خيار<عدد> {
    ارجع بعض(42)
}
دالة main() {
    متغير قيمة = بعض_عدد()
}
"#;

    let (output, text) = run_arena(source);
    assert!(
        output.status.success(),
        "Optional<Number> must pass the Arena ownership gate without a heap Drop:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "expected an Accept verdict:\n{text}"
    );
    assert!(
        text.contains("drop_sites_checked=0"),
        "a Copy-only optional payload must not acquire a destructor site:\n{text}"
    );
    assert!(
        !text.contains("[GATE-REC-DROP]"),
        "no Drop record is correct for Optional<Number>:\n{text}"
    );
}

#[test]
fn optional_owned_payload_is_dropped_by_the_caller() {
    let source = r#"
دالة بعض_نص() -> خيار<نص> {
    ارجع بعض("owned-optional-text")
}
دالة main() {
    متغير قيمة = بعض_نص()
}
"#;

    let (output, text) = run_arena(source);
    assert!(
        output.status.success(),
        "Optional<Str> must pass the Arena ownership gate with one concrete Drop:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "expected an Accept verdict:\n{text}"
    );
    assert!(
        text.contains("drop_sites_checked=1"),
        "the owned optional payload must produce one checked Drop site:\n{text}"
    );
    assert!(
        text.contains("[GATE-REC-DROP] fn=Some(\"shahin_main\")"),
        "the caller must destroy the returned optional owner at scope exit:\n{text}"
    );
    assert!(
        !text.contains("OGA-DROP-MISSING-DROP"),
        "Optional<Str> must not leak its owned payload:\n{text}"
    );
}
