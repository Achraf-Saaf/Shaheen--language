import re
for side in ['A','B']:
    txt=open(rf'A:\opencode_tmp\b1a_mir\diagnostic_sha_{side}.mir',encoding='utf-8',errors='replace').read()
    fns=re.split(r'MirFunction \{', txt)[1:]
    total_s=total_r=0
    for fn in fns:
        name=re.search(r'"([^"]+)"',fn).group(1)[:10]
        stmts=len(re.findall(r'Drop\(\s*Local',fn))
        recs=fn.count('MirDropRecord {')
        total_s+=stmts; total_r+=recs
        print(side,name,'drop_stmts',stmts,'drop_records',recs)
    print(side,'TOTAL',total_s,total_r)
