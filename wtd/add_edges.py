p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''            let mut report = String::new();
            report.push_str(&format!("{:#?}\\n", mir));'''
new = '''            let mut report = String::new();
            report.push_str(&format!("CURRENT {:#?}\\n", mir));
            report.push_str(&format!("BEFORE {:#?}\\n", self.mir_before_elaboration));'''
assert s.count(old) == 1, s.count(old)
s = s.replace(old, new)
open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
