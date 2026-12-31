/// INV-08: Semantic Knowledge Must Never Expose Storage Representation.
///
/// No code outside semantic_arena.rs may directly access (read or write)
/// internal storage fields. All access must go through public API methods.
///
/// Primary protection: static scan in inv_static_common.rs
/// (inv08_no_direct_node_types_access).
#[test]
fn inv08_static_protection_active() {
    // This module is a placeholder. The actual test is in inv_static_common.rs.
}
