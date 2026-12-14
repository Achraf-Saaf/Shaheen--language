# E1.11 IO — Contract + Attack Surface (Team 2)

Status: READY. No implementation yet.

## Current IO primitives in Shahin

| Primitive | Token | Status |
|---|---|---|
| ادخل (input from stdin) | Token::Input | Exists (parse_input_statement) |
| جرب / التقط / رم | Try/Catch/Throw | Exists (parser + syntax) |
| نتيجة (Result<T,E>) | Token::Type | Exists (E1.9) |
| File / Read / Write / Open / Close | — | DOES NOT EXIST |
| Path / Stream / Buffer | — | DOES NOT EXIST |
| extern (C FFI) | Token::Extern | Exists (keyword) |

## Proposed IO primitives for E1.11

### Layer 1 — File basics
- `افتح(المسار, الوضع)` → returns `ملف` (File handle)
- `اقرأ(الملف, التخزين)` → read bytes into buffer
- `اكتب(الملف, البيانات)` → write bytes
- `اغلق(الملف)` → close file
- `محو(المسار)` → delete file

### Layer 2 — Path
- `مسار(النص)` → construct Path from string
- Path normalization at OS boundary

### Layer 3 — Buffer
- `مخزن(الحجم)` → allocate buffer
- Buffer + Read/Write interaction

## Ownership model for IO resources

File handle is an OWNED resource:
- `ف = افتح(...)` → `ف` owns the file descriptor
- `اقرأ(ف, ...)` → borrows `ف` (read doesn't consume)
- `اغلق(ف)` → consumes `ف` (explicit close)
- If `ف` goes out of scope without close → DROP triggers cleanup

### Critical invariants to prove
1. **Double-close impossible**: after `اغلق(ف)`, any use of `ف` = use-after-move
2. **No dangling fd**: closed file cannot be read/written
3. **Drop safety**: out-of-scope file auto-closes (RAII pattern)
4. **Error = Result**: all IO ops return `نتيجة<T, خطأ_ادخال_إخراج>`

## ABI boundary

```
Shahin source
  ↓
Parser: File ops → AST nodes
  ↓
Semantic: type-check, ownership track fd lifetime
  ↓
MIR: file ops → runtime calls
  ↓
Runtime ABI (C): open/read/write/close/drop via libc
  ↓
OS kernel
```

Runtime must expose exactly these symbols (mangled via Shahin ABI):
- `shahin_file_open(path*, mode*) -> fd*`
- `shahin_file_read(fd*, buf*, len) -> ssize_t`
- `shahin_file_write(fd*, buf*, len) -> ssize_t`
- `shahin_file_close(fd*) -> void`
- `shahin_file_drop(fd*) -> void` (RAII fallback)

## Attack surface — adversarial test categories

### A — Ownership × IO (highest priority)
1. Read after close → use-after-move diagnostic
2. Write after close → use-after-move diagnostic
3. Double close → ownership violation
4. Move file handle into function → original cannot read
5. Return file handle from function → ownership transferred
6. File handle in struct field → field move semantics
7. File handle in Option<ملف> → nullable resource
8. Multiple borrows (concurrent read) → borrow checker
9. Drop cleanup when scope exits without explicit close

### B — Error propagation
10. Open non-existent file → Result::Err, no panic
11. Write to read-only file → Result::Err
12. Read past EOF → Result::Err or partial read
13. ? propagation through IO chain
14. Catch block handles IO error correctly
15. Throw from IO context → unwinding

### C — Control flow × IO
16. IO inside if/else branches
17. IO inside loop with break
18. IO inside match arms
19. Return from function with open file (must close)
20. Nested function calls with file handles

### D — Cross-feature
21. Generic function returning Result<ملف, E>
22. Option<ملف> — nullable handle
23. Struct containing file handle
24. File handle + collections
25. File handle + closures

### E — ABI / Runtime boundary
26. fd value survives across Shahin/C boundary
27. Drop called correctly at C boundary
28. Error codes map correctly to Result variants
29. Concurrent access from external C code
30. Large file (>4GB) seek/read

### F — Determinism / Safety
31. Same file open/close sequence → deterministic fd values
32. Error messages are locale-independent
33. No fd leak under normal + error paths
34. File handle not copyable (Move semantics enforced)

## Test harness requirement (E1.10 lesson)

Every test MUST reach the phase responsible for the behavior:

| Behavior tested | Required pipeline phase |
|---|---|
| File syntax parses | Parser |
| File ops type-check | Semantic |
| File ownership tracked | OwnershipPass |
| File ops generate MIR | MIR generation |
| File ops link to runtime ABI | LLVM + runtime |
| File ops produce correct executable | Full pipeline (like e19 capstone) |

NO test may claim "IO ownership works" if harness stops before OwnershipPass.
NO test may claim "IO runtime works" if harness stops before LLVM.
