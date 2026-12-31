/// INV-11: Semantic Knowledge May Be Queried But Never Reconstructed.
///
/// Semantic knowledge may be read from Arena but never reconstructed
/// from alternative representations. Forbidden pattern:
///   TypeId -> lookup -> ShahinType -> intern_type -> TypeId
///
/// Primary protection: static scan in inv_static_common.rs
/// (inv11_no_shahin_type_to_typeid_chain).
#[test]
fn inv11_static_protection_active() {
    // This module is a placeholder. The actual test is in inv_static_common.rs.
}
