import sys

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('    /// Intern the `TypeId` for a cast\'s target annotation')
end = text.find('    /// C2 probe: present in the authority\'s Copy/Move table.', start)
if start < 0 or end < 0:
    print('ABORT bounds', start, end)
    sys.exit(2)

new_block = '''    /// Intern the `TypeId` for a cast's target annotation (`x كـ T`).
    ///
    /// Only a spelling this resolver understands gets an id; anything else stays
    /// untyped, so the carrier keeps the operand's own type instead of inventing
    /// a destination.
    fn ensure_cast_target_type(&mut self, arena: &Arena<Node>, target: NodeId, _is_unsafe: bool) {
        let name = self.cast_target_name(arena, target);
        let let_id = match self.pointer_target_ids(arena) {
            Some(id) => id,
            None => return,
        };
        let Some(name) = name else { return };
        if self.cast_target_base(&name).is_none() {
            self.node_type_ids.insert(target, let_id);
        }
    }

    /// The spelling of a cast's target annotation (an identifier or a type
    /// annotation node, optionally reached through a `T*` dereference form).
    fn cast_target_name(&self, arena: &Arena<Node>, target: NodeId) -> Option<String> {
        use crate::ast_arena::Node as AstNode;
        let mut current = target;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return None;
            }
            match arena.get(current) {
                AstNode::Identifier { name, .. } => return Some(self.pool.get(*name).to_string()),
                AstNode::TypeAnnotation { name, .. } => {
                    return Some(self.pool.get(*name).to_string())
                }
                AstNode::DereferenceExpression { target, .. } => current = *target,
                _ => return None,
            }
        }
    }

    /// The `Pointer` TypeId a cast target denotes, if any (`مؤشر`, `رمز`,
    /// `T*`). Computed without mutating the arena so it can run inside a
    /// `&self` walker hook.
    fn pointer_target_ids(&self, _arena: &Arena<Node>) -> Option<TypeId> {
        let byte = self.primitive_type_id(ArenaTypeKind::Byte)?;
        let mut candidate = byte;
        loop {
            let kind = ArenaTypeKind::Pointer(candidate);
            if let Some(existing) = self.types.iter().position(|k| *k == kind) {
                return Some(TypeId(existing));
            }
            match self.types.get(candidate.0)? {
                ArenaTypeKind::Pointer(inner) if *inner != candidate => candidate = *inner,
                _ => return None,
            }
        }
    }

    /// The base TypeId a cast target names, interning primitives as needed.
    /// `None` when the spelling is not a known type name.
    fn cast_target_base(&mut self, name: &str) -> Option<TypeId> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let normalized = crate::trait_checker::normalize_arabic_name(trimmed);
        if normalized.is_empty() {
            return None;
        }
        if let Some(id) = self.lookup_type_id_by_name(&normalized) {
            return Some(id);
        }
        let primitive = match normalized.as_str() {
            "\\u{635}\\u{62d}\\u{64a}\\u{62d}" | "\\u{639}\\u{62f}\\u{62f}" | "\\u{639}\\u{62f}\\u{62f}32" => {
                ArenaTypeKind::Int32
            }
            "\\u{635}\\u{62d}\\u{64a}\\u{62d}64" => ArenaTypeKind::Int64,
            "\\u{639}\\u{634}\\u{631}\\u{64a}" | "\\u{639}\\u{634}\\u{631}\\u{64a}32" => {
                ArenaTypeKind::Float32
            }
            "\\u{639}\\u{634}\\u{631}\\u{64a}64" => ArenaTypeKind::Float64,
            "\\u{62d}\\u{631}\\u{641}" => ArenaTypeKind::Char,
            "\\u{645}\\u{646}\\u{637}\\u{642}\\u{64a}" => ArenaTypeKind::Boolean,
            "\\u{646}\\u{635}" => ArenaTypeKind::Str,
            "\\u{645}\\u{623}\\u{634}\\u{631}" | "\\u{631}\\u{645}\\u{632}" => {
                return self.primitive_type_id(ArenaTypeKind::Byte)
            }
            "\\u{639}\\u{62f}\\u{62f}" => ArenaTypeKind::Number,
            _ => return None,
        };
        Some(self.intern_type(primitive))
    }

'''
text = text[:start] + new_block + text[end:]

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('replaced')
