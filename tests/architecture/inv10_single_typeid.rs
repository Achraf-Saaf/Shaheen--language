/// INV-10: Canonical Type Identity -- Single Allocation.
///
/// Canonical type identities (TypeId) are allocated exactly once by
/// SemanticArena. Forbidden outside Arena: constructing TypeId from
/// strings, from ShahinType, via TypeId(n), or via intern_type().
///
/// Primary protection: static scan in inv_static_common.rs
/// (inv10_no_intern_type_outside_semantic_arena,
///  inv10_no_typeid_constructor_outside_semantic_arena).
#[test]
fn inv10_static_protection_active() {
    // This module is a placeholder. The actual tests are in inv_static_common.rs.
}
