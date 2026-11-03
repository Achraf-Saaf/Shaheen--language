/// What the compiler said about the user's program, extracted from its log.
///
/// There is no analysis call to make: the CLI has no `--check`, no `--json` and
/// no stage that stops before running (measured against `src/main.rs`'s argument
/// loop), and the crate cannot be linked into the IDE without inheriting the
/// compiler's stub-CRT link flags. So the log is the only surface, and these
/// rules describe the shapes that log actually contains — captured in
/// `tests/fixtures/legacy_e20001.log` and `tests/fixtures/arena_error_block.log`.
///
/// The rule that shapes everything else: **a position is never invented.**
/// This compiler prints `--> file:1:1` for every error it reports, whatever line
/// the error is on (two errors on lines 2 and 3 both came back as `1:1`, which
/// is registered as DEBT-E2E-06). Showing "line 1" for an error on line 2 would
/// be the IDE making a claim about the user's code that the compiler never
/// earned, so such coordinates are marked as the fallback they are and the
/// editor must not draw a mark from them. The arena path prints no coordinate at
/// all, and no code either (DEBT-E2E-05); its messages are still worth showing,
/// with the absence stated rather than papered over.
#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
struct Problem {
    /// The compiler's own classifier, e.g. `E20001`. `None` whenever the log
    /// gave none — that is the arena path, not a parsing miss.
    code: Option<String>,
    /// The compiler's words, byte for byte, Arabic included. The IDE does not
    /// translate them and does not repair mojibake it cannot repair.
    message: String,
    /// `error` or `warning`. Arena bullets have no severity in the log; they
    /// appear under a banner that fails the run, so they are `error`.
    severity: &'static str,
    /// The reported coordinate, kept as separate fields so the UI can say
    /// "no position" without guessing from a placeholder.
    line: Option<usize>,
    column: Option<usize>,
    /// True when the only coordinate was the compiler's `1:1` fallback.
    position_is_fallback: bool,
    /// Which log shape this came from: `report-line`, `arena-block` or `gate`.
    origin: &'static str,
    /// How many times the same words appeared; the log repeats itself and a
    /// panel that listed each repeat separately would bury the first one.
    occurrences: usize,
}

/// The extraction result, including what the extraction could not do.
#[derive(serde::Serialize, Clone, Debug)]
struct Diagnostics {
    problems: Vec<Problem>,
    /// Whether the log contained a diagnostic block this code understands.
    /// When the run failed and this is `false`, the honest statement is "no
    /// diagnostics could be read from the log" — not "the program is clean".
    recognised: bool,
    /// Lines about the compiler's own library-authority work
    /// (`[UNSUPPORTED: …]`, `[UNCLASSIFIED: …]`, `[GATE-DIAG] …`). They are
    /// counted and left out of the list on purpose: several hundred of them
    /// would hide the one line that describes the user's mistake, and they
    /// describe the compiler's build, not the program.
    internal_noise: usize,
}

fn parse_coordinate(line: &str) -> Option<(usize, usize)> {
    let rest = line.trim().strip_prefix("-->")?
        .split_whitespace()
        .last()?;
    let parts: Vec<&str> = rest.rsplitn(3, ':').collect();
    if parts.len() != 3 {
        return None;
    }
    let column = parts[0].parse::<usize>().ok()?;
    let line_number = parts[1].parse::<usize>().ok()?;
    if line_number == 0 || column == 0 {
        return None;
    }
    Some((line_number, column))
}

/// Split `[errorE20001] text` into its severity, code and message.
///
/// The code is whatever follows the severity word inside the brackets, which is
/// how this compiler writes them (`[errorE20001]`, no separator). An empty
/// remainder is `None` rather than a fabricated code.
fn parse_bracket_diagnostic(token: &str) -> Option<(&'static str, Option<String>, String)> {
    let inner_end = token.find(']')?;
    let inner = &token[1..inner_end];
    let (severity, prefix) = if inner.starts_with("error") {
        ("error", "error")
    } else if inner.starts_with("warn") {
        ("warning", "warn")
    } else {
        return None;
    };
    let code = inner[prefix.len()..].trim();
    let message = token[inner_end + 1..].trim().to_string();
    Some((severity, if code.is_empty() { None } else { Some(code.to_string()) }, message))
}

/// Pull the `key=value` fields out of a gate line like
/// `[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed reason=…`.
fn gate_fields(body: &str) -> Vec<(String, String)> {
    body.split_whitespace()
        .filter_map(|piece| {
            let (key, value) = piece.split_once('=')?;
            if key.is_empty() || value.is_empty() {
                return None;
            }
            Some((key.to_string(), value.to_string()))
        })
        .collect()
}

/// Extract the user's problems from the compiler's log.
///
/// Deliberately line-based and deliberately conservative: anything this does
/// not recognise leaves `recognised` false, so an empty list never reads as
/// "no problems" unless the log really did report none.
fn extract_problems(log: &str) -> Diagnostics {
    let lines: Vec<&str> = log.split('\n').collect();
    let mut problems: Vec<Problem> = Vec::new();
    let mut recognised = false;
    let mut internal_noise = 0usize;

    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();

        if trimmed.starts_with("[UNSUPPORTED")
            || trimmed.starts_with("[UNCLASSIFIED")
            || trimmed.starts_with("[GATE-DIAG]")
        {
            internal_noise += 1;
            i += 1;
            continue;
        }

        // Legacy report line: `[errorE20001] …` / `[warnE…] …`, followed on the
        // next line by `--> file:line:col` in every log captured so far.
        if let Some((severity, code, message)) = parse_bracket_diagnostic(trimmed) {
            if message.is_empty() {
                i += 1;
                continue;
            }
            recognised = true;
            let mut coordinate = None;
            let mut j = i + 1;
            while j < lines.len() && j <= i + 3 {
                let next = lines[j].trim_start();
                if next.starts_with("-->") {
                    coordinate = parse_coordinate(next);
                    break;
                }
                if next.starts_with('[') || next.starts_with("══") {
                    break;
                }
                j += 1;
            }
            let (line_number, column) = match coordinate {
                Some(pair) => (Some(pair.0), Some(pair.1)),
                None => (None, None),
            };
            problems.push(Problem {
                code,
                message,
                severity,
                line: line_number,
                column,
                position_is_fallback: line_number == Some(1) && column == Some(1),
                origin: "report-line",
                occurrences: 1,
            });
            i += 1;
            continue;
        }

        // Ownership gate rejection: `[GATE-OBL] code=… name=… status=Failed …`.
        if let Some(body) = trimmed.strip_prefix("[GATE-OBL]") {
            let fields = gate_fields(body);
            let failed = fields
                .iter()
                .find(|(key, _)| key == "status")
                .map(|(_, value)| value == "Failed")
                .unwrap_or(true);
            if !failed {
                internal_noise += 1;
                i += 1;
                continue;
            }
            recognised = true;
            let code = fields
                .iter()
                .find(|(key, _)| key == "code")
                .map(|(_, value)| value.clone());
            problems.push(Problem {
                code,
                message: body.trim().to_string(),
                severity: "error",
                line: None,
                column: None,
                position_is_fallback: false,
                origin: "gate",
                occurrences: 1,
            });
            i += 1;
            continue;
        }

        // Arena error block: the ASCII tail of the banner survives whatever
        // happened to its Arabic, so the anchor is `(Arena` plus a colon and not
        // the words around it. Its bullets run until the first non-bullet line.
        if trimmed.contains("(Arena") && trimmed.trim_end().ends_with(':') {
            recognised = true;
            let mut j = i + 1;
            while j < lines.len() {
                let bullet = lines[j].trim_start();
                let Some(text) = bullet.strip_prefix("- ") else { break };
                let text = text.trim();
                if text.is_empty() || looks_mojibake(text) {
                    // A garbled bullet is the compiler's own template, not a
                    // statement about this program.
                    internal_noise += 1;
                } else {
                    problems.push(Problem {
                        code: None,
                        message: text.to_string(),
                        severity: "error",
                        line: None,
                        column: None,
                        position_is_fallback: false,
                        origin: "arena-block",
                        occurrences: 1,
                    });
                }
                j += 1;
            }
            i = j;
            continue;
        }

        i += 1;
    }

    // Collapse repeats without losing the count.
    let mut merged: Vec<Problem> = Vec::with_capacity(problems.len());
    for problem in problems {
        if let Some(existing) = merged.iter_mut().find(|existing| {
            existing.code == problem.code
                && existing.message == problem.message
                && existing.severity == problem.severity
                && existing.origin == problem.origin
        }) {
            existing.occurrences += 1;
        } else {
            merged.push(problem);
        }
    }

    Diagnostics {
        problems: merged,
        recognised,
        internal_noise,
    }
}