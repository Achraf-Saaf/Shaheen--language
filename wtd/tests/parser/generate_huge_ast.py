import os

output_file = os.path.join(os.path.dirname(__file__), "huge_ast.sha")

with open(output_file, "w", encoding="utf-8") as f:
    f.write("// tests/parser/huge_ast.sha\n")
    f.write("// اختبار ضغط المحلل اللغوي: التداخل العميق للشروط والحلقات\n\n")
    
    f.write("دالة الرئيسيه() -> عدد {\n")
    f.write("    متغير نتيجة = 0\n")
    
    # Generate 500 lines of sequential addition
    for i in range(500):
        f.write(f"    نتيجة = نتيجة + {i}\n")
        
    # Generate deeply nested if-else (e.g. 100 levels)
    f.write("\n    // تداخل عميق للشروط\n")
    levels = 150
    for i in range(levels):
        f.write("    " * (i + 1) + f"إذا نتيجة > {i} {{\n")
        
    f.write("    " * (levels + 1) + "نتيجة = نتيجة * 2\n")
    
    for i in range(levels - 1, -1, -1):
        f.write("    " * (i + 1) + "} وإلا {\n")
        f.write("    " * (i + 2) + "نتيجة = نتيجة - 1\n")
        f.write("    " * (i + 1) + "}\n")
        
    f.write("    رجع نتيجة\n")
    f.write("}\n")
    
print(f"Generated {output_file}")
