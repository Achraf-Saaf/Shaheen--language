
# Run all 100 tests!
import os
import subprocess
import sys

def main():
    test_dir = os.path.dirname(os.path.abspath(__file__))
    shahin_exe = os.path.join(test_dir, "..", "..", "target", "debug", "shahin.exe")
    all_passed = True
    
    for i in range(1, 101):
        filename = f"test_{i:03d}.sha"
        filepath = os.path.join(test_dir, filename)
        
        print(f"Testing {filename}... ", end="")
        try:
            result = subprocess.run(
                [shahin_exe, "--phase2", filepath],
                capture_output=True,
                text=True,
                encoding="utf-8",
                cwd=os.path.join(test_dir, "..", "..")
            )
            
            if result.returncode == 0:
                print("OK PASS")
            else:
                print("FAIL (Code {})".format(result.returncode))
                print("Stderr:\n{}".format(result.stderr))
                all_passed = False
        except Exception as e:
            print(f"ERROR: {e}")
            all_passed = False
    
    if all_passed:
        print("\nAll 100 Tests Passed!")
        return 0
    else:
        print("\nSome Tests Failed!")
        return 1

if __name__ == "__main__":
    sys.exit(main())

