# 11 Runtime

## 11.1 Entry Point

```
دالة الرئيسية() -> خلاء
```

The compiler generates a `main` function if none is provided.

## 11.2 Panic Handling

Panics abort the program by default.
The runtime prints a panic message and stack trace before aborting.

## 11.3 Memory Allocation

The runtime uses the system allocator by default.
Custom allocators MAY be specified via `#[allocator]`.

## 11.4 Standard Library Initialization

The runtime initializes the standard library before `main` executes.

## 11.5 Invariants

- INV-32: Runtime initialization is deterministic
- INV-33: Panic messages are UTF-8 encoded
