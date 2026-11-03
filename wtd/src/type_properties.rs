//! Type property information for ownership analysis.
//!
//! Determines whether a type is Copy, Move, Drop, ZeroSized, etc.
//! Uses `TypeId` (index into the arena type registry) as the key.

use std::collections::HashMap;

/// Properties of a type relevant to ownership and code generation.
#[derive(Debug, Clone)]
pub struct TypeProperties {
    /// Values of this type can be copied (e.g., integers, booleans, chars).
    pub is_copy: bool,
    /// Values of this type are moved by default (e.g., strings, structs).
    pub is_move: bool,
    /// The type has a destructor that must run when the value goes out of scope.
    pub is_drop: bool,
    /// The type occupies zero bytes at runtime.
    pub is_zero_sized: bool,
    /// The type is trivial (no destructor, simple bitwise copy is safe).
    pub is_trivial: bool,
}

impl TypeProperties {
    /// Properties for a primitive copy type (Number, Boolean, Char, Byte, etc.).
    pub fn copy_type() -> Self {
        TypeProperties {
            is_copy: true,
            is_move: true,
            is_drop: false,
            is_zero_sized: false,
            is_trivial: true,
        }
    }

    /// Properties for a move-only type (String, struct, enum, etc.).
    pub fn move_type() -> Self {
        TypeProperties {
            is_copy: false,
            is_move: true,
            is_drop: true,
            is_zero_sized: false,
            is_trivial: false,
        }
    }

    /// Properties for a zero-sized type (unit `()`, empty struct, etc.).
    pub fn zero_sized() -> Self {
        TypeProperties {
            is_copy: true,
            is_move: true,
            is_drop: false,
            is_zero_sized: true,
            is_trivial: true,
        }
    }

    /// Properties for an UNRESOLVED type (invariant B2 / MOVE Amendment C).
    /// NEITHER Copy NOR Move (nor Drop) may be assumed: absence of a registered
    /// property is an evidence gap, never a fabricated Move or Copy.
    pub fn unresolved() -> Self {
        TypeProperties {
            is_copy: false,
            is_move: false,
            is_drop: false,
            is_zero_sized: false,
            is_trivial: false,
        }
    }
}

/// Tri-state Copy/Move class of a type's registered properties (invariant B2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyClass {
    /// Registered and `is_copy` — Copy is definitive; a Move has no class backing.
    Copy,
    /// Registered and non-Copy (move-only) — a Move is class-legal; a Copy is not
    /// (unless sanctioned as a genuine read by the semantic event authority).
    Move,
    /// Unregistered / unresolved — NEITHER class may be assumed; any decision
    /// that requires the class is an evidence gap (`Unavailable`), never a
    /// fabricated Move or Copy.
    Unresolved,
}

/// Tri-state Drop class of a type's registered properties (OGA-DROP-I, E-1 /
/// INV-D-I-2). A presence-aware probe: absence of a registration is NEVER
/// fabricated into `NoDrop` — any decision that requires the class treats an
/// unregistered type as an evidence gap (guardrail G1: promotion is scoped to
/// the OGA-DROP obligation boundary only; `TypePropertyMap` is not redesigned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropClass {
    /// Registered and `is_drop` — a scheduled or required drop is class-legal;
    /// a missed drop of this type is missing-drop counter-evidence.
    Drop,
    /// Registered and NOT `is_drop` — the emitter scheduling a drop of this
    /// type disagrees with the classifier authority (evidence gap, never a
    /// silent pass).
    NoDrop,
    /// Unregistered / unresolved — the drop property is unknown: any drop site
    /// on this type is an evidence gap (`Unavailable`), never a fabricated
    /// `NoDrop`.
    Unresolved,
}

/// Registry of `TypeProperties` keyed by `TypeId`.
#[derive(Debug, Clone)]
pub struct TypePropertyMap {
    props: HashMap<usize, TypeProperties>,
}

impl TypePropertyMap {
    pub fn new() -> Self {
        TypePropertyMap {
            props: HashMap::new(),
        }
    }

    /// Register a type's properties.
    pub fn set(&mut self, type_id: usize, props: TypeProperties) {
        self.props.insert(type_id, props);
    }

    /// Get the registered properties for a TypeId.
    /// Returns `unresolved()` (NEITHER Copy NOR Move) for unregistered types —
    /// absence is an evidence gap, never an implied Move (invariant B2).
    pub fn get(&self, type_id: usize) -> TypeProperties {
        self.props
            .get(&type_id)
            .cloned()
            .unwrap_or_else(TypeProperties::unresolved)
    }

    /// The authoritative tri-state classification (invariant B2). Only this
    /// (or an equivalent presence-aware probe) may drive Move/Copy classes in
    /// authority consumers (carrier, OGA-MOVE detector) — never raw `is_copy`
    /// on an unregistered default.
    pub fn classify(&self, type_id: usize) -> PropertyClass {
        match self.props.get(&type_id) {
            None => PropertyClass::Unresolved,
            Some(p) if p.is_copy => PropertyClass::Copy,
            Some(_) => PropertyClass::Move,
        }
    }

    /// Check if a type is Copy.
    pub fn is_copy(&self, type_id: usize) -> bool {
        self.get(type_id).is_copy
    }

    /// Check if a type needs drop.
    pub fn needs_drop(&self, type_id: usize) -> bool {
        self.get(type_id).is_drop
    }

    /// The authoritative tri-state drop classification (OGA-DROP-I, E-1 /
    /// INV-D-I-2). Presence-aware: mirrors `classify` for the `is_drop` axis —
    /// only this probe may drive Drop classes in authority consumers
    /// (MirDropRecord carrier audit, OGA-DROP detector). An unregistered type
    /// OR an explicitly-`unresolved()` registration (`TypeProperties::unresolved`
    /// is the all-false sentinel — no concrete property is asserted) is NEVER
    /// resolved to a silent `NoDrop`.
    pub fn need_drop(&self, type_id: usize) -> DropClass {
        match self.props.get(&type_id) {
            None => DropClass::Unresolved,
            Some(p) if p.is_drop => DropClass::Drop,
            // `unresolved()` is the all-false sentinel: no property is asserted,
            // so an explicit unresolved registration is an evidence gap exactly
            // like an absent one (INV-D-I-2) — never a silent NoDrop.
            Some(p) if !p.is_copy && !p.is_move && !p.is_zero_sized && !p.is_trivial => {
                DropClass::Unresolved
            }
            Some(_) => DropClass::NoDrop,
        }
    }

    /// Iterate over all registered (type_id, props) pairs.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &TypeProperties)> {
        self.props.iter().map(|(&k, v)| (k, v))
    }
}

impl Default for TypePropertyMap {
    fn default() -> Self {
        Self::new()
    }
}
