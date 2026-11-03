import sys
sys.stdout.reconfigure(encoding='utf-8')
with open('A:/wtd/wtd/test_output.txt', 'r', encoding='utf-8') as f:
    content = f.read()
print(f'File size: {len(content)} chars')
for keyword in ['func=', 'لاحقة_استدعاء', 'قيمة_نص_المفردة']:
    if keyword in content:
        idx = content.find(keyword)
        start = content.rfind(chr(10), 0, idx) + 1
        end = content.find(chr(10), idx)
        line = content[start:end] if end >= 0 else content[start:]
        print(f'Found "{keyword}": {line[:150]}')
    else:
        print(f'"{keyword}" NOT FOUND')
