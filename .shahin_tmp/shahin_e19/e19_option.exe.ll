; Module: e19_module
source_filename = "e19_module"

declare void @print_i64(i64)
declare void @print_double(double)
declare void @print_str(i8*)
declare i64 @read_i64()
declare double @read_double()
declare i8* @read_str()
declare void @exit(i32)
declare void @llvm.trap()
declare i8* @shahin_malloc(i64)
declare void @shahin_free(i8*)
declare void @shahin_copy_memory(i8*, i8*, i64)
declare i8* @shahin_strdup(i8*)
declare i64 @shahin_file_write(i8*, i8*)
declare i8* @shahin_file_read(i8*)
declare i64 @shahin_file_exists(i8*)
declare i64 @shahin_char_at(i8*, i64)
declare i8* @shahin_array_new(i64)
declare void @shahin_array_free(i8*)
declare void @shahin_array_free_with_drop(i8*, i8*)
declare i64 @shahin_array_push_move(i8*, i8*, i64)
declare i64 @shahin_array_replace_move(i8*, i64, i8*, i64, i8*)
declare i64 @shahin_array_take(i8*, i64, i8*, i64)
declare i64 @shahin_array_remove_drop(i8*, i64, i64, i8*)
declare i8* @shahin_array_element_ptr(i8*, i64)
declare i8* @shahin_array_element_handle(i8*, i64)
declare i8* @shahin_array_element_box(i8*, i64, i64)
declare void @shahin_dict_free(i8*)
declare i8* @shahin_array_get(i8*, i64)
declare void @shahin_array_set(i8*, i64, i8*)
declare void @shahin_array_set_owned(i8*, i64, i8*)
declare i64 @shahin_array_length(i8*)
declare i64 @shahin_array_element_size(i8*)
declare i8* @shahin_array_new_typed(i64, i64)
declare void @shahin_array_copy_in(i8*, i64, i8*, i64)
declare i8* @shahin_array_push(i8*, i8*)
declare i8* @shahin_array2d_new(i64, i64)
declare i64 @shahin_array2d_get(i8*, i64, i64)
declare i64 @shahin_array2d_set(i8*, i64, i64, i64)
declare i64 @shahin_array2d_rows(i8*)
declare i64 @shahin_array2d_cols(i8*)
declare i64 @shahin_array2d_free(i8*)
declare void @shahin_bounds_check(i64, i64, i8*)
declare i8* @shahin_dict_new()
declare i8* @shahin_dict_new_owned(i8*)
declare void @shahin_dict_add(i8*, i8*, i8*)
declare i64 @shahin_dict_add_owned(i8*, i8*, i8*, i8*)
declare i8* @shahin_dict_get(i8*, i8*)
declare i1 @shahin_dict_contains(i8*, i8*)
declare void @shahin_dict_delete(i8*, i8*)
declare i64 @shahin_dict_count(i8*)
declare i64 @shahin_strlen(i8*)
declare i8* @shahin_string_substring(i8*, i64, i64)
declare i8* @shahin_string_concat(i8*, i8*)
declare i64 @shahin_string_empty(i8*)
declare i64 @shahin_string_find(i8*, i8*)
declare i8* @shahin_string_replace(i8*, i8*, i8*)
declare i64 @shahin_string_to_number(i8*)
declare i8* @shahin_number_to_string(i64)
declare i8* @shahin_bool_to_string(i64)
declare i64 @shahin_get_time()
declare i64 @shahin_get_time_ms()
declare void @shahin_time_sleep(i64)
declare double @shahin_math_sin(double)
declare double @shahin_math_cos(double)
declare double @shahin_math_tan(double)
declare double @shahin_math_sqrt(double)
declare double @shahin_math_abs(double)
declare double @shahin_math_pow(double, double)
declare double @shahin_math_round(double)
declare double @shahin_math_floor(double)
declare double @shahin_math_ceil(double)
declare void @shahin_random_seed(i64)
declare double @shahin_random_float()
declare i64 @shahin_random_int(i64, i64)
declare i8* @shahin_char_to_string(i64)
declare i1 @shahin_str_compare(i8*, i8*)
declare i8* @shahin_str_merge(i8*, i8*)
declare i8* @shahin_str_copy(i8*)
declare void @shahin_show_error(i8*)
declare double @shahin_string_to_double(i8*)
declare i8* @w_x642x64ax645x647_x646x635_x627x644x645x641x631x62fx647(i64)

; Arabic stdlib function implementations
define void @w_x627x637x628x639_x639x62fx62f(i64 %value) {
entry:
  call void @print_i64(i64 %value)
  ret void
}

define { i64, i1 } @w_x627x628x62dx62b(i64 %param_0) {
entry:
  %0 = alloca i64, align 8
  store i64 %param_0, i64* %0
  %1 = alloca i1, align 1
  %2 = alloca { i64, i1 }, align 8
  %3 = alloca { i64, i1 }, align 8
  br label %block_0
  block_0:
  %4 = load i64, i64* %0
  %5 = icmp eq i64 %4, 1
  store i1 %5, i1* %1
  %6 = load i1, i1* %1
  switch i1 %6, label %block_3 [
    i1 1, label %block_2
  ]
  block_1:
  %7 = getelementptr { i64, i1 }, { i64, i1 }* %3, i32 0, i32 1
  %8 = trunc i64 1 to i1
  store i1 %8, i1* %7
  %9 = getelementptr { i64, i1 }, { i64, i1 }* %3, i32 0, i32 0
  store i64 0, i64* %9
  %10 = load { i64, i1 }, { i64, i1 }* %3
  ret { i64, i1 } %10
  block_2:
  %11 = getelementptr { i64, i1 }, { i64, i1 }* %2, i32 0, i32 1
  %12 = trunc i64 0 to i1
  store i1 %12, i1* %11
  %13 = getelementptr { i64, i1 }, { i64, i1 }* %2, i32 0, i32 0
  store i64 42, i64* %13
  %14 = load { i64, i1 }, { i64, i1 }* %2
  ret { i64, i1 } %14
  block_3:
  br label %block_1

}
define i64 @shahin_main() {
entry:
  %0 = alloca { i64, i1 }, align 8
  %1 = alloca i64, align 8
  %2 = alloca i64, align 8
  %3 = alloca i64, align 8
  %4 = alloca i64, align 8
  %5 = alloca { i64, i1 }, align 8
  %6 = alloca i64, align 8
  %7 = alloca i64, align 8
  %8 = alloca i64, align 8
  store { i64, i1 } zeroinitializer, { i64, i1 }* %0
  store { i64, i1 } zeroinitializer, { i64, i1 }* %5
  br label %block_0
  block_0:
  %tmp_9 = call { i64, i1 } @w_x627x628x62dx62b(i64 1)
  store { i64, i1 } %tmp_9, { i64, i1 }* %0
  br label %block_1
  block_1:
  %10 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 1
  %11 = load i1, i1* %10
  %12 = zext i1 %11 to i64
  store i64 %12, i64* %1
  %13 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 0
  %14 = load i64, i64* %13
  store i64 %14, i64* %2
  %15 = load i64, i64* %1
  switch i64 %15, label %block_4 [
    i64 0, label %block_3
  ]
  block_2:
  %tmp_16 = call { i64, i1 } @w_x627x628x62dx62b(i64 5)
  store { i64, i1 } %tmp_16, { i64, i1 }* %5
  br label %block_9
  block_3:
  %17 = load i64, i64* %2
  call void @print_i64(i64 %17)
  br label %block_5
  block_4:
  %18 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 1
  %19 = load i1, i1* %18
  %20 = zext i1 %19 to i64
  store i64 %20, i64* %3
  %21 = load i64, i64* %3
  switch i64 %21, label %block_7 [
    i64 1, label %block_6
  ]
  block_5:
  br label %block_2
  block_6:
  %22 = sub i64 0, 1
  store i64 %22, i64* %4
  %23 = load i64, i64* %4
  call void @print_i64(i64 %23)
  br label %block_8
  block_7:
  br label %block_2
  block_8:
  br label %block_2
  block_9:
  %24 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 1
  %25 = load i1, i1* %24
  %26 = zext i1 %25 to i64
  store i64 %26, i64* %6
  %27 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 0
  %28 = load i64, i64* %27
  store i64 %28, i64* %7
  %29 = load i64, i64* %6
  switch i64 %29, label %block_12 [
    i64 0, label %block_11
  ]
  block_10:
  ret i64 0
  block_11:
  %30 = load i64, i64* %7
  call void @print_i64(i64 %30)
  br label %block_13
  block_12:
  %31 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 1
  %32 = load i1, i1* %31
  %33 = zext i1 %32 to i64
  store i64 %33, i64* %8
  %34 = load i64, i64* %8
  switch i64 %34, label %block_15 [
    i64 1, label %block_14
  ]
  block_13:
  br label %block_10
  block_14:
  call void @print_i64(i64 0)
  br label %block_16
  block_15:
  br label %block_10
  block_16:
  br label %block_10

}

; Main wrapper function
define i32 @main() {
entry:
  %result = call i64 @shahin_main()
  %result_i32 = trunc i64 %result to i32
  ret i32 %result_i32
}