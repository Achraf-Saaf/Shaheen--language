import re
import sys

path = sys.argv[1]
fn = sys.argv[2] if len(sys.argv) > 2 else 'w_foo'
d = open(path, encoding='utf-8', errors='replace').read()
i = d.find(fn)
seg = re.sub(r'\s+', ' ', d[max(0, i - 200):i + 7000]).encode('ascii', 'replace').decode()
for m in re.finditer(r"BasicBlock \{ id: (\d+), instructions: \[(.*?)\], terminator: (.*?) \}", seg):
    print('BLOCK', m.group(1))
    print('   ', m.group(2)[:600])
    print('   TERM', m.group(3)[:160])
print('LOCALS', seg[:seg.find('blocks:')][:1200])
