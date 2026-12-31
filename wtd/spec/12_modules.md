# 12 Modules

## 12.1 Module Declaration

```
استورد اسم_الوحدة؛
```

Modules are single files. The module name matches the file name.

## 12.2 Module Paths

```
module_path ::= IDENTIFIER ('.' IDENTIFIER)*
```

## 12.3 Visibility

Public items are prefixed with `عام`.
Private items (default) are only visible within the module.

## 12.4 Re-exports

```
استورد اسم_الوحدة؛
عام استخدام اسم_الوحدة::عنصر；
```

## 12.5 Invariants

- INV-34: Module names are unique within a package
- INV-35: Circular module imports are rejected
