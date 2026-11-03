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

define { { i64, i8* }, i1 } @w_x642x633x645x647(i64 %param_0, i64 %param_1) {
entry:
  %0 = alloca i64, align 8
  store i64 %param_0, i64* %0
  %1 = alloca i64, align 8
  store i64 %param_1, i64* %1
  %2 = alloca i1, align 1
  %3 = alloca { { i64, i8* }, i1 }, align 8
  %4 = alloca i64, align 8
  %5 = alloca { { i64, i8* }, i1 }, align 8
  %6 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %3 , i32 0
  store i8* null, i8** %6
  %7 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %5 , i32 0
  store i8* null, i8** %7
  br label %block_0
  block_0:
  %8 = load i64, i64* %1
  %9 = icmp eq i64 %8, 0
  store i1 %9, i1* %2
  %10 = load i1, i1* %2
  switch i1 %10, label %block_3 [
    i1 1, label %block_2
  ]
  block_1:
  %11 = load i64, i64* %0
  %12 = load i64, i64* %1
  %13 = sdiv i64 %11, %12
  store i64 %13, i64* %4
  %14 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %5, i32 0, i32 1
  %15 = trunc i64 0 to i1
  store i1 %15, i1* %14
  %16 = load i64, i64* %4
  %17 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %5, i32 0, i32 0, i32 0
  store i64 %16, i64* %17
  %18 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %5, i32 0, i32 0, i32 1
  store i64 0, i8** %18
  %19 = load { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %5
  ret { { i64, i8* }, i1 } %19
  block_2:
  %20 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %3, i32 0, i32 1
  %21 = trunc i64 1 to i1
  store i1 %21, i1* %20
  %22 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %3, i32 0, i32 0, i32 0
  store i64 0, i64* %22
  %23 = getelementptr [23 x i8], [23 x i8]* @.str.0, i32 0, i32 0
  %24 = call i8* @shahin_strdup(i8* %23)
  %25 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %3, i32 0, i32 0, i32 1
  store i8* %24, i8** %25
  %26 = load { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %3
  ret { { i64, i8* }, i1 } %26
  block_3:
  br label %block_1

}
define i64 @shahin_main() {
entry:
  %0 = alloca { { i64, i8* }, i1 }, align 8
  %1 = alloca i64, align 8
  %2 = alloca i64, align 8
  %3 = alloca i64, align 8
  %4 = alloca i64, align 8
  %5 = alloca i64, align 8
  %6 = alloca { { i64, i8* }, i1 }, align 8
  %7 = alloca i64, align 8
  %8 = alloca i64, align 8
  %9 = alloca i64, align 8
  %10 = alloca i64, align 8
  %11 = alloca i64, align 8
  %12 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %0 , i32 0
  store i8* null, i8** %12
  %13 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %6 , i32 0
  store i8* null, i8** %13
  br label %block_0
  block_0:
  %tmp_14 = call { { i64, i8* }, i1 } @w_x642x633x645x647(i64 10, i64 2)
  store { { i64, i8* }, i1 } %tmp_14, { { i64, i8* }, i1 }* %0
  br label %block_2
  block_1:
  %tmp_15 = call { { i64, i8* }, i1 } @w_x642x633x645x647(i64 3, i64 0)
  store { { i64, i8* }, i1 } %tmp_15, { { i64, i8* }, i1 }* %6
  br label %block_10
  block_2:
  %16 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %0, i32 0, i32 1
  %17 = load i1, i1* %16
  %18 = zext i1 %17 to i64
  store i64 %18, i64* %1
  %19 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %0, i32 0, i32 0, i32 0
  %20 = load i64, i64* %19
  store i64 %20, i64* %2
  %21 = load i64, i64* %1
  switch i64 %21, label %block_4 [
    i64 0, label %block_3
  ]
  block_3:
  %22 = load i64, i64* %2
  call void @print_i64(i64 %22)
  br label %block_5
  block_4:
  %23 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %0, i32 0, i32 1
  %24 = load i1, i1* %23
  %25 = zext i1 %24 to i64
  store i64 %25, i64* %3
  %26 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %0, i32 0, i32 0, i32 1
  %27 = load i8*, i8** %26
  store i8* %27, i8** %4
  %28 = getelementptr i8*, i8** %4 , i32 0
  %29 = load i8*, i8** %28
  %30 = call i8* @shahin_strdup(i8* %29)
  store i8* %30, i8** %28
  %31 = load i64, i64* %3
  switch i64 %31, label %block_7 [
    i64 1, label %block_6
  ]
  block_5:
  br label %block_1
  block_6:
  %32 = sub i64 0, 9
  store i64 %32, i64* %5
  %33 = load i64, i64* %5
  call void @print_i64(i64 %33)
  br label %block_8
  block_7:
  br label %block_1
  block_8:
  br label %block_1
  block_9:
  ret i64 0
  block_10:
  %34 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %6, i32 0, i32 1
  %35 = load i1, i1* %34
  %36 = zext i1 %35 to i64
  store i64 %36, i64* %7
  %37 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %6, i32 0, i32 0, i32 0
  %38 = load i64, i64* %37
  store i64 %38, i64* %8
  %39 = load i64, i64* %7
  switch i64 %39, label %block_12 [
    i64 0, label %block_11
  ]
  block_11:
  %40 = load i64, i64* %8
  call void @print_i64(i64 %40)
  br label %block_13
  block_12:
  %41 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %6, i32 0, i32 1
  %42 = load i1, i1* %41
  %43 = zext i1 %42 to i64
  store i64 %43, i64* %9
  %44 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %6, i32 0, i32 0, i32 1
  %45 = load i8*, i8** %44
  store i8* %45, i8** %10
  %46 = getelementptr i8*, i8** %10 , i32 0
  %47 = load i8*, i8** %46
  %48 = call i8* @shahin_strdup(i8* %47)
  store i8* %48, i8** %46
  %49 = load i64, i64* %9
  switch i64 %49, label %block_15 [
    i64 1, label %block_14
  ]
  block_13:
  br label %block_9
  block_14:
  %50 = sub i64 0, 7
  store i64 %50, i64* %11
  %51 = load i64, i64* %11
  call void @print_i64(i64 %51)
  br label %block_16
  block_15:
  br label %block_9
  block_16:
  br label %block_9

}

; Main wrapper function
define i32 @main() {
entry:
  %result = call i64 @shahin_main()
  %result_i32 = trunc i64 %result to i32
  ret i32 %result_i32
}
@.str.0 = private constant [23 x i8] c"\d9\82\d8\b3\d9\85\d8\a9\20\d8\b9\d9\84\d9\89\20\d8\b5\d9\81\d8\b1\00"
