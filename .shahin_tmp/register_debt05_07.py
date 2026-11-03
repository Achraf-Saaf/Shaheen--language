# -*- coding: utf-8 -*-
"""Register DEBT-E2E-05/06/07 in the sweep doc, from the measurements just taken."""
import io

P = r"A:\wtd\wtd\docs\compiler\AO-E2E-SWEEP-01.md"
text = io.open(P, encoding="utf-8").read()

anchor = "## 5. First slice record"
assert text.count(anchor) == 1

block = """**DEBT-E2E-05 — the arena path gives a semantic error neither a code nor a position. Found while
measuring what the IDE could decorate, not from a sweep run.**
The probe program is `دالة الرئيسي() { اطبع(كلب) اطبع(كلب2) أرجع 0 }` — one undefined name used on
line 2 and line 3 — run on both paths against `target/debug/shahin.exe` (MSVC, relinked 13:22) in a
scratch CWD:

| path | what the log carries about the error | exit |
|---|---|---|
| legacy | `[errorE20001] المتغير 'كلب' غير معرّف` followed by `--> p.sha:1:1`, once per error | 1 |
| arena | `- متغير غير معرّف: كلب` under an `════` banner — no code, no position, twice | 1 |

Both exit 1, so the IDE's run path stays safe: a rejected program is never reported as a completed
one. What is missing is the only two fields a problems panel can consume — a classifier to group
and rank duplicates, and a location to draw the mark at. `src/main.rs:1114` is the arena block that
prints the bullets; `[errorE20001]` comes from the legacy branch. This is what the IDE's
`--check --json` ask is for: not prettier output, the two missing fields.

Context so the line counts are not misread: the probe ran with the stdlib absent from the scratch
CWD, so the arena log also carries several hundred `[UNSUPPORTED: new engine does not extract this
fact]` lines. That is the stdlib authority track, not a new defect, and the IDE stages the stdlib
before it runs.

**DEBT-E2E-06 — the position the legacy path prints is a constant, not a location.**
The two errors above are on line 2 (tenth character) and line 3. Both are reported as
`--> p.sha:1:1`. So the coordinate is rustc-shaped and parseable, and it is a fallback: a default
value standing where a span the compiler never recorded should be. An IDE that decorated from it
would put every error on the first character of the file and the user would read that as a claim
about their code — which is why this is registered as a defect rather than a nicety. A wrong
position is worse than an honest absence, and it is machine-readable, so it will be consumed.

**DEBT-E2E-07 — the compiler's own message templates are double-encoded in 124 of the 2,683 lines
of `src/main.rs`.**
A byte scan for the re-encoding signature (`\xc3\x98\xc2…`: UTF-8 Arabic encoded a second time)
counts 124 lines in `src/main.rs`, 1 in `src/bin/check_chars.rs`, 1 in
`src/bin/check_sha_chars.rs`, and none in any other file under `src/`. Two of them are on the path
the IDE uses by default: `src/main.rs:1114` prints the arena error banner and `src/main.rs:1396`
the `--force` hint, and both reach the compiler pane as `â\x9d\x9c Ø£Ø·Ø§Ø¡…` instead of Arabic.
The IDE detects this and says so (`looks_mojibake`, and a warning attached to a failed run whose
log is mis-encoded — `shahin_ide/src-tauri/src/lib.rs`), but it cannot repair text that arrived
already broken. `src/main.rs` was edited at 15:42 while this was measured, so the file is owned
elsewhere and nothing was changed here.

"""

text = text.replace(anchor, block + anchor, 1)
io.open(P, "w", encoding="utf-8", newline="\n").write(text)
print("registered 3 entries; doc lines now", text.count("\n") + 1)
