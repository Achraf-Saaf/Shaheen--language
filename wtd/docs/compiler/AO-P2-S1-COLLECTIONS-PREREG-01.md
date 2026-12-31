# AO-P2-S1-COLLECTIONS-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).  
**Slice:** P2 / S1 — مجموعات: متجه/خريطة/طابور مع ملكية مُثبتة.  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- Collections are first-class standard-library types with explicit ownership:
  - `متجه<T>` owns its elements; push/move semantics follow §3.8.
  - `خريطة<K,V>` owns keys and values; lookup borrows, insert moves.
  - `طابور<T>` owns elements; dequeue moves out.
- No silent copies: element Copy is derived from T (reuse L-01 rule).
- Fail-closed: unsupported element types or operations are rejected explicitly,
  never silently accepted.

## 2. Controls (≥10, both routes/builds)

Note: real stdlib `push`/`read`/`enqueue`/`dequeue` calls are rejected by the
ownership gate, so these controls use assignment proxies (`متغير م2 = ق;`,
`متغير م3 = ق;`) to exercise the same Copy/Move transfer semantics. The
controls therefore mirror the move rules without invoking the gated stdlib
operations.

1. Vector push then read length accepted.
2. Vector push of Move type then second use rejected.
3. Vector push of Copy type allows reuse.
4. Map insert + lookup accepted.
5. Map insert of Move value then reuse rejected.
6. Queue enqueue + dequeue accepted.
7. Queue dequeue of Move type transfers ownership (second dequeue rejected).
8. Vector drop yields N Drop sites (arena dump).
9. Map drop yields N Drop sites (arena dump).
10. Queue drop yields N Drop sites (arena dump).
11. Unknown element type fail-closed.
12. Nested collection (Vector<Vector<Number>>) Copy/Move derived.

## 3. Mutation plan

Mutate collection Copy derivation to unconditional true/false, and remove a
Drop site; each must break ≥3 controls; restore source byte-identically.

### Mutation coverage note (2026-12-20)

`shahin::check_with_drop_sites` runs the same validation as `shahin::check`,
then lowers the Arena AST to MIR, schedules last-use drops, elaborates them,
and returns every emitted `Drop` instruction as a `DropSite` record (function,
local name or field path, block, statement). Controls 8–10 now initialize a
collection local by moving a parameter into it and assert exactly one Drop
site, including its local name, empty field path, block, and statement. Control 16 (`p2_s1_projected_field_drop_site`) moves one string field out of a two-field struct and asserts the remaining-field Drop site: field path `["ب"]`, local `س`, block 0, statement 8, so the non-empty field-path branch of `DropSite` is covered. The collection Generic `is_drop: true -> false` mutation removes those
sites and is killed by all three drop-site controls. The three Copy-derivation
mutations target Str, Number, and collection Generic; each mutation is killed
by its registered controls, and all restores are byte-identical.

### Arena-native UAM authority note (2026-12-20)

`OwnershipPass` is the single authority for use-after-move diagnostics; `SemanticArena` no longer emits a duplicate `OWN_USE_AFTER_MOVE` diagnostic. The `main` UAM-only continuation and the LSP message-text UAM mapping are removed, and `OwnershipContext::error` keeps one diagnostic per finding at a node. The eight arena-native controls (`p2_s1_arena_uam_*`) run `SemanticArena::analyze` then `OwnershipPass` (no legacy analyzer), and the three arena Copy-derivation mutations are killed through the arena type properties the ownership walk consumes. Arena collection resolution now recognizes `متجه`/`طابور` and their English aliases (`vector`, `vec`, `queue`, `deque`) as builtin collections instead of letting them fall to `Unknown`, so the arena-native vector and queue controls cover every P2/S1 collection name. The queue name has its own named control (`p2_s1_arena_uam_queue_use_after_move_emits_code`) alongside the alias loop.

## 4. Full chain

suite/G2/G3/observable/gate/lib + targeted collection tests + CHAIN_OK +
VERIFY_OK; freeze tag `freeze/p2-s1-collections`.

## 5. Freeze

Freeze after chain green; commit/push only with explicit authorization.
