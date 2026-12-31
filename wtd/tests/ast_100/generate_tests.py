
# Generate 100 small test files for the Shahin parser!
import os

def generate_tests():
    test_dir = os.path.dirname(os.path.abspath(__file__))
    
    # All known-good syntax!
    tests = []
    # 1-20: Simple arithmetic and variables
    for i in range(20):
        tests.append(f"متغير س = {i+1}")
        tests.append(f"متغير س = {i} + {i+1}")
        tests.append(f"متغير س = {i} * {i+1}")
        tests.append(f"متغير س = {i} - {i-1}")
        tests.append(f"متغير س = {10+i} / {i+1}")
    
    # 21-40: Functions
    for i in range(20):
        tests.append(f"دالة اختبار{i}() {{ }}")
        tests.append(f"دالة اختبار{i}(أ: عدد) {{ }}")
        tests.append(f"دالة اختبار{i}(أ: عدد, ب: عدد) -> عدد {{ رجع أ + ب }}")
    
    # 41-60: Simple structs
    for i in range(20):
        tests.append(f"هيكل هيكل{i} {{ حقل: عدد }}")
        tests.append(f"هيكل هيكل{i} {{ حقل1: عدد, حقل2: عدد }}")
    
    # 61-80: If statements
    for i in range(20):
        tests.append(f"إذا ({i} < 10) {{ }}")
        tests.append(f"إذا ({i} == 5) {{ }} وإلا {{ }}")
    
    # 81-100: Calls and prints
    for i in range(20):
        tests.append(f"اطبع({i})")
        tests.append(f"متغير ق = [{i}, {i+1}, {i+2}]")
        tests.append(f"دالة اختبار{i}() {{ اطبع({i}) }}")
    
    # Trim to exactly 100
    tests = tests[:100]
    
    # Now write them as test_001.sha to test_100.sha
    for i in range(100):
        test_num = i + 1
        filename = f"test_{test_num:03d}.sha"
        filepath = os.path.join(test_dir, filename)
        
        # Each test file is a complete program
        with open(filepath, "w", encoding="utf-8") as f:
            f.write(f"// Test {test_num}\n")
            f.write("دالة رئيسية() {\n")
            f.write(f"    {tests[i]}\n")
            f.write("}\n")
        
        print(f"Created {filename}")

if __name__ == "__main__":
    generate_tests()

