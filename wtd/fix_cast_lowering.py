import sys

PATH = 'src/arena_to_mir.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start_marker = '            // Every AST carrier hands the parent a `NodeId` equal to its private\n'
end_marker = '            Node::PrefixExpression {\n                operator, right, ..\n            } => {\n                let op_str = self.sym_str(*operator);'
start = text.find(start_marker)
end = text.find(end_marker, start)
if start < 0 or end < 0:
    print('ABORT bounds', start, end)
    sys.exit(2)

block = '''            // The cast's own arena node is always 2 after its operand (operand
            // @N, annotation @N+1, cast @N+2): the AST carriers hand the parent a
            // `NodeId` equal to their private arena id, so this holds even when
            // `expr_id` is a synthetic host id (it then names another node, and
            // its type is not this cast's type).
            Node::CastExpression {
                expression,
                target_type,
                is_unsafe,
                ..
            } => {
                let cast_id = crate::intern::NodeId(expression.0 + 2);
                let (operand, block) =
                    self.lower_expression(arena, semantic, *expression, mir, block);
                // The result type is the TARGET annotation. A conversion the
                // analyzer could not type keeps the operand's type instead of
                // being silently narrowed to a number.
                let result_ty = self
                    .cast_target_type_id(semantic, *target_type, *is_unsafe)
                    .or_else(|| self.mir_type_of(semantic, cast_id))
                    .or_else(|| self.mir_type_of(semantic, expr_id))
                    .unwrap_or_else(|| self.number_type());
                let local = self.fresh_local_typed(mir, result_ty);
                let place = Place::Local {
                    local,
                    projection: vec![],
                };
                mir.block_mut(block).push_instruction(Instruction::Assign(
                    place.clone(),
                    Rvalue::Cast(result_ty, operand, result_ty),
                ));
                (Operand::Copy(result_ty, place), block)
            }

'''
text = text[:start] + block + text[end:]

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('rewrote cast arm')
