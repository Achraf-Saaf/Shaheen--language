# 07 Generics

## 7.1 Generic Parameters

```
generic_param ::= IDENTIFIER (':' bound_list)?
bound_list ::= bound (',' bound)*
bound ::= IDENTIFIER
```

## 7.2 Generic Functions

```
function_decl ::= 'دالة' IDENTIFIER generic_params? '(' param_list ')' return_type? block
```

## 7.3 Generic Structs

```
struct_decl ::= 'ص' IDENTIFIER generic_params? '{' field_decl* '}'
```

## 7.4 Generic Enums

```
enum_decl ::= 'نوع' IDENTIFIER generic_params? '{' variant_decl* '}'
```

## 7.5 Monomorphization

Generic functions/structs are monomorphized at call sites.
The compiler MUST generate a unique monomorph for each distinct set of type arguments.

## 7.6 Type Argument Inference

Type arguments are inferred from:
1. Explicit type arguments: `foo::<عدد, نص>(x, y)`
2. Parameter types: `foo(x)` where `x: عدد`
3. Return type context

## 7.7 Invariants

- INV-21: Each monomorph has a deterministic mangled name
- INV-22: No infinite monomorph recursion
- INV-23: Generic parameters are substituted consistently
