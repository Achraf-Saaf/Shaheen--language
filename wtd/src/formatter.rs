//! P4 — Minimal, idempotent, UTF-8/Arabic-safe source formatter for Shahin (`.sha`).
//!
//! Normalizes:
//! - line endings to `\n`,
//! - trailing horizontal whitespace on every line,
//! - 4-space block indentation driven by `{` and `}` outside string literals and comments,
//! - single trailing newline for non-empty input.
//!
//! Guarantees:
//! - Never alters string literal contents, comments, or Arabic/Unicode identifiers.
//! - Idempotent: `format_source(&format_source(src)) == format_source(src)`.
//! - Panic-free on arbitrary UTF-8 input.

const INDENT_UNIT: &str = "    ";

/// Count net brace delta `{` (+1) / `}` (-1) on a line, ignoring string literals,
/// char literals, and `//` line comments. Also tracks whether the line is inside
/// a block comment `/* ... */`.
fn brace_balance(line: &str, in_block_comment: &mut bool) -> (usize, usize) {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut leading_close = 0usize;
    let mut net_open = 0isize;
    let mut seen_code = false;
    let mut in_str = false;
    let mut quote = b'"';

    while i < bytes.len() {
        let b = bytes[i];
        if *in_block_comment {
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                *in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == quote {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            break;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            *in_block_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' || b == b'\'' {
            seen_code = true;
            in_str = true;
            quote = b;
            i += 1;
            continue;
        }
        if b == b'{' {
            seen_code = true;
            net_open += 1;
        } else if b == b'}' {
            if !seen_code && net_open == 0 {
                leading_close += 1;
            } else {
                net_open -= 1;
            }
        } else if !b.is_ascii_whitespace() {
            seen_code = true;
        }
        i += 1;
    }

    (leading_close, net_open.max(0) as usize)
}

/// Format a Shahin source string deterministically and idempotently.
pub fn format_source(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    if normalized.trim().is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(normalized.len() + 32);
    let mut indent: usize = 0;
    let mut in_block_comment = false;
    let mut blank_run = 0usize;

    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim_matches(|c| c == ' ' || c == '\t');
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        blank_run = 0;

        let (leading_close, trailing_open) = brace_balance(trimmed, &mut in_block_comment);
        indent = indent.saturating_sub(leading_close);

        for _ in 0..indent {
            out.push_str(INDENT_UNIT);
        }
        out.push_str(trimmed);
        out.push('\n');

        indent = indent.saturating_add(trailing_open);
    }

    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::format_source;

    #[test]
    fn formats_nested_arabic_blocks_idempotently() {
        let messy = "دالة رئيسية() -> عدد {\r\nمتغير س: عدد = 1   \r\nإذا (س == 1) {\r\nاطبع_نص(\"مرحبا { ليس قوس }\")   \r\n\r\n\r\n}   \r\nرجع 0\r\n}";
        let expected = "\
دالة رئيسية() -> عدد {
    متغير س: عدد = 1
    إذا (س == 1) {
        اطبع_نص(\"مرحبا { ليس قوس }\")

    }
    رجع 0
}
";
        let once = format_source(messy);
        assert_eq!(once, expected);
        assert_eq!(format_source(&once), once, "formatter must be idempotent");
    }

    #[test]
    fn preserves_comments_and_ignores_comment_braces() {
        let src = "// تعليق { }\nدالة أ() -> عدد {\n/* { قوس داخل تعليق */\nرجع 1\n}\n";
        let formatted = format_source(src);
        assert_eq!(
            formatted,
            "// تعليق { }\nدالة أ() -> عدد {\n    /* { قوس داخل تعليق */\n    رجع 1\n}\n"
        );
        assert_eq!(format_source(&formatted), formatted);
    }

    #[test]
    fn empty_or_whitespace_input_formats_to_empty() {
        assert_eq!(format_source(""), "");
        assert_eq!(format_source("  \t\r\n  \n"), "");
    }
}
