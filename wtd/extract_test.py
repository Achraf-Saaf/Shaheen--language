import sys
with open('A:/wtd/wtd/src/lib.rs', 'r', encoding='utf-8') as f:
    content = f.read()
idx = content.find('fn test_compile_parser_sha()')
if idx != -1:
    start = content.find('let code = r#"', idx)
    end_marker = '"#;'
    end = content.find(end_marker, start + 14)
    raw_start = start + 14
    raw_end = end
    raw_content = content[raw_start:raw_end]
    print('=== Raw string (first 500 chars) ===')
    print(raw_content[:500])
    print()
    print('=== Raw string (last 500 chars) ===')
    print(raw_content[-500:])
    print()
    print('=== Total length ===', len(raw_content))
    print()
    print('=== After the raw string ===')
    after = content[end+len(end_marker):end+len(end_marker)+200]
    print(after)
