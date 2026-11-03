import re
import sys

targets = ['src/drop_elaboration.rs', 'src/ast_to_mir.rs', 'src/semantic_arena.rs', 'src/ast_to_mir.rs']
for path in targets:
    s = open(path, encoding='utf-8', newline='').read()
    crlf = '\r\n' in s
    text = s.replace('\r\n', '\n')
    before = text

    # drop_elaboration debug blocks
    text = re.sub(
        r'        if std::env::var_os\("SHAHIN_STYLE_DBG\d?"\)\.is_some\(\)[^\n]*\n(?:\s{8,}.*\n)*?        \}\n',
        '',
        text,
    )
    # generic single-file debug writes
    text = re.sub(r'\n\s*std::fs::write\("style\d?\.txt"[^\n]*\n(?:\s{16,}[^\n]*\n)*?(?=\n)', '\n', text)
    # ast_to_mir drop debug
    text = re.sub(
        r'    let drop_debug = std::env::var_os\("SHAHIN_DROP_DBG"\)\.is_some\(\);\n    let mut drop_report = String::new\(\);\n',
        '',
        text,
    )
    text = re.sub(
        r'        if drop_debug \{\n            for f in &produced \{\n.*?\n            \}\n        \}\n',
        '',
        text,
        flags=re.S,
    )
    text = re.sub(
        r'    if drop_debug && !drop_report\.is_empty\(\) \{\n        std::fs::write\("drop_dbg_before\.txt", &drop_report\)\.ok\(\);\n    \}\n',
        '',
        text,
    )
    text = re.sub(
        r'        if std::env::var_os\("SHAHIN_DROP_DBG"\)\.is_some\(\)\n            && func\.name\.as_deref\(\) == Some\("w_x62ax642x62fx645"\)\n        \{\n.*?\n        \}\n',
        '',
        text,
        flags=re.S,
    )
    text = re.sub(
        r'        if std::env::var_os\("SHAHIN_DROP_DBG"\)\.is_some\(\)\n            && func\.name\.as_deref\(\) == Some\("w_x62ax642x62fx645"\)\n        \{\n.*?\n            \}\n',
        '',
        text,
        flags=re.S,
    )
    text = text.replace('        let produced = converter.generate_mir(program);\n        functions.extend(produced);\n', '        functions.extend(converter.generate_mir(program));\n')
    # borrow_dbg in ast_to_mir register_borrow
    text = re.sub(r'        if let Some\(span\) = borrow_span \{\n            let known: Vec<\(usize, usize, usize\)>.*?\n        \}\n', '', text, flags=re.S)

    if text != before:
        out = text.replace('\n', '\r\n') if crlf else text
        open(path, 'w', encoding='utf-8', newline='').write(out)
        print('cleaned', path)
    else:
        print('unchanged', path)

for marker in ['SHAHIN_STYLE_DBG', 'SHAHIN_DROP_DBG', 'style3.txt', 'drop_dbg_before', 'borrow_dbg.txt', 'cast_debug']:
    for path in ['src/drop_elaboration.rs', 'src/ast_to_mir.rs', 'src/semantic_arena.rs', 'src/arena_to_mir.rs']:
        t = open(path, encoding='utf-8', newline='').read()
        if marker in t:
            print('LEFT', marker, 'in', path)
