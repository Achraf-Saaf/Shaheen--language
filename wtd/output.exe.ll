; Module ID = 'Shahin_module'
source_filename = "Shahin_module"

; Type declarations

; Global variables
; Function declarations
declare void @panic_bounds_check(i64, i64)
declare void @print_i64(i64)
declare void @print_i32(i32)
declare void @print_float(float)
declare void @print_double(double)
declare void @print_ptr(ptr)
declare void @print_str(ptr)

; Function definitions
define i64 @main() {
entry:
  %_var_1 = alloca i64 , align 8
  %result_2 = add i64 5, 3
  store i64 %result_2, ptr %_var_1, align 8
  %load_3 = load i64, ptr %_var_1 , align 8
  call void @print_i64(i64 %load_3)
  ret i64 0
}

