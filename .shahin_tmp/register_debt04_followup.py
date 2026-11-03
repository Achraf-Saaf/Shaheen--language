import io, os

P = r"A:\wtd\wtd\docs\compiler\AO-E2E-SWEEP-01.md"
lines = io.open(P, encoding="utf-8").read().split("\n")

anchor = "says the wrong printer was chosen."
idx = [i for i, l in enumerate(lines) if anchor in l]
assert len(idx) == 1, idx
i = idx[0]
assert lines[i].rstrip().endswith("."), repr(lines[i][-40:])

new = """
**Follow-up measurement, same day.** The same program was run again on the three already-built
binaries — no compiler build, only the executables — after an aborted first attempt whose flag
list was malformed:

| binary | legacy | arena |
|---|---|---|
| `target/debug/shahin.exe` (MSVC, relinked 13:22:27) | `IDE-LIVE-OK` | `IDE-LIVE-OK` |
| `target/x86_64-pc-windows-gnu/debug/shahin.exe` (09:33:02) | `IDE-LIVE-OK` | `2169363659904` |
| `target/release/shahin.exe` (Oct 21, 12:51) | `IDE-LIVE-OK` | exit 1, no `output.exe`, `[DEBUG] Monomorphization loop: 0 required_instantiations` |

So the defect does not reproduce on the current debug build: the arena path prints the literal.
The 10:48 MSVC build that the IDE's live test hit no longer exists — it was replaced at 13:22 —
and the GNU build from 09:33 still shows the address, so this is a build-version difference, not
a flake and not ASLR luck.

What changed is **not attributable and not measured**. `src/arena_to_mir.rs` and `src/main.rs`
were edited again at 15:35 and 15:42, after that 13:22 link, and `src/semantic_arena.rs` has not
been touched since 07:14. The guard itself is unchanged in shape — it moved to
`src/arena_to_mir.rs:5659` and is still `semantic.type_of(arguments[0]).map_or(false, …)`, still
falling back to `crate::ast_to_mir::get_c_runtime_name` when the argument is not classified
displayable. If the current build is fixed, the change landed where `type_of` answers `Str` for a
string literal rather than in the guard. Confirming that needs a compiler build, which was not
run: the ownership team is editing those files now, and a build locks `target/` and overwrites
the binary the IDE's live tests use.

Status: **not promoted.** The IDE's live run test stays on the text-display keyword so it never
depends on which build happens to be on disk. Unrelated to this defect and recorded here
so it is not chased: the boolean case in the argument-kind matrix exits 1 on both paths because
the spelling used was a guess of mine, not because the language rejects a boolean print.
""".split("\n")

lines[i + 1:i + 1] = new
io.open(P, "w", encoding="utf-8", newline="\n").write("\n".join(lines))
print("spliced after line", i + 1, "->", len(new), "lines")
