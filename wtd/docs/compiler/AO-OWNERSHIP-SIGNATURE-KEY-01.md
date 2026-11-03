# AO-OWNERSHIP-SIGNATURE-KEY-01 — F3: the signature-key question, resolved by measurement

*Package:* F3 only, per the owner ruling ("قرار معماري — F3: توحيد مفاتيح سجل توقيعات الملكية").
*Status:* **investigation complete — NO code change made, because no representation defect was proven.**
*Prepared:* 2026-10-17.
*Repo:* `A:/wtd` · **CWD** `A:/wtd/wtd` · HEAD `df1efa2` · no `git add/commit/reset/stash`.
*Out of scope and untouched:* F1 (condition policy), F4 (unknown receiver), F5 (diagnostics quality), the 648-file sweep.

---

## 1. The two sides asked about

| side | location | key used |
|---|---|---|
| registration | `src/ownership.rs:3401` `register_function_signature` → `:3826` `FunctionOwnershipTable::register` | `signature.function_name.clone()` |
| lookup | `src/semantic/mod.rs` (`function_signatures().get(&func_name)`, the `E30003` site around `:5523`) → `src/ownership.rs:3829` `get` | the call's `func_name` |

Registration call sites: `semantic/mod.rs:1221` (builtins), `:2343`/`:2355` (pre-registration of `FunctionStatement` / `ExternStatement`), `:3060` (statement walk), `:3583` (imported-module copy), `:4330` (closures).

So the table is keyed twice by "whatever string arrives". The question was whether the
two sides receive *different representations of the same symbol*.

## 2. What the measurement showed: they do not

The lexer already folds Arabic orthography **inside identifiers**, before either side
sees the name (`src/lexer.rs:540`, `normalize_char`, applied in `read_identifier`):

```rust
'أ' | 'إ' | 'آ' => 'ا',
'ة' => 'ه',
'ى' => 'ي',
```

Three probes, each defining with one spelling and calling with the other:

| probe | definition | call | result |
|---|---|---|---|
| P2a | `تحية` (U+0629) | `تحية`→ folded to `تحيه` | **Accept**, exit 0 |
| P2b | `تحية` | `تحيه` (U+0647) | **Accept**, exit 0 |
| P2c | `أحمر` (U+0623) | `احمر` (U+0627) | **Accept**, exit 0 |

And the two representation surfaces that *look* suspicious are also fine:

| probe | shape | result |
|---|---|---|
| leading underscore | `دالة _س()` + `_س()` | **Accept**, exit 0 — the `_` is part of the identifier on both sides |
| extern declaration | `خارجي دالة خيط_عدد()` + call | gate **Accept**, no `E30003` (fails later at link, as an extern with no C body should) |

**Conclusion:** for user-declared functions, equivalent spellings already collapse to
one symbol *upstream of the registry*, so a normaliser inside the registry would be a
no-op for them. Adding one would only create a second, divergent normalisation — the
very drift that produced the F6-b defect — and would risk merging names that are
semantically distinct (explicitly forbidden by the ruling).

## 3. What the 499 `E30003` messages actually are

Measured on the 60-file sample already collected (`sem_messages.txt`, 3 046 messages):
**165 unique `(file, name)` pairs**. Classified by inspecting each name in its own
source, in the stdlib modules, and in `builtin_registry.rs`:

| cause | pairs | example | owner of the real fix |
|---|---|---|---|
| `undefined` — the name appears nowhere | **83** | `gcd`, `بحث_خطي`, `المضروب_enisursive` | diagnostics: an unknown function must be reported as unknown, not as an *internal ownership error* |
| `def-name-split-by-space` — the file defines `X_ Y`, so `Y` is never a name | **56** | `دالة بحث_ خطي(...)` called as `خطي(...)` | parser/name rules for spaces inside identifiers |
| `name-present-not-defined` | **17** | `حجم_هيكل` used but only mentioned | same as undefined |
| `in-file-defined` | **4** | `خيط_عدد` (extern, standalone stdlib file), `_توليد_تعليمات` (leading `_`, default-arg expression), `جديد` (called as `\u062F\u0627\u0626\u0631\u0629 جديد(5)` **method syntax**), `تطبيق_closing` (closure-typed parameter) | four *different* causes, each its own package — none is orthography |
| `builtin` (substring match) | 2 | `مصفوفه_جديد`, `مصفوفه` | suffix variant `جديد` vs `جديدة` — a **different name**, not a spelling of the same one |
| `in-stdlib` | 2 | `ASCII`, `خطي` | these are the space-split definitions above, matched via stdlib text |
| unclassified | 1 | — | — |

The one apparent near-miss, `مصفوفه_جديد` vs the registered `مصفوفه_جديده`, is **not**
an orthographic pair: it differs by a whole suffix (`جديد` / `جديدة`). Merging them
would be exactly the "blind merge" the ruling prohibits.

## 4. Tests added (the boundary, pinned)

`tests/ownership_signature_key_cells.rs` (ASCII-only, Arabic as `\u{...}` escapes):
5 CLI cells over the real binary, no compiler change.

| cell | asserts |
|---|---|
| `positive_ta_marbuta_and_ha_are_the_same_function` | `U+0629`/`U+0647` are one symbol → **Accept**, and no `E30003` |
| `positive_hamza_alef_and_bare_alef_are_the_same_function` | `U+0623`/`U+0627` are one symbol → **Accept** |
| `positive_leading_underscore_is_part_of_the_name` | `_` is significant on both sides → **Accept** |
| `negative_different_last_letter_is_not_the_same_function` | `تحين` ≠ `تحيه`: **never Accept**, and the miss is reported (`E20001`/`E30003`) |
| `negative_suffix_variant_does_not_resolve_to_the_longer_builtin` | `مصفوفه_جديد` must not borrow `مصفوفه_جديده`'s signature |

These fail if a future change introduces a second normalisation (positives) or a
too-wide one (negatives).

## 5. Evidence summary

| requirement | result |
|---|---|
| code files/lines changed | **none** — the change is test-only (`tests/ownership_signature_key_cells.rs`, new) |
| before/after examples | section 2 probes: all already `Accept`; the 4 `in-file-defined` cases have four distinct non-name causes |
| `E30003` count before/after | **unchanged** (no code change): 165 unique pairs on the sample, classified in section 3 |
| non-equivalent names not merged | the two `negative_*` cells |
| tests | `cargo test --lib` = **1775 passed / 28 failed / 7 ignored**, 28 names byte-identical to baseline (diff 0); the five CLI cell targets = **17 passed / 0 failed / 0 ignored** (2 + 5 + 2 + 3 + 5) |
| F1/F4/F5 untouched | no edits in the condition-typing path, receiver inference, or diagnostics rendering |
| git | no `add` / `commit` / `reset` / `stash`; HEAD remains `df1efa2` |

## 6. Why no normaliser was added (the decision)

* It would be **dead code for user functions** (section 2 — the lexer already folded the
  spellings before the registry sees them).
* It would **risk merging distinct names**: the only near-collisions in the corpus are
  suffix variants and space-split names, both of which are *different* identifiers.
* It would **not reduce the 499 count**: 156 of 165 pairs are undefined or
  space-broken names, and the last 4 are four unrelated root causes.

The ruling's own escape clause applies here: the investigation proved the scope is not
a single normalisation path, so the honest deliverable is this diagnosis plus the
boundary tests, not a speculative change.

## 7. What each remaining cause needs (proposals, not started)

1. **Undefined functions (83 + 17)** — at the `E30003` site, first check that the callee
   exists; if it does not, report "function not defined" with the call site. This is a
   *diagnostics* fix, and it removes ~60 % of the `E30003` noise **without** touching
   ownership semantics or matching any name.
2. **Space-split names (56)** — a parser decision: either forbid spaces inside
   identifiers with a clear error, or accept them. Not a registry concern.
3. **Method-call syntax (`جديد`)** — the call site is `دائرة جديد(5)`; the key must be the
   method's registered symbol. Requires understanding the method-call lowering.
4. **Closure-typed parameters / default-argument expressions** — registration may fail on
   the parameter type; the fix is in registration robustness, not in the key.
5. **`مصفوفه_جديد`** — either the corpus is wrong or an alias is missing; needs an owner
   ruling, since merging suffixes changes the language surface.
