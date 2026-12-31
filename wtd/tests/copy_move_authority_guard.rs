//! Copy/Move authority guard.
//!
//! Copy/Move must have one source per path:
//! - Legacy front end: `SemanticAnalyzer::is_copy_for_move` ->
//!   `is_copy_field_inner` (this is the single predicate; it must never read
//!   arena type properties or an arena raw pointer, except the one marker
//!   registry lookup inside `implements_copy_marker`, which is an input to
//!   the predicate and not a second authority).
//! - Arena path: `SemanticArena` produces `type_prop_map`; `OwnershipPass`
//!   and `ownership_gate` consume the map that is injected into them.
//!
//! These tests scan the production sources (`src/`) so that a second
//! Copy/Move source cannot appear unnoticed.

use std::path::{Path, PathBuf};

const SEMANTIC_MOD: &str = "semantic/mod.rs";
const ARENA_TO_MIR: &str = "arena_to_mir.rs";

fn src_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn collect_rs(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir {:?}: {e}", dir));
    for entry in entries {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, base, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(base)
                .expect("path under src")
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {:?}: {e}", path));
            out.push((rel, text));
        }
    }
}

fn all_src() -> Vec<(String, String)> {
    let root = src_root();
    let mut out = Vec::new();
    collect_rs(&root, &root, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn read_raw(rel: &str) -> String {
    let path = src_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {:?}: {e}", path))
}

/// Remove comments and string/char literals so that documentation and
/// user-facing messages never satisfy or break a token check.
fn strip_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        // Line comment.
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment.
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < bytes.len() && depth > 0 {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Raw string: r"..." / r#"..."# / br#"..."#.
        let raw_start = if b == b'r' {
            Some(i)
        } else if b == b'b' && i + 1 < bytes.len() && bytes[i + 1] == b'r' {
            Some(i + 1)
        } else {
            None
        };
        if let Some(rs) = raw_start {
            let mut j = rs + 1;
            let mut hashes = 0usize;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                j += 1;
                loop {
                    if j >= bytes.len() {
                        break;
                    }
                    if bytes[j] == b'"' {
                        let mut k = j + 1;
                        let mut h = 0usize;
                        while k < bytes.len() && h < hashes && bytes[k] == b'#' {
                            h += 1;
                            k += 1;
                        }
                        if h == hashes {
                            j = k;
                            break;
                        }
                    }
                    if bytes[j] == b'\n' {
                        out.push('\n');
                    }
                    j += 1;
                }
                out.push(' ');
                i = j;
                continue;
            }
        }
        // Normal string literal.
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    b'\n' => {
                        out.push('\n');
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            out.push(' ');
            continue;
        }
        // Char literal (leave lifetimes alone).
        if b == b'\'' {
            let mut j = i + 1;
            if j < bytes.len() && bytes[j] == b'\\' {
                j += 1;
                if j + 1 < bytes.len() && bytes[j] == b'u' && bytes[j + 1] == b'{' {
                    j += 2;
                    while j < bytes.len() && bytes[j] != b'}' {
                        j += 1;
                    }
                    j += 1;
                } else {
                    j += 1;
                }
            } else {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'\'' {
                i = j + 1;
                out.push(' ');
                continue;
            }
            out.push('\'');
            i += 1;
            continue;
        }
        if b == b'\n' {
            out.push('\n');
            i += 1;
            continue;
        }
        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            let ch = src[i..].chars().next().expect("char boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn read_stripped(rel: &str) -> String {
    strip_comments_and_strings(&read_raw(rel))
}

/// True only when the text reads the `.is_copy` field, not a longer method
/// name such as `.is_copy_field_inner` or `.is_copy_for_move`.
fn has_is_copy_field(text: &str) -> bool {
    let mut rest = text;
    while let Some(pos) = rest.find(".is_copy") {
        let after = &rest[pos + ".is_copy".len()..];
        let next = after.chars().next();
        if !matches!(next, Some(c) if c.is_alphanumeric() || c == '_') {
            return true;
        }
        rest = after;
    }
    false
}

/// Extract the brace-balanced body of `fn <name>` from stripped source.
fn fn_body(stripped: &str, name: &str) -> Option<String> {
    let needle = format!("fn {}", name);
    let start = stripped.find(&needle)?;
    let after = start + needle.len();
    let brace_rel = stripped[after..].find('{')?;
    let open = after + brace_rel;
    let mut depth = 0i32;
    for (off, ch) in stripped[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(stripped[open..=open + off].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

#[test]
fn legacy_copy_predicate_does_not_read_arena_type_properties() {
    let src = read_stripped(SEMANTIC_MOD);

    let predicate = fn_body(&src, "is_copy_for_move")
        .expect("src/semantic/mod.rs must define is_copy_for_move");
    assert!(
        predicate.contains("is_copy_field_inner"),
        "is_copy_for_move must delegate to the one shared predicate is_copy_field_inner:\n{predicate}"
    );
    for bad in [
        "type_prop",
        "TypeProperties",
        "arena_for_analysis",
        "SemanticArena",
        "struct_has_copy_marker",
        "struct_implements_copy_marker",
        "*arena",
    ] {
        assert!(
            !predicate.contains(bad),
            "is_copy_for_move must not read {bad}; Copy/Move has one shared source:\n{predicate}"
        );
    }
    assert!(
        !has_is_copy_field(&predicate),
        "is_copy_for_move must not read props.is_copy; Copy/Move has one shared source:\n{predicate}"
    );

    let inner = fn_body(&src, "is_copy_field_inner")
        .expect("src/semantic/mod.rs must define is_copy_field_inner");
    for bad in [
        "type_prop",
        "TypeProperties",
        "arena_for_analysis",
        "SemanticArena",
        "struct_has_copy_marker",
        "struct_implements_copy_marker",
        "*arena",
    ] {
        assert!(
            !inner.contains(bad),
            "is_copy_field_inner must not read {bad}; Copy/Move has one shared source:\n{inner}"
        );
    }
    assert!(
        !has_is_copy_field(&inner),
        "is_copy_field_inner must not read props.is_copy; Copy/Move has one shared source:\n{inner}"
    );

    // The legacy front end may call the re-derive hook once after analysis,
    // but it must not read arena type properties anywhere.
    assert_eq!(
        src.matches("refresh_type_properties").count(),
        1,
        "src/semantic/mod.rs must call refresh_type_properties exactly once (after analysis)"
    );
    let without_refresh = src.replace("refresh_type_properties", "");
    for bad in ["type_prop", "TypeProperties"] {
        assert!(
            !without_refresh.contains(bad),
            "src/semantic/mod.rs must not read arena type properties ({bad}) to decide Copy/Move"
        );
    }
    assert!(
        !has_is_copy_field(&without_refresh),
        "src/semantic/mod.rs must not read props.is_copy to decide Copy/Move"
    );
}

#[test]
fn raw_arena_pointer_holder_and_marker_lookup_are_confined() {
    let mut new_holders = Vec::new();
    for (rel, raw) in all_src() {
        let src = strip_comments_and_strings(&raw);
        let has_raw_arena = src.contains("arena_for_analysis")
            || src.contains("*const SemanticArena")
            || src.contains("*mut SemanticArena")
            || src.contains("*const crate::semantic_arena::SemanticArena")
            || src.contains("*mut crate::semantic_arena::SemanticArena");
        if has_raw_arena && rel != SEMANTIC_MOD && rel != ARENA_TO_MIR {
            new_holders.push(rel);
        }
    }
    assert!(
        new_holders.is_empty(),
        "raw arena pointer must stay in src/semantic/mod.rs and src/arena_to_mir.rs; new holder(s): {:?}",
        new_holders
    );

    // The only raw-arena Copy lookup allowed is the marker input of the one
    // legacy predicate: `is_copy_field_inner` -> `implements_copy_marker`.
    let semantic = read_stripped(SEMANTIC_MOD);
    assert_eq!(
        semantic.matches("struct_has_copy_marker").count(),
        1,
        "src/semantic/mod.rs may read the arena copy marker only once, inside implements_copy_marker"
    );
    assert!(
        !semantic.contains("struct_implements_copy_marker"),
        "src/semantic/mod.rs must use the name lookup only inside implements_copy_marker"
    );
    let marker = fn_body(&semantic, "implements_copy_marker")
        .expect("src/semantic/mod.rs must define implements_copy_marker");
    assert!(
        marker.contains("struct_has_copy_marker"),
        "implements_copy_marker must hold the single arena marker lookup:\n{marker}"
    );
    let inner = fn_body(&semantic, "is_copy_field_inner").expect("is_copy_field_inner missing");
    assert!(
        inner.contains("implements_copy_marker("),
        "is_copy_field_inner must call implements_copy_marker:\n{inner}"
    );
    assert_eq!(
        semantic.matches("implements_copy_marker(").count(),
        2,
        "implements_copy_marker must be defined once and called only from is_copy_field_inner \
         (a second call site would be a second Copy/Move source)"
    );

    // Lowering may use drop facts and the Unresolved classify guard, but it
    // must not re-decide Copy/Move from arena type properties.
    let lowering = read_stripped(ARENA_TO_MIR);
    for bad in [
        "PropertyClass::Copy",
        "PropertyClass::Move",
        "struct_has_copy_marker",
        "struct_implements_copy_marker",
    ] {
        assert!(
            !lowering.contains(bad),
            "src/arena_to_mir.rs must not decide Copy/Move from arena state ({bad})"
        );
    }
    assert!(
        !has_is_copy_field(&lowering),
        "src/arena_to_mir.rs must not decide Copy/Move from arena type properties (.is_copy)"
    );
}

#[test]
fn arena_type_property_readers_are_allowlisted() {
    const TOKENS: &[&str] = &[
        "type_prop_map",
        "type_properties_of",
        "type_properties_for_kind",
        "TypeProperties",
        "struct_has_copy_marker",
        "struct_implements_copy_marker",
        "copy_marker_types",
    ];
    // Each allowed file has one documented role. A new file must not start
    // reading arena type properties without updating this list and the review
    // that comes with it.
    const ALLOWED: &[&str] = &[
        "semantic_arena.rs",     // producer and owner of type properties
        "ownership_pass.rs",     // arena ownership pass; consumes injected props
        "ownership_gate.rs",     // MIR gate; consumes injected props
        "ownership_context.rs",  // receives TypeProperties from the pass
        "type_properties.rs",    // property type and accessor definition
        "arena_to_mir.rs",       // lowering; only is_drop and Unresolved classify
        "main.rs",               // injects the map; [GATE-LOCAL] debug print
        "lsp/lint.rs",           // injects the map into OwnershipPass
        "ownership_guard.rs",    // injects the map into OwnershipPass
        "regression_harness.rs", // injects the map into OwnershipPass
        "semantic/mod.rs",       // legacy front end: marker lookup + refresh only
    ];

    let mut offenders = Vec::new();
    for (rel, raw) in all_src() {
        let src = strip_comments_and_strings(&raw);
        let hits: Vec<&str> = TOKENS.iter().copied().filter(|t| src.contains(t)).collect();
        if !hits.is_empty() && !ALLOWED.contains(&rel.as_str()) {
            offenders.push(format!("{rel}: {hits:?}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "new arena type-property reader(s) outside the Copy/Move authority allowlist: {:#?}",
        offenders
    );

    // Files that only inject the arena map into passes must not read Copy/Move
    // fields themselves.
    for plumbing in ["lsp/lint.rs", "ownership_guard.rs", "regression_harness.rs"] {
        let src = read_stripped(plumbing);
        for bad in [
            "PropertyClass::Copy",
            "PropertyClass::Move",
            "type_properties_of",
            "type_properties_for_kind",
            "struct_has_copy_marker",
        ] {
            assert!(
                !src.contains(bad),
                "{plumbing} only injects the arena map into OwnershipPass; it must not decide Copy/Move ({bad})"
            );
        }
        assert!(
            !has_is_copy_field(&src),
            "{plumbing} only injects the arena map into OwnershipPass; it must not decide Copy/Move (.is_copy)"
        );
    }

    // main.rs may read props only for the [GATE-LOCAL] observability line.
    let main_raw = read_raw("main.rs");
    let copy_lines: Vec<&str> = main_raw
        .lines()
        .filter(|line| has_is_copy_field(line))
        .collect();
    for line in &copy_lines {
        assert!(
            line.contains("[GATE-LOCAL]"),
            "main.rs must read props.is_copy only in the [GATE-LOCAL] debug line, found: {line}"
        );
    }
}
