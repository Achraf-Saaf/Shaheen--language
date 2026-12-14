# Shahin Language Specification

## 0. Overview

This directory contains the formal specification of the Shahin programming language.
Each file defines one aspect of the language. The compiler is an implementation of this specification.

## Documents

| File | Title | Status |
|------|-------|--------|
| 01_lexical.md | Lexical Grammar | Stable |
| 02_syntax.md | Syntax | Stable |
| 03_types.md | Types | Stable |
| 04_ownership.md | Ownership | Stable |
| 05_lifetime.md | Lifetime | Experimental |
| 06_traits.md | Traits | Stable |
| 07_generics.md | Generics | Stable |
| 08_pattern_matching.md | Pattern Matching | Stable |
| 09_memory_model.md | Memory Model | Stable |
| 10_abi.md | ABI | Stable |
| 11_runtime.md | Runtime | Stable |
| 12_modules.md | Modules | Beta |
| 13_visibility.md | Visibility | Stable |
| 14_macros.md | Macros | Planned |
| 15_stdlib.md | Standard Library | Stable |

## Conventions

- MUST / MUST NOT / SHOULD / SHOULD NOT / MAY follow RFC 2119
- All examples are normative unless marked `non-normative`
- Grammar productions use ANTLR-style notation
