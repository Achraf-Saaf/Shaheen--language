import sys
sys.stdout.reconfigure(encoding='utf-8')
with open('A:/wtd/wtd/test_full.txt', 'r', encoding='utf-16') as f:
    c = f.read()
print('has لاحقة_استدعاء:', 'لاحقة_استدعاء' in c)
print('has قيمة_نص_المفردة:', 'قيمة_نص_المفردة' in c)
print('has اضف_تشخيص:', 'اضف_تشخيص' in c)
print('func_lookup count:', c.count('func_lookup:'))
print('analyze_call count:', c.count('analyze_call_expression:'))
# Find the last few func_lookup lines
import re
matches = list(re.finditer(r'DEBUG func_lookup: func=\'([^\']+)\', found=(\w+)', c))
print(f'Total func_lookup calls: {len(matches)}')
print('Last 20 func_lookup:')
for m in matches[-20:]:
    print(f'  func={m.group(1)}, found={m.group(2)}')
