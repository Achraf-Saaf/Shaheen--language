import re
import sys

ARENA = 'src/arena_to_mir.rs'
SEM = 'src/semantic_arena.rs'

# ---- arena_to_mir.rs: drop the debug blocks from the cast test ----------------
s = open(ARENA, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
text = s.replace('\r\n', '\n')

start = text.find('    fn unsafe_integer_pointer_cast_survives_arena_mir_and_llvm_lowering() {')
end = text.find('    use crate::compiler_session::CompilerSession;', start)
if start < 0 or end < 0:
    print('ABORT test bounds', start, end)
    sys.exit(2)

new_test = '''    fn unsafe_integer_pointer_cast_survives_arena_mir_and_llvm_lowering() {
        // `مؤشر_غير_آمن` is the unsafe marker suffix on the pointer keyword
        // `مؤشر`; the analyzer treats `_غير_آمن` as the unsafe cast marker, so
        // the target is the pointer type `مؤشر` = an opaque `i8*`.
        let source = "دالة allowed() { 1 كـ_غير_آمن مؤشر }";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);

        let mut lowering = ArenaToMir::new(&semantic);
        let (functions, errors) = lowering.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(functions
            .iter()
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.instructions)
            .any(|instruction| matches!(instruction, Instruction::Assign(_, Rvalue::Cast(..)))));

        let ir = crate::mir_to_ir::MirToIr::new("cast", &semantic)
            .generate_ir(&functions)
            .expect("cast MIR should lower to LLVM IR");
        // The cast must survive as a real conversion, not as a silent `i64`
        // value: the literal 1 is materialised as a pointer.
        assert!(ir.contains("inttoptr i64 1 to i8*"), "{ir}");
    }

'''
text = text[:start] + new_test + text[end:]

# remove the remaining debug dumps if any
for marker in ['cast_debug.mir', 'cast_debug.tree', 'cast_debug.all', 'cast_debug.cast']:
    if marker in text:
        print('WARNING: debug marker still present in arena_to_mir:', marker)

out = text.replace('\n', '\r\n') if crlf else text
open(ARENA, 'w', encoding='utf-8', newline='').write(out)

# ---- semantic_arena.rs: drop the debug writes --------------------------------
s = open(SEM, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
text = s.replace('\r\n', '\n')

patterns = [
    r'        std::fs::write\(\n            "cast_target\.txt",\n            format!\([\s\S]*?\),\n        \)\n        \.ok\(\);\n',
    r'        if let Some\(node\) = arena\.get_opt\(target\) \{\n            if let Node::TypeAnnotation \{ name, \.\. \} = node \{\n[\s\S]*?\.ok\(\);\n            \}\n        \}\n',
    r'        std::fs::write\("cast_isptr\.txt", format!\("kind=\{:\?\}", kind\)\)\.ok\(\);\n',
]
for pat in patterns:
    new_text, n = re.subn(pat, '', text)
    print('removed', n, 'for pattern', pat[:40])
    text = new_text
if 'cast_isptr' in text or 'cast_target.txt' in text:
    print('WARNING: debug marker still present in semantic_arena')
out = text.replace('\n', '\r\n') if crlf else text
open(SEM, 'w', encoding='utf-8', newline='').write(out)
print('done')
