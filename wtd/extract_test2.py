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
    out = open('A:/wtd/wtd/lib_test_raw.txt', 'w', encoding='utf-8')
    out.write(raw_content)
    out.close()
    print('Written raw content:', len(raw_content), 'chars')
    print('First 100 chars:', raw_content[:100])
    print('Last 100 chars:', raw_content[-100:])
    # What's after?
    print('After:', repr(content[end+len(end_marker):end+len(end_marker)+50]))
