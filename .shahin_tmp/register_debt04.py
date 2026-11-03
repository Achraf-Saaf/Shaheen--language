import io

path = r"A:\wtd\wtd\docs\compiler\AO-E2E-SWEEP-01.md"
s = io.open(path, encoding="utf-8").read()

anchor = "## 5. First slice record"
assert s.count(anchor) == 1, s.count(anchor)

entry = """**DEBT-E2E-04 — on the arena path the generic display keyword prints the address of a string
literal, with exit 0 and no diagnostic. Found by the IDE's live run test, not by the sweep.**

`دالة الرئيسي() { اطبع("IDE-LIVE-OK") أرجع 0 }`, driven through the real binary twice on
2026-11-03 (MSVC debug built 10:48 and GNU debug built 09:33 — same result on both):

| path | what landed between the delimiters |
|---|---|
| legacy (no `--arena`) | `IDE-LIVE-OK` |
| arena (`--arena`, the IDE default) | `1879515888832` — and a different number every run |

Both runs exit 0. Running the produced `output.exe` by hand confirms it: the same program
prints `2313502991424`, then `2407065068608` — an ASLR'd heap address, not a value the program
computed. The IR says so directly:

```
%strdup_arg_1 = call i8* @shahin_strdup(i8* %str_arg_1)
call void @print_i64(i8* %strdup_arg_1)
```

`is_generic_display_name` (AO-ARENA-GENERIC-PRINT-01) exists precisely to stop this: the arena
is meant to emit the `Constant::Int(-1)` sentinel and let the IR backend choose the printer from
the argument's resolved type. The guard at `src/arena_to_mir.rs:5439` only does that when
`semantic.type_of(arguments[0])` answers a `ShahinType` that `is_displayable_primitive` accepts;
otherwise it falls back to the frozen name table, which pins the display keyword to the numeric
printer whatever the argument is. So the observable defect is that the guard does not classify a
string-literal argument as displayable. **Why `type_of` does not answer `Str` at that call site
is not measured yet** — establishing it needs a trace inside the compiler build, which is the
next step and is deliberately not guessed here.

`اطبع_نص` is unaffected: it names its own runtime function and prints the text on both paths,
which is what the IDE's live test now uses so the test cannot be mistaken for depending on this
defect. The severity is what makes it worth the build: a user writing the generic keyword gets a
number, `exit=0`, and nothing in the log says the wrong printer was chosen.

"""

io.open(path, "w", encoding="utf-8", newline="").write(s.replace(anchor, entry + anchor))
print("registered DEBT-E2E-04")
