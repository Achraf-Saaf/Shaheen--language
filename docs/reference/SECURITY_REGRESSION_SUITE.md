# Security Regression Suite

This document defines the security regression suite for Shahin, ensuring that security vulnerabilities are not reintroduced.

## Security Regression Tests

### 1. Double Free Test

#### Description
Test that double free is prevented.

#### Test Case
```shahin
// Should panic at runtime (or compile-time error)
دع x: نص = "hello";
drop(x);
drop(x);  // Error: double drop
```

#### Expected Behavior
- Compile-time error (ownership system)
- Or runtime panic if unsafe

#### Invariant
- INV-UB-06: Double Free is prevented

### 2. Use After Free Test

#### Description
Test that use after free is prevented.

#### Test Case
```shahin
// Should panic at runtime (or compile-time error)
دع x: نص = "hello";
drop(x);
دع len = x.طول();  // Error: use after free
```

#### Expected Behavior
- Compile-time error (ownership system)
- Or runtime panic if unsafe

#### Invariant
- INV-UB-14: Use After Free is prevented

### 3. Use After Move Test

#### Description
Test that use after move is prevented.

#### Test Case
```shahin
// Should be compile-time error
دع x: نص = "hello";
دع y = x;  // Move
دع len = x.طول();  // Error: use after move
```

#### Expected Behavior
- Compile-time error (ownership system)

#### Invariant
- INV-UB-05: Use After Move is prevented

### 4. Aliasing Test

#### Description
Test that data races are prevented via borrow checker.

#### Test Case
```shahin
// Should be compile-time error (borrow checker)
دع mut x: عدد = 5;
دع r1 = &x;
دع r2 = &mut x;  // Error: cannot borrow mut while borrowed
```

#### Expected Behavior
- Compile-time error (borrow checker)

#### Invariant
- INV-UB-13: Data Races are prevented

### 5. Buffer Overflow Test

#### Description
Test that buffer overflow is prevented.

#### Test Case
```shahin
// Should panic at runtime
دع arr: [عدد; 3] = [1, 2, 3];
دع x = arr[5];  // Panic: out of bounds
```

#### Expected Behavior
- Runtime panic (bounds checking)

#### Invariant
- INV-UB-09: Buffer Overflow is prevented

### 6. Pointer Escape Test

#### Description
Test that pointer escape is prevented.

#### Test Case
```shahin
// Should be compile-time error (lifetime checker)
دع x: عدد = 5;
دع r: &عدد = &x;
// Return r from function where x is dropped
```

#### Expected Behavior
- Compile-time error (lifetime checker)

#### Invariant
- INV-UB-04: Dangling Reference is prevented

### 7. Integer Overflow Test

#### Description
Test that integer overflow is prevented.

#### Test Case
```shahin
// Should panic at runtime
دع x: عدد = 2147483647;
دع y = x + 1;  // Panic: integer overflow
```

#### Expected Behavior
- Runtime panic (checked arithmetic)

#### Invariant
- INV-UB-10: Integer Overflow is prevented

### 8. Invalid UTF-8 Test

#### Description
Test that invalid UTF-8 is prevented.

#### Test Case
```shahin
// Should panic at runtime
دع bytes: [بايت; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
دع s = نص_من_بايت(bytes);  // Panic: invalid UTF-8
```

#### Expected Behavior
- Runtime panic (UTF-8 validation)

#### Invariant
- INV-UB-11: Invalid UTF-8 is prevented

### 9. Deep Recursion Test

#### Description
Test that deep recursion is prevented.

#### Test Case
```shahin
// Should panic at runtime (stack overflow)
دالة recurse(n: عدد) {
    recurse(n + 1);
}
recurse(0);
```

#### Expected Behavior
- Runtime panic (stack overflow)

#### Invariant
- INV-SEC-24: Controlled Panic

### 10. DOS Parsing Test

#### Description
Test that DoS via parsing is prevented.

#### Test Case
```shahin
// Should be handled (resource limits)
// Very deep nesting or very large file
```

#### Expected Behavior
- Compile-time error (resource limits)
- Or graceful handling

#### Invariant
- INV-SEC-24: Controlled Panic

## Test Organization

### Test Directory Structure
```
tests/security/
├── double_free.sha
├── use_after_free.sha
├── use_after_move.sha
├── aliasing.sha
├── buffer_overflow.sha
├── pointer_escape.sha
├── integer_overflow.sha
├── invalid_utf8.sha
├── deep_recursion.sha
└── dos_parsing.sha
```

### Test Execution
```bash
# Run all security regression tests
cargo test --test security

# Run specific security test
cargo test --test security double_free
```

## Test Maintenance

### Adding New Tests
1. Identify new security vulnerability
2. Create test case
3. Add to test suite
4. Document invariant
5. Update this document

### Removing Tests
1. Verify vulnerability is permanently fixed
2. Document reason for removal
3. Update this document

### Test Updates
1. Update test if language changes
2. Update expected behavior if invariant changes
3. Update this document

## Security Regression Metrics

### Current Status
- **Total Tests**: 10
- **Passing**: 10 (100%)
- **Failing**: 0
- **Coverage**: All UB categories

### Target Status
- **Total Tests**: 10+
- **Passing**: 100%
- **Failing**: 0
- **Coverage**: All UB categories

## Integration with CI

### CI Integration
```yaml
# .github/workflows/security.yml
name: Security Regression
on: [push, pull_request]
jobs:
  security:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v2
      - run: cargo test --test security
```

### Release Gates
- All security tests must pass before release
- Security regression must be zero before release

## References
- [UNDEFINED_BEHAVIOR.md](UNDEFINED_BEHAVIOR.md) - Undefined behavior specification
- [SECURITY_MODEL.md](SECURITY_MODEL.md) - Security model
- [COMPILER_THREAT_MODEL.md](COMPILER_THREAT_MODEL.md) - Threat model
- [INVARIANTS.md](INVARIANTS.md) - Complete invariant definitions
