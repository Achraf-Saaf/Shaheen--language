# Closure Registry Key Justification

The remaining closure registries in `src/arena_to_mir.rs` use string keys.

These keys are compiler-generated closure names. They are unique identities for closures, not user-facing names or semantic decisions.

The audit's string-keyed registry rule targets semantic decisions based on user names. Closure registries are keyed by generated closure identity, so they are justified.

Registries affected:
- `closure_is_move: HashMap<String, bool>`
- `closure_var_return: HashMap<SymbolId, (String, TypeId)>`
- `fn_return_closure: HashMap<String, String>`
- `place_closure_binding: HashMap<PlaceKey, String>`
- `local_closure_binding: HashMap<LocalId, String>`

No compiler behavior changed.
