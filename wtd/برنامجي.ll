; ModuleID = 'برنامجي_الاول.sha'
source_filename = "برنامجي_الاول.sha"
target datalayout = "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-windows-msvc"

@.fmt_int = private constant [4 x i8] c"%d\0A\00"
declare i32 @printf(i8* nocapture, ...)

define dso_local i32 @main() {
entry:
  %s = alloca i64, align 8
  store i64 0, i64* %s, align 8
  br label %while.cond.0
while.cond.0:
  %t1 = load i64, i64* %s, align 8
  %t0 = icmp slt i64 %t1, 10
  br i1 %t0, label %while.body.1, label %while.end.2
while.body.1:
  %t2 = load i64, i64* %s, align 8
  %t3 = add i64 %t2, 1
  store i64 %t3, i64* %s, align 8
  br label %while.cond.0
while.end.2:
  %rptt4 = alloca i64, align 8
  store i64 0, i64* %rptt4, align 8
  br label %repeat.cond.3
repeat.cond.3:
  %t5 = load i64, i64* %rptt4, align 8
  %t6 = icmp slt i64 %t5, 5
  br i1 %t6, label %repeat.body.4, label %repeat.end.5
repeat.body.4:
  %ss = alloca i64, align 8
  store i64 1, i64* %ss, align 8
  %t7 = add i64 %t5, 1
  store i64 %t7, i64* %rptt4, align 8
  br label %repeat.cond.3
repeat.end.5:
  ret i32 0
}