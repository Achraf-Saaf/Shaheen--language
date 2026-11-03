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

define { i64, i1 } @w_x627x628x62dx62b_x639x645x631(i64 %param_0) {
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
  store i64 30, i64* %13
  %14 = load { i64, i1 }, { i64, i1 }* %2
  ret { i64, i1 } %14
  block_3:
  br label %block_1

}
define { { i64, i8* }, i1 } @w_x627x642x633x645(i64 %param_0, i64 %param_1) {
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
  %23 = getelementptr [7 x i8], [7 x i8]* @.str.0, i32 0, i32 0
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
  %0 = alloca { i64, i1 }, align 8
  %1 = alloca i64, align 8
  %2 = alloca i64, align 8
  %3 = alloca i64, align 8
  %4 = alloca i64, align 8
  %5 = alloca { i64, i1 }, align 8
  %6 = alloca i64, align 8
  %7 = alloca i64, align 8
  %8 = alloca i64, align 8
  %9 = alloca i64, align 8
  %10 = alloca { { i64, i8* }, i1 }, align 8
  %11 = alloca i64, align 8
  %12 = alloca i64, align 8
  %13 = alloca i64, align 8
  %14 = alloca i64, align 8
  %15 = alloca i64, align 8
  %16 = alloca { { i64, i8* }, i1 }, align 8
  %17 = alloca i64, align 8
  %18 = alloca i64, align 8
  %19 = alloca i64, align 8
  %20 = alloca i64, align 8
  %21 = alloca i64, align 8
  %22 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %10 , i32 0
  store i8* null, i8** %22
  %23 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %16 , i32 0
  store i8* null, i8** %23
  br label %block_0
  block_0:
  %tmp_24 = call { i64, i1 } @w_x627x628x62dx62b_x639x645x631(i64 1)
  store { i64, i1 } %tmp_24, { i64, i1 }* %0
  br label %block_2
  block_1:
  %tmp_25 = call { i64, i1 } @w_x627x628x62dx62b_x639x645x631(i64 9)
  store { i64, i1 } %tmp_25, { i64, i1 }* %5
  br label %block_10
  block_2:
  %26 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 1
  %27 = load i1, i1* %26
  %28 = zext i1 %27 to i64
  store i64 %28, i64* %1
  %29 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 0
  %30 = load i64, i64* %29
  store i64 %30, i64* %2
  %31 = load i64, i64* %1
  switch i64 %31, label %block_4 [
    i64 0, label %block_3
  ]
  block_3:
  %32 = load i64, i64* %2
  call void @print_i64(i64 %32)
  br label %block_5
  block_4:
  %33 = getelementptr { i64, i1 }, { i64, i1 }* %0, i32 0, i32 1
  %34 = load i1, i1* %33
  %35 = zext i1 %34 to i64
  store i64 %35, i64* %3
  %36 = load i64, i64* %3
  switch i64 %36, label %block_7 [
    i64 1, label %block_6
  ]
  block_5:
  br label %block_1
  block_6:
  %37 = sub i64 0, 1
  store i64 %37, i64* %4
  %38 = load i64, i64* %4
  call void @print_i64(i64 %38)
  br label %block_8
  block_7:
  br label %block_1
  block_8:
  br label %block_1
  block_9:
  %tmp_39 = call { { i64, i8* }, i1 } @w_x627x642x633x645(i64 100, i64 4)
  store { { i64, i8* }, i1 } %tmp_39, { { i64, i8* }, i1 }* %10
  br label %block_18
  block_10:
  %40 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 1
  %41 = load i1, i1* %40
  %42 = zext i1 %41 to i64
  store i64 %42, i64* %6
  %43 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 0
  %44 = load i64, i64* %43
  store i64 %44, i64* %7
  %45 = load i64, i64* %6
  switch i64 %45, label %block_12 [
    i64 0, label %block_11
  ]
  block_11:
  %46 = load i64, i64* %7
  call void @print_i64(i64 %46)
  br label %block_13
  block_12:
  %47 = getelementptr { i64, i1 }, { i64, i1 }* %5, i32 0, i32 1
  %48 = load i1, i1* %47
  %49 = zext i1 %48 to i64
  store i64 %49, i64* %8
  %50 = load i64, i64* %8
  switch i64 %50, label %block_15 [
    i64 1, label %block_14
  ]
  block_13:
  br label %block_9
  block_14:
  %51 = sub i64 0, 2
  store i64 %51, i64* %9
  %52 = load i64, i64* %9
  call void @print_i64(i64 %52)
  br label %block_16
  block_15:
  br label %block_9
  block_16:
  br label %block_9
  block_17:
  %tmp_53 = call { { i64, i8* }, i1 } @w_x627x642x633x645(i64 1, i64 0)
  store { { i64, i8* }, i1 } %tmp_53, { { i64, i8* }, i1 }* %16
  br label %block_26
  block_18:
  %54 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %10, i32 0, i32 1
  %55 = load i1, i1* %54
  %56 = zext i1 %55 to i64
  store i64 %56, i64* %11
  %57 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %10, i32 0, i32 0, i32 0
  %58 = load i64, i64* %57
  store i64 %58, i64* %12
  %59 = load i64, i64* %11
  switch i64 %59, label %block_20 [
    i64 0, label %block_19
  ]
  block_19:
  %60 = load i64, i64* %12
  call void @print_i64(i64 %60)
  br label %block_21
  block_20:
  %61 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %10, i32 0, i32 1
  %62 = load i1, i1* %61
  %63 = zext i1 %62 to i64
  store i64 %63, i64* %13
  %64 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %10, i32 0, i32 0, i32 1
  %65 = load i8*, i8** %64
  store i8* %65, i8** %14
  %66 = getelementptr i8*, i8** %14 , i32 0
  %67 = load i8*, i8** %66
  %68 = call i8* @shahin_strdup(i8* %67)
  store i8* %68, i8** %66
  %69 = load i64, i64* %13
  switch i64 %69, label %block_23 [
    i64 1, label %block_22
  ]
  block_21:
  br label %block_17
  block_22:
  %70 = sub i64 0, 3
  store i64 %70, i64* %15
  %71 = load i64, i64* %15
  call void @print_i64(i64 %71)
  br label %block_24
  block_23:
  br label %block_17
  block_24:
  br label %block_17
  block_25:
  ret i64 0
  block_26:
  %72 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %16, i32 0, i32 1
  %73 = load i1, i1* %72
  %74 = zext i1 %73 to i64
  store i64 %74, i64* %17
  %75 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %16, i32 0, i32 0, i32 0
  %76 = load i64, i64* %75
  store i64 %76, i64* %18
  %77 = load i64, i64* %17
  switch i64 %77, label %block_28 [
    i64 0, label %block_27
  ]
  block_27:
  %78 = load i64, i64* %18
  call void @print_i64(i64 %78)
  br label %block_29
  block_28:
  %79 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %16, i32 0, i32 1
  %80 = load i1, i1* %79
  %81 = zext i1 %80 to i64
  store i64 %81, i64* %19
  %82 = getelementptr { { i64, i8* }, i1 }, { { i64, i8* }, i1 }* %16, i32 0, i32 0, i32 1
  %83 = load i8*, i8** %82
  store i8* %83, i8** %20
  %84 = getelementptr i8*, i8** %20 , i32 0
  %85 = load i8*, i8** %84
  %86 = call i8* @shahin_strdup(i8* %85)
  store i8* %86, i8** %84
  %87 = load i64, i64* %19
  switch i64 %87, label %block_31 [
    i64 1, label %block_30
  ]
  block_29:
  br label %block_25
  block_30:
  %88 = sub i64 0, 4
  store i64 %88, i64* %21
  %89 = load i64, i64* %21
  call void @print_i64(i64 %89)
  br label %block_32
  block_31:
  br label %block_25
  block_32:
  br label %block_25

}

; Main wrapper function
define i32 @main() {
entry:
  %result = call i64 @shahin_main()
  %result_i32 = trunc i64 %result to i32
  ret i32 %result_i32
}
@.str.0 = private constant [7 x i8] c"\d8\b5\d9\81\d8\b1\00"
