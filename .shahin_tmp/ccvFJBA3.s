	.file	"runtime.c"
	.text
	.p2align 4
	.def	utf8_decode_at;	.scl	3;	.type	32;	.endef
	.seh_proc	utf8_decode_at
utf8_decode_at:
	.seh_endprologue
	movq	%rdx, %r8
	movq	(%rdx), %rdx
	movq	%rcx, %r9
	movzbl	(%rcx,%rdx), %eax
	movq	%rax, %rcx
	testb	%al, %al
	jns	.L2
	movl	%eax, %r10d
	andl	$-32, %r10d
	cmpb	$-64, %r10b
	je	.L7
	movl	%eax, %r10d
	andl	$-16, %r10d
	cmpb	$-32, %r10b
	je	.L8
	andl	$-8, %ecx
	cmpb	$-16, %cl
	je	.L9
.L2:
	addq	$1, %rdx
.L4:
	movq	%rdx, (%r8)
	ret
	.p2align 4,,10
	.p2align 3
.L7:
	movzbl	1(%r9,%rdx), %ecx
	salq	$6, %rax
	addq	$2, %rdx
	andl	$1984, %eax
	movq	%rdx, (%r8)
	andl	$63, %ecx
	orq	%rcx, %rax
	ret
	.p2align 4,,10
	.p2align 3
.L9:
	movzbl	3(%r9,%rdx), %ecx
	salq	$18, %rax
	andl	$1835008, %eax
	andl	$63, %ecx
	orq	%rax, %rcx
	movzbl	1(%r9,%rdx), %eax
	salq	$12, %rax
	andl	$258048, %eax
	orq	%rax, %rcx
	movzbl	2(%r9,%rdx), %eax
	addq	$4, %rdx
	salq	$6, %rax
	andl	$4032, %eax
	orq	%rcx, %rax
	jmp	.L4
	.p2align 4,,10
	.p2align 3
.L8:
	movzbl	2(%r9,%rdx), %ecx
	salq	$12, %rax
	movzwl	%ax, %eax
	andl	$63, %ecx
	orq	%rax, %rcx
	movzbl	1(%r9,%rdx), %eax
	addq	$3, %rdx
	salq	$6, %rax
	andl	$4032, %eax
	orq	%rcx, %rax
	jmp	.L4
	.seh_endproc
	.p2align 4
	.def	untrack_allocation;	.scl	3;	.type	32;	.endef
	.seh_proc	untrack_allocation
untrack_allocation:
	.seh_endprologue
	movq	%rcx, %rax
	testq	%rcx, %rcx
	je	.L10
	movq	memory_head(%rip), %rcx
	testq	%rcx, %rcx
	je	.L10
	leaq	memory_head(%rip), %rdx
	jmp	.L13
	.p2align 5
	.p2align 4,,10
	.p2align 3
.L12:
	leaq	24(%rcx), %rdx
	movq	24(%rcx), %rcx
	testq	%rcx, %rcx
	je	.L10
.L13:
	cmpq	%rax, (%rcx)
	jne	.L12
	movq	8(%rcx), %rax
	addq	%rax, total_freed(%rip)
	movq	24(%rcx), %rax
	movq	%rax, (%rdx)
	jmp	free
	.p2align 4,,10
	.p2align 3
.L10:
	ret
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC0:
	.ascii "Error: dictionary size overflow\12\0"
	.text
	.p2align 4
	.def	shahin_dict_add_impl;	.scl	3;	.type	32;	.endef
	.seh_proc	shahin_dict_add_impl
shahin_dict_add_impl:
	pushq	%r12
	.seh_pushreg	%r12
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	%rcx, %rdi
	movq	%rdx, %rsi
	movq	%r8, %r12
	testq	%rcx, %rcx
	je	.L24
	testq	%rdx, %rdx
	je	.L24
	movq	(%rcx), %rbp
	testq	%rbp, %rbp
	je	.L25
	movq	%rbp, %rbx
	jmp	.L28
	.p2align 4,,10
	.p2align 3
.L26:
	movq	16(%rbx), %rbx
	testq	%rbx, %rbx
	je	.L25
.L28:
	movq	(%rbx), %rcx
	movq	%rsi, %rdx
	call	strcmp
	testl	%eax, %eax
	jne	.L26
	movq	8(%rbx), %rcx
	movq	%r12, 8(%rbx)
	cmpq	%rcx, %r12
	je	.L27
	movq	16(%rdi), %rax
	testq	%rax, %rax
	je	.L27
	call	*%rax
.L27:
	movl	$1, %eax
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	ret
.L44:
	call	free
	movq	%rbx, %rcx
	call	free
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$32, %r8d
	movl	$1, %edx
	leaq	.LC0(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	.p2align 4
	.p2align 3
.L24:
	xorl	%eax, %eax
.L45:
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	ret
	.p2align 4,,10
	.p2align 3
.L25:
	movl	$24, %ecx
	call	malloc
	movq	%rax, %rbx
	testq	%rax, %rax
	je	.L24
	movq	%rsi, %rcx
	call	strdup
	movq	%rax, (%rbx)
	movq	%rax, %rcx
	testq	%rax, %rax
	je	.L43
	movabsq	$9223372036854775807, %rdx
	movq	8(%rdi), %rax
	cmpq	%rdx, %rax
	je	.L44
	addq	$1, %rax
	movq	%r12, 8(%rbx)
	movq	%rbp, 16(%rbx)
	movq	%rbx, (%rdi)
	movq	%rax, 8(%rdi)
	jmp	.L27
.L43:
	movq	%rbx, %rcx
	call	free
	xorl	%eax, %eax
	jmp	.L45
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC1:
	.ascii "\12=== MEMORY LEAK DETECTED! ===\12\0"
.LC2:
	.ascii "Lost memory: %lld bytes\12\0"
.LC3:
	.ascii "  - #%lld: %zu bytes at %p\12\0"
.LC4:
	.ascii "  ... and more\12\0"
	.align 8
.LC5:
	.ascii "============================\12\12\0"
	.text
	.p2align 4
	.globl	shahin_check_leaks
	.def	shahin_check_leaks;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_check_leaks
shahin_check_leaks:
	pushq	%r13
	.seh_pushreg	%r13
	pushq	%r12
	.seh_pushreg	%r12
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	movq	total_freed(%rip), %rax
	cmpq	%rax, total_allocated(%rip)
	jne	.L63
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	ret
	.p2align 4,,10
	.p2align 3
.L63:
	movq	__imp___acrt_iob_func(%rip), %r13
	movl	$2, %ecx
	call	*%r13
	movl	$31, %r8d
	movl	$1, %edx
	leaq	.LC1(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movq	total_allocated(%rip), %rbx
	movl	$2, %ecx
	subq	total_freed(%rip), %rbx
	call	*%r13
	movq	%rbx, %r8
	leaq	.LC2(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movq	memory_head(%rip), %rbx
	testq	%rbx, %rbx
	je	.L52
	xorl	%esi, %esi
	.p2align 4
	.p2align 3
.L49:
	movq	(%rbx), %r12
	movq	8(%rbx), %rbp
	movl	$2, %ecx
	addl	$1, %esi
	movq	16(%rbx), %rdi
	call	*%r13
	movq	%r12, 32(%rsp)
	movq	%rbp, %r9
	leaq	.LC3(%rip), %rdx
	movq	%rdi, %r8
	movq	%rax, %rcx
	call	__mingw_fprintf
	movq	24(%rbx), %rbx
	testq	%rbx, %rbx
	je	.L52
	cmpl	$10, %esi
	jne	.L49
	testq	%rbx, %rbx
	je	.L52
	movl	$2, %ecx
	call	*%r13
	movl	$15, %r8d
	movl	$1, %edx
	leaq	.LC4(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
.L52:
	movl	$2, %ecx
	call	*%r13
	movl	$30, %r8d
	movl	$1, %edx
	leaq	.LC5(%rip), %rcx
	movq	%rax, %r9
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	jmp	fwrite
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC6:
	.ascii "\12========================================\12\0"
	.align 8
.LC7:
	.ascii "\342\235\214 \330\256\330\267\330\243 \331\201\331\212 \330\255\330\254\331\205 \330\247\331\204\330\260\330\247\331\203\330\261\330\251\12\0"
.LC8:
	.ascii "\330\255\330\254\331\205 \330\247\331\204\330\267\331\204\330\250: %lld\12\0"
.LC9:
	.ascii "\330\247\331\204\330\255\330\257 \330\247\331\204\330\243\331\202\330\265\331\211: %d\12\0"
	.align 8
.LC10:
	.ascii "========================================\12\0"
	.text
	.p2align 4
	.def	check_size_safe.part.0;	.scl	3;	.type	32;	.endef
	.seh_proc	check_size_safe.part.0
check_size_safe.part.0:
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rcx, %rsi
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$38, %r8d
	movl	$1, %edx
	leaq	.LC7(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC8(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movl	$1048576, %r8d
	leaq	.LC9(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movl	$41, %r8d
	movl	$1, %edx
	leaq	.LC10(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	xorl	%eax, %eax
	addq	$40, %rsp
	popq	%rbx
	popq	%rsi
	ret
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC11:
	.ascii "Error: array index out of bounds: %lld (length: %lld)\12\0"
	.text
	.p2align 4
	.def	shahin_array_index_is_valid;	.scl	3;	.type	32;	.endef
	.seh_proc	shahin_array_index_is_valid
shahin_array_index_is_valid:
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	movq	%rdx, %r8
	testq	%rcx, %rcx
	je	.L66
	cmpq	$0, 24(%rcx)
	je	.L66
	movq	(%rcx), %r9
	testq	%r9, %r9
	js	.L66
	movq	8(%rcx), %r10
	testq	%r10, %r10
	jle	.L66
	cmpq	%r10, %r9
	jg	.L66
	movq	16(%rcx), %rcx
	testq	%rcx, %rcx
	jle	.L66
	movabsq	$9223372036854775807, %rax
	xorl	%edx, %edx
	divq	%rcx
	cmpq	%r10, %rax
	jb	.L66
	testq	%r8, %r8
	js	.L67
	movl	$1, %eax
	cmpq	%r9, %r8
	jl	.L65
.L67:
	movq	%r8, 72(%rsp)
	movl	$2, %ecx
	movq	%r9, 40(%rsp)
	call	*__imp___acrt_iob_func(%rip)
	movq	40(%rsp), %r9
	movq	72(%rsp), %r8
	leaq	.LC11(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
.L66:
	xorl	%eax, %eax
.L65:
	addq	$56, %rsp
	ret
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC12:
	.ascii "\342\235\214 \330\256\330\267\330\243 \331\201\331\212 \330\247\331\204\330\260\330\247\331\203\330\261\330\251 (Memory Error)\12\0"
	.align 8
.LC13:
	.ascii "\331\205\330\255\330\247\331\210\331\204\330\251 \330\247\331\204\331\210\330\265\331\210\331\204 \331\204\331\205\331\210\331\202\330\271 \330\256\330\247\330\261\330\254 \330\255\330\257\331\210\330\257 \330\247\331\204\331\205\330\265\331\201\331\210\331\201\330\251!\12\0"
	.align 8
.LC14:
	.ascii "\330\247\331\204\331\205\331\210\331\202\330\271 \330\247\331\204\331\205\330\267\331\204\331\210\330\250: %lld\12\0"
	.align 8
.LC15:
	.ascii "\330\267\331\210\331\204 \330\247\331\204\331\205\330\265\331\201\331\210\331\201\330\251: %lld\12\0"
	.text
	.p2align 4
	.globl	panic_bounds_check
	.def	panic_bounds_check;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_bounds_check
panic_bounds_check:
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rdx, %rsi
	movq	%rcx, %rdi
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$46, %r8d
	movl	$1, %edx
	leaq	.LC12(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$73, %r8d
	movl	$1, %edx
	leaq	.LC13(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rdi, %r8
	leaq	.LC14(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC15(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.p2align 4
	.globl	check_bounds_safe
	.def	check_bounds_safe;	.scl	2;	.type	32;	.endef
	.seh_proc	check_bounds_safe
check_bounds_safe:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testq	%rcx, %rcx
	js	.L83
	cmpq	%rdx, %rcx
	jge	.L83
	movl	$1, %eax
	addq	$40, %rsp
	ret
.L83:
	call	panic_bounds_check
	nop
	.seh_endproc
	.p2align 4
	.globl	shahin_strlen
	.def	shahin_strlen;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_strlen
shahin_strlen:
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L88
	movzbl	(%rcx), %eax
	xorl	%edx, %edx
	testb	%al, %al
	je	.L84
	.p2align 5
	.p2align 4
	.p2align 3
.L87:
	andl	$-64, %eax
	cmpb	$-128, %al
	setne	%al
	addq	$1, %rcx
	movzbl	%al, %eax
	addq	%rax, %rdx
	movzbl	(%rcx), %eax
	testb	%al, %al
	jne	.L87
.L84:
	movq	%rdx, %rax
	ret
	.p2align 4,,10
	.p2align 3
.L88:
	xorl	%edx, %edx
	movq	%rdx, %rax
	ret
	.seh_endproc
	.p2align 4
	.globl	shahin_string_substring
	.def	shahin_string_substring;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_substring
shahin_string_substring:
	pushq	%r13
	.seh_pushreg	%r13
	pushq	%r12
	.seh_pushreg	%r12
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	movq	%rcx, %rsi
	testq	%rcx, %rcx
	je	.L102
	movzbl	(%rcx), %eax
	testb	%al, %al
	je	.L95
	xorl	%r9d, %r9d
	.p2align 5
	.p2align 4
	.p2align 3
.L97:
	andl	$-64, %eax
	cmpb	$-128, %al
	setne	%al
	addq	$1, %rcx
	movzbl	%al, %eax
	addq	%rax, %r9
	movzbl	(%rcx), %eax
	testb	%al, %al
	jne	.L97
	xorl	%r11d, %r11d
	testq	%rdx, %rdx
	cmovns	%rdx, %r11
	cmpq	%r9, %r8
	cmovle	%r8, %r9
	movq	%r9, %rbp
	cmpq	%r11, %r9
	jle	.L95
	movq	$0, 40(%rsp)
	testq	%rdx, %rdx
	jle	.L103
	xorl	%ebx, %ebx
	leaq	40(%rsp), %rdi
	.p2align 4
	.p2align 3
.L100:
	movq	%rdi, %rdx
	movq	%rsi, %rcx
	addq	$1, %rbx
	call	utf8_decode_at
	cmpq	%rbx, %r11
	jg	.L100
	movq	40(%rsp), %r13
	leaq	(%rsi,%r13), %r12
	.p2align 4
	.p2align 3
.L101:
	movq	%rdi, %rdx
	movq	%rsi, %rcx
	addq	$1, %r11
	call	utf8_decode_at
	cmpq	%r11, %rbp
	jne	.L101
	movq	40(%rsp), %rbx
	subq	%r13, %rbx
	leaq	1(%rbx), %rcx
	call	malloc
	movq	%rbx, %r8
	movq	%r12, %rdx
	movq	%rax, %rcx
	call	memcpy
	movb	$0, (%rax,%rbx)
	movq	%rax, %rcx
.L93:
	movq	%rcx, %rax
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	ret
	.p2align 4,,10
	.p2align 3
.L95:
	movl	$1, %ecx
	call	malloc
	movq	%rax, %rcx
	movb	$0, (%rax)
	movq	%rcx, %rax
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	ret
.L102:
	xorl	%ecx, %ecx
	jmp	.L93
.L103:
	movq	%rsi, %r12
	xorl	%r13d, %r13d
	leaq	40(%rsp), %rdi
	jmp	.L101
	.seh_endproc
	.p2align 4
	.globl	shahin_string_concat
	.def	shahin_string_concat;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_concat
shahin_string_concat:
	pushq	%r12
	.seh_pushreg	%r12
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	%rdx, %rax
	movq	%rcx, %rsi
	movq	%rdx, %rdi
	orq	%rcx, %rax
	je	.L118
	movq	%rdx, %rcx
	testq	%rsi, %rsi
	je	.L117
	movq	%rsi, %rcx
	testq	%rdx, %rdx
	je	.L117
	call	strlen
	movq	%rdi, %rcx
	movq	%rax, %rbp
	call	strlen
	leaq	1(%rbp,%rax), %rcx
	movq	%rax, %r12
	call	malloc
	movq	%rbp, %r8
	movq	%rsi, %rdx
	movq	%rax, %rbx
	movq	%rax, %rcx
	call	memcpy
	leaq	(%rbx,%rbp), %rcx
	leaq	1(%r12), %r8
	movq	%rdi, %rdx
	call	memcpy
	movq	%rbx, %rax
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	ret
	.p2align 4,,10
	.p2align 3
.L117:
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	jmp	strdup
	.p2align 4,,10
	.p2align 3
.L118:
	movl	$1, %ecx
	call	malloc
	movq	%rax, %rbx
	movb	$0, (%rax)
	movq	%rbx, %rax
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	ret
	.seh_endproc
	.p2align 4
	.globl	shahin_string_empty
	.def	shahin_string_empty;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_empty
shahin_string_empty:
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L121
	xorl	%eax, %eax
	cmpb	$0, (%rcx)
	sete	%al
	ret
	.p2align 4,,10
	.p2align 3
.L121:
	movl	$1, %eax
	ret
	.seh_endproc
	.p2align 4
	.globl	shahin_string_find
	.def	shahin_string_find;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_find
shahin_string_find:
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	%rcx, %rbx
	testq	%rcx, %rcx
	je	.L125
	testq	%rdx, %rdx
	je	.L125
	call	strstr
	testq	%rax, %rax
	je	.L125
	subq	%rbx, %rax
.L122:
	addq	$32, %rsp
	popq	%rbx
	ret
	.p2align 4,,10
	.p2align 3
.L125:
	movq	$-1, %rax
	jmp	.L122
	.seh_endproc
	.p2align 4
	.globl	shahin_string_replace
	.def	shahin_string_replace;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_replace
shahin_string_replace:
	pushq	%r15
	.seh_pushreg	%r15
	pushq	%r14
	.seh_pushreg	%r14
	pushq	%r13
	.seh_pushreg	%r13
	pushq	%r12
	.seh_pushreg	%r12
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	movq	%rcx, %rbx
	movq	%rdx, %rdi
	movq	%r8, %r12
	testq	%rcx, %rcx
	je	.L139
	testq	%rdx, %rdx
	je	.L128
	cmpb	$0, (%rdx)
	je	.L128
	movq	%rdx, %rcx
	call	strlen
	movq	%rax, %rbp
	testq	%r12, %r12
	je	.L140
	movq	%r12, %rcx
	call	strlen
	movq	%rax, %r13
	movq	%rax, %r14
.L130:
	movq	%rbx, %rcx
	xorl	%esi, %esi
	jmp	.L131
	.p2align 4,,10
	.p2align 3
.L132:
	addl	$1, %esi
	leaq	(%rax,%rbp), %rcx
.L131:
	movq	%rdi, %rdx
	call	strstr
	testq	%rax, %rax
	jne	.L132
	movq	%rbx, %rcx
	testl	%esi, %esi
	je	.L148
	call	strlen
	movslq	%esi, %rsi
	movq	%rbp, %rdx
	imulq	%rsi, %rdx
	imulq	%r14, %rsi
	subq	%rdx, %rax
	leaq	1(%rax,%rsi), %rcx
	call	malloc
	movq	%rax, 40(%rsp)
	cmpb	$0, (%rbx)
	je	.L126
	movq	%rax, %rsi
	jmp	.L137
	.p2align 4,,10
	.p2align 3
.L135:
	movq	%rax, %r15
	movq	%rsi, %rcx
	movq	%rbx, %rdx
	subq	%rbx, %r15
	movq	%r15, %r8
	addq	%r15, %rsi
	call	memcpy
	testq	%r12, %r12
	je	.L136
	movq	%rsi, %rcx
	movq	%r13, %r8
	movq	%r12, %rdx
	addq	%r13, %rsi
	call	memcpy
.L136:
	leaq	(%r14,%rbp), %rbx
	cmpb	$0, (%rbx)
	je	.L126
.L137:
	movq	%rdi, %rdx
	movq	%rbx, %rcx
	call	strstr
	movq	%rax, %r14
	testq	%rax, %rax
	jne	.L135
	movq	%rbx, %rdx
	movq	%rsi, %rcx
	call	strcpy
.L126:
	movq	40(%rsp), %rax
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	popq	%r14
	popq	%r15
	ret
	.p2align 4,,10
	.p2align 3
.L128:
	movq	%rbx, %rcx
.L148:
	addq	$56, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%rbp
	popq	%r12
	popq	%r13
	popq	%r14
	popq	%r15
	jmp	strdup
	.p2align 4,,10
	.p2align 3
.L140:
	xorl	%r14d, %r14d
	xorl	%r13d, %r13d
	jmp	.L130
	.p2align 4,,10
	.p2align 3
.L139:
	movq	$0, 40(%rsp)
	jmp	.L126
	.seh_endproc
	.p2align 4
	.globl	shahin_string_to_number
	.def	shahin_string_to_number;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_string_to_number
shahin_string_to_number:
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L150
	jmp	atoll
	.p2align 4,,10
	.p2align 3
.L150:
	xorl	%eax, %eax
	ret
	.seh_endproc
	.section .rdata,"dr"
.LC16:
	.ascii "%lld\0"
	.text
	.p2align 4
	.globl	shahin_number_to_string
	.def	shahin_number_to_string;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_number_to_string
shahin_number_to_string:
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rbx
	movl	$32, %ecx
	call	malloc
	movq	%rbx, %r9
	movl	$32, %edx
	leaq	.LC16(%rip), %r8
	movq	%rax, %rsi
	movq	%rax, %rcx
	call	__mingw_snprintf
	movq	%rsi, %rax
	addq	$40, %rsp
	popq	%rbx
	popq	%rsi
	ret
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC17:
	.ascii "\342\235\214 \330\256\330\267\330\243 \331\201\331\212 \330\247\331\204\331\210\330\265\331\210\331\204 \331\204\331\204\331\206\330\265 (String Index Error)\12\0"
	.align 8
.LC18:
	.ascii "\331\205\330\255\330\247\331\210\331\204\330\251 \330\247\331\204\331\210\330\265\331\210\331\204 \331\204\331\205\331\210\331\202\330\271 \330\256\330\247\330\261\330\254 \330\255\330\257\331\210\330\257 \330\247\331\204\331\206\330\265!\12\0"
.LC19:
	.ascii "\330\267\331\210\331\204 \330\247\331\204\331\206\330\265: %lld\12\0"
	.text
	.p2align 4
	.globl	panic_string_bounds_check
	.def	panic_string_bounds_check;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_string_bounds_check
panic_string_bounds_check:
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rdx, %rsi
	movq	%rcx, %rdi
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$59, %r8d
	movl	$1, %edx
	leaq	.LC17(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$65, %r8d
	movl	$1, %edx
	leaq	.LC18(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rdi, %r8
	leaq	.LC14(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC19(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.p2align 4
	.globl	check_string_bounds
	.def	check_string_bounds;	.scl	2;	.type	32;	.endef
	.seh_proc	check_string_bounds
check_string_bounds:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rax
	testq	%rcx, %rcx
	js	.L156
	cmpq	%rdx, %rcx
	jge	.L156
	addq	$40, %rsp
	ret
.L156:
	movq	%rax, %rcx
	call	panic_string_bounds_check
	nop
	.seh_endproc
	.p2align 4
	.globl	check_size_safe
	.def	check_size_safe;	.scl	2;	.type	32;	.endef
	.seh_proc	check_size_safe
check_size_safe:
	.seh_endprologue
	leaq	-1(%rcx), %rax
	cmpq	$1048575, %rax
	ja	.L159
	movl	$1, %eax
	ret
	.p2align 4,,10
	.p2align 3
.L159:
	jmp	check_size_safe.part.0
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC20:
	.ascii "\342\235\214 \330\256\330\267\330\243 \330\261\331\212\330\247\330\266\331\212: \330\247\331\204\331\202\330\263\331\205\330\251 \330\271\331\204\331\211 \330\265\331\201\330\261!\12\0"
	.align 8
.LC21:
	.ascii "\330\247\331\204\331\205\331\202\330\263\331\210\331\205 \330\271\331\204\331\212\331\207: %lld\12\0"
	.text
	.p2align 4
	.globl	panic_divide_by_zero
	.def	panic_divide_by_zero;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_divide_by_zero
panic_divide_by_zero:
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rcx, %rsi
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$51, %r8d
	movl	$1, %edx
	leaq	.LC20(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC21(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.p2align 4
	.globl	safe_div_i64
	.def	safe_div_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_div_i64
safe_div_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rax
	movq	%rdx, %rcx
	testq	%rdx, %rdx
	je	.L163
	cqto
	idivq	%rcx
	addq	$40, %rsp
	ret
.L163:
	call	panic_divide_by_zero
	nop
	.seh_endproc
	.p2align 4
	.globl	safe_rem_i64
	.def	safe_rem_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_rem_i64
safe_rem_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rax
	movq	%rdx, %r8
	testq	%rdx, %rdx
	je	.L166
	cqto
	idivq	%r8
	movq	%rdx, %rax
	addq	$40, %rsp
	ret
.L166:
	xorl	%ecx, %ecx
	call	panic_divide_by_zero
	nop
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC22:
	.ascii "\342\235\214 \330\256\330\267\330\243 \330\261\331\212\330\247\330\266\331\212: \330\252\330\254\330\247\331\210\330\262 \330\247\331\204\330\243\330\271\330\257\330\247\330\257 \330\247\331\204\330\265\330\255\331\212\330\255\330\251!\12\0"
.LC23:
	.ascii "\330\247\331\204\330\271\331\205\331\204\331\212\330\251: %s\12\0"
.LC24:
	.ascii "\330\247\331\204\331\202\331\212\331\205\330\251 \330\243: %lld\12\0"
.LC25:
	.ascii "\330\247\331\204\331\202\331\212\331\205\330\251 \330\250: %lld\12\0"
	.text
	.p2align 4
	.globl	panic_integer_overflow
	.def	panic_integer_overflow;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_integer_overflow
panic_integer_overflow:
	pushq	%rbp
	.seh_pushreg	%rbp
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rdx, %rdi
	movq	%r8, %rsi
	movq	%rcx, %rbp
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$65, %r8d
	movl	$1, %edx
	leaq	.LC22(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rbp, %r8
	leaq	.LC23(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movq	%rdi, %r8
	leaq	.LC24(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC25(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.section .rdata,"dr"
.LC26:
	.ascii "+\0"
	.text
	.p2align 4
	.globl	safe_add_i64
	.def	safe_add_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_add_i64
safe_add_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testq	%rdx, %rdx
	jle	.L169
	movabsq	$9223372036854775807, %rax
	subq	%rdx, %rax
	cmpq	%rcx, %rax
	jl	.L171
.L170:
	leaq	(%rdx,%rcx), %rax
	addq	$40, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L169:
	je	.L170
	movabsq	$-9223372036854775808, %rax
	subq	%rdx, %rax
	cmpq	%rcx, %rax
	jle	.L170
.L171:
	movq	%rdx, %r8
	movq	%rcx, %rdx
	leaq	.LC26(%rip), %rcx
	call	panic_integer_overflow
	nop
	.seh_endproc
	.section .rdata,"dr"
.LC27:
	.ascii "-\0"
	.text
	.p2align 4
	.globl	safe_sub_i64
	.def	safe_sub_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_sub_i64
safe_sub_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testq	%rdx, %rdx
	js	.L182
	je	.L177
	movabsq	$-9223372036854775808, %rax
	addq	%rdx, %rax
	cmpq	%rcx, %rax
	jg	.L178
.L177:
	movq	%rcx, %rax
	subq	%rdx, %rax
	addq	$40, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L182:
	movabsq	$9223372036854775807, %rax
	addq	%rdx, %rax
	cmpq	%rcx, %rax
	jge	.L177
.L178:
	movq	%rdx, %r8
	movq	%rcx, %rdx
	leaq	.LC27(%rip), %rcx
	call	panic_integer_overflow
	nop
	.seh_endproc
	.section .rdata,"dr"
.LC28:
	.ascii "*\0"
	.text
	.p2align 4
	.globl	safe_mul_i64
	.def	safe_mul_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_mul_i64
safe_mul_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rdx, %r8
	testq	%rcx, %rcx
	je	.L191
	testq	%rdx, %rdx
	je	.L191
	testq	%rcx, %rcx
	setg	%al
	testq	%rdx, %rdx
	setg	%dl
	testb	%al, %al
	je	.L185
	testb	%dl, %dl
	je	.L185
	movabsq	$9223372036854775807, %rax
	cqto
	idivq	%r8
	cmpq	%rax, %rcx
	jg	.L188
.L186:
	movq	%rcx, %rax
	imulq	%r8, %rax
	addq	$40, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L185:
	testq	%r8, %r8
	jns	.L187
	testb	%al, %al
	je	.L187
	movabsq	$-9223372036854775808, %rax
	cqto
	idivq	%rcx
	cmpq	%r8, %rax
	jg	.L188
	testq	%rcx, %rcx
	jns	.L186
.L189:
	movabsq	$9223372036854775807, %rax
	cqto
	idivq	%r8
	cmpq	%rcx, %rax
	jle	.L186
.L188:
	movq	%rcx, %rdx
	leaq	.LC28(%rip), %rcx
	call	panic_integer_overflow
	.p2align 4,,10
	.p2align 3
.L191:
	xorl	%eax, %eax
	addq	$40, %rsp
	ret
.L187:
	testq	%rcx, %rcx
	jns	.L190
	testb	%dl, %dl
	je	.L190
	movabsq	$-9223372036854775808, %rax
	cqto
	idivq	%r8
	cmpq	%rcx, %rax
	jg	.L188
	testq	%r8, %r8
	js	.L189
	jmp	.L186
.L190:
	testq	%r8, %rcx
	js	.L189
	jmp	.L186
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC29:
	.ascii "\342\235\214 \330\256\330\267\330\243 \330\261\331\212\330\247\330\266\331\212: \330\252\330\254\330\247\331\210\330\262 \330\255\330\257\331\210\330\257 \330\247\331\204\330\245\330\262\330\247\330\255\330\251!\0"
.LC30:
	.ascii "\330\247\331\204\331\202\331\212\331\205\330\251: %lld\12\0"
	.align 8
.LC31:
	.ascii "\331\205\331\202\330\257\330\247\330\261 \330\247\331\204\330\245\330\262\330\247\330\255\330\251: %lld\12\0"
.LC32:
	.ascii "\330\247\331\204\330\255\330\257 \330\247\331\204\330\243\331\202\330\265\331\211: 63\12\0"
	.text
	.p2align 4
	.globl	panic_shift_overflow
	.def	panic_shift_overflow;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_shift_overflow
panic_shift_overflow:
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rbx
	movq	%rdx, %rsi
	movq	%rcx, %rdi
	movl	$2, %ecx
	call	*%rbx
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movl	$58, %r8d
	movl	$1, %edx
	leaq	.LC29(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	movq	%rdi, %r8
	leaq	.LC30(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movq	%rsi, %r8
	leaq	.LC31(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rbx
	movl	$26, %r8d
	movl	$1, %edx
	leaq	.LC32(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rbx
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.p2align 4
	.globl	safe_shl_i64
	.def	safe_shl_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_shl_i64
safe_shl_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rax
	cmpq	$63, %rdx
	ja	.L207
	movl	%edx, %ecx
	salq	%cl, %rax
	addq	$40, %rsp
	ret
.L207:
	call	panic_shift_overflow
	nop
	.seh_endproc
	.p2align 4
	.globl	safe_shr_i64
	.def	safe_shr_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	safe_shr_i64
safe_shr_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rax
	cmpq	$63, %rdx
	ja	.L210
	movl	%edx, %ecx
	sarq	%cl, %rax
	addq	$40, %rsp
	ret
.L210:
	call	panic_shift_overflow
	nop
	.seh_endproc
	.section .rdata,"dr"
.LC33:
	.ascii "unknown\0"
	.align 8
.LC34:
	.ascii "\342\235\214 \330\256\330\267\330\243 \331\201\331\212 \330\247\331\204\330\260\330\247\331\203\330\261\330\251: \331\205\330\244\330\264\330\261 \331\201\330\247\330\261\330\272 (Null Pointer)!\12\0"
	.text
	.p2align 4
	.globl	panic_null_pointer
	.def	panic_null_pointer;	.scl	2;	.type	32;	.endef
	.seh_proc	panic_null_pointer
panic_null_pointer:
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	__imp___acrt_iob_func(%rip), %rsi
	movq	%rcx, %rbx
	movl	$2, %ecx
	call	*%rsi
	movl	$42, %r8d
	movl	$1, %edx
	leaq	.LC6(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	movl	$2, %ecx
	call	*%rsi
	movl	$66, %r8d
	movl	$1, %edx
	leaq	.LC34(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	testq	%rbx, %rbx
	movl	$2, %ecx
	leaq	.LC33(%rip), %rax
	cmove	%rax, %rbx
	call	*%rsi
	leaq	.LC23(%rip), %rdx
	movq	%rbx, %r8
	movq	%rax, %rcx
	call	__mingw_fprintf
	movl	$2, %ecx
	call	*%rsi
	leaq	.LC10(%rip), %rcx
	movl	$41, %r8d
	movl	$1, %edx
	movq	%rax, %r9
	call	fwrite
	movl	$1, %ecx
	call	exit
	nop
	.seh_endproc
	.p2align 4
	.globl	check_null_pointer
	.def	check_null_pointer;	.scl	2;	.type	32;	.endef
	.seh_proc	check_null_pointer
check_null_pointer:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L216
	movq	%rcx, %rax
	addq	$40, %rsp
	ret
.L216:
	movq	%rdx, %rcx
	call	panic_null_pointer
	nop
	.seh_endproc
	.section .rdata,"dr"
.LC35:
	.ascii "%lld\12\0"
	.text
	.p2align 4
	.globl	print_i64
	.def	print_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	print_i64
print_i64:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rdx
	leaq	.LC35(%rip), %rcx
	call	__mingw_printf
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.section .rdata,"dr"
.LC36:
	.ascii "%d\12\0"
	.text
	.p2align 4
	.globl	print_i32
	.def	print_i32;	.scl	2;	.type	32;	.endef
	.seh_proc	print_i32
print_i32:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movl	%ecx, %edx
	leaq	.LC36(%rip), %rcx
	call	__mingw_printf
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.section .rdata,"dr"
.LC37:
	.ascii "%f\12\0"
	.text
	.p2align 4
	.globl	print_float
	.def	print_float;	.scl	2;	.type	32;	.endef
	.seh_proc	print_float
print_float:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	pxor	%xmm1, %xmm1
	leaq	.LC37(%rip), %rcx
	cvtss2sd	%xmm0, %xmm1
	movq	%xmm1, %rdx
	call	__mingw_printf
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.p2align 4
	.globl	print_double
	.def	print_double;	.scl	2;	.type	32;	.endef
	.seh_proc	print_double
print_double:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	leaq	.LC37(%rip), %rcx
	movapd	%xmm0, %xmm1
	movq	%xmm0, %rdx
	call	__mingw_printf
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.section .rdata,"dr"
.LC38:
	.ascii "\330\265\330\255\331\212\330\255\0"
.LC39:
	.ascii "\330\256\330\267\330\247\0"
	.text
	.p2align 4
	.globl	print_i1
	.def	print_i1;	.scl	2;	.type	32;	.endef
	.seh_proc	print_i1
print_i1:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testl	%ecx, %ecx
	je	.L222
	leaq	.LC38(%rip), %rcx
	call	puts
.L223:
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.p2align 4,,10
	.p2align 3
.L222:
	leaq	.LC39(%rip), %rcx
	call	puts
	jmp	.L223
	.seh_endproc
	.section .rdata,"dr"
.LC40:
	.ascii "%p\12\0"
	.text
	.p2align 4
	.globl	print_ptr
	.def	print_ptr;	.scl	2;	.type	32;	.endef
	.seh_proc	print_ptr
print_ptr:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	movq	%rcx, %rdx
	leaq	.LC40(%rip), %rcx
	call	__mingw_printf
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.p2align 4
	.globl	print_str
	.def	print_str;	.scl	2;	.type	32;	.endef
	.seh_proc	print_str
print_str:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L226
	call	puts
.L226:
	movl	$1, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	%rax, %rcx
	addq	$40, %rsp
	jmp	fflush
	.seh_endproc
	.p2align 4
	.globl	read_i64
	.def	read_i64;	.scl	2;	.type	32;	.endef
	.seh_proc	read_i64
read_i64:
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	leaq	.LC16(%rip), %rcx
	leaq	40(%rsp), %rdx
	call	__mingw_scanf
	cmpl	$1, %eax
	movl	$0, %eax
	cmove	40(%rsp), %rax
	addq	$56, %rsp
	ret
	.seh_endproc
	.section .rdata,"dr"
.LC42:
	.ascii "%lf\0"
	.text
	.p2align 4
	.globl	read_double
	.def	read_double;	.scl	2;	.type	32;	.endef
	.seh_proc	read_double
read_double:
	subq	$56, %rsp
	.seh_stackalloc	56
	.seh_endprologue
	leaq	.LC42(%rip), %rcx
	leaq	40(%rsp), %rdx
	call	__mingw_scanf
	pxor	%xmm0, %xmm0
	cmpl	$1, %eax
	je	.L236
	addq	$56, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L236:
	movsd	40(%rsp), %xmm0
	addq	$56, %rsp
	ret
	.seh_endproc
	.section .rdata,"dr"
.LC43:
	.ascii "\0"
	.text
	.p2align 4
	.globl	read_str
	.def	read_str;	.scl	2;	.type	32;	.endef
	.seh_proc	read_str
read_str:
	subq	$40, %rsp
	.seh_stackalloc	40
	.seh_endprologue
	xorl	%ecx, %ecx
	call	*__imp___acrt_iob_func(%rip)
	leaq	buffer.0(%rip), %rcx
	movl	$4096, %edx
	movq	%rax, %r8
	call	fgets
	leaq	.LC43(%rip), %rcx
	testq	%rax, %rax
	je	.L237
	leaq	buffer.0(%rip), %rcx
	call	strlen
	testq	%rax, %rax
	jne	.L254
.L239:
	xorl	%eax, %eax
.L242:
	leaq	1(%rax), %rcx
	call	malloc
	movq	%rax, %rcx
	testq	%rax, %rax
	je	.L237
	leaq	buffer.0(%rip), %rdx
	call	strcpy
	movq	%rax, %rcx
.L237:
	movq	%rcx, %rax
	addq	$40, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L254:
	leaq	buffer.0(%rip), %rdx
	leaq	-1(%rax), %rcx
	movzbl	-1(%rdx,%rax), %edx
	cmpb	$10, %dl
	je	.L255
.L240:
	cmpb	$13, %dl
	jne	.L242
	leaq	buffer.0(%rip), %rdx
	movb	$0, (%rdx,%rcx)
	jmp	.L242
	.p2align 4,,10
	.p2align 3
.L255:
	leaq	buffer.0(%rip), %rdx
	movq	%rdx, %rcx
	movb	$0, -1(%rdx,%rax)
	call	strlen
	testq	%rax, %rax
	je	.L239
	leaq	buffer.0(%rip), %rdx
	leaq	-1(%rax), %rcx
	movzbl	-1(%rdx,%rax), %edx
	jmp	.L240
	.seh_endproc
	.p2align 4
	.globl	shahin_array_new_typed
	.def	shahin_array_new_typed;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_array_new_typed
shahin_array_new_typed:
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$32, %rsp
	.seh_stackalloc	32
	.seh_endprologue
	movq	%rcx, %rdi
	movq	%rdx, %rbx
	testq	%rdx, %rdx
	jle	.L258
	movl	$32, %ecx
	call	malloc
	movq	%rax, %rsi
	testq	%rax, %rax
	je	.L258
	xorl	%ecx, %ecx
	testq	%rdi, %rdi
	cmovns	%rdi, %rcx
	movq	%rcx, (%rax)
	movl	$4, %eax
	cmovle	%rax, %rcx
	xorl	%edx, %edx
	movq	%rbx, 16(%rsi)
	movabsq	$9223372036854775807, %rax
	divq	%rbx
	movq	%rcx, 8(%rsi)
	cmpq	%rcx, %rax
	jb	.L272
	imulq	%rcx, %rbx
	movl	$1, %edx
	movq	%rbx, %rcx
	call	calloc
	movq	%rax, 24(%rsi)
	movq	%rax, %rdi
	testq	%rax, %rax
	je	.L272
	movl	$32, %ecx
	call	malloc
	testq	%rax, %rax
	je	.L256
	movq	next_allocation_id(%rip), %rdx
	addq	%rbx, total_allocated(%rip)
	movq	%rdi, (%rax)
	leaq	1(%rdx), %rcx
	movq	%rdx, 16(%rax)
	movq	memory_head(%rip), %rdx
	movq	%rbx, 8(%rax)
	movq	%rcx, next_allocation_id(%rip)
	movq	%rdx, 24(%rax)
	movq	%rax, memory_head(%rip)
.L256:
	movq	%rsi, %rax
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	ret
	.p2align 4,,10
	.p2align 3
.L272:
	movq	%rsi, %rcx
	call	free
.L258:
	xorl	%esi, %esi
	movq	%rsi, %rax
	addq	$32, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	ret
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC44:
	.ascii "Error: array element size mismatch: expected %lld, got %lld\12\0"
	.text
	.p2align 4
	.globl	shahin_array_copy_out
	.def	shahin_array_copy_out;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_array_copy_out
shahin_array_copy_out:
	subq	$72, %rsp
	.seh_stackalloc	72
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L273
	testq	%r8, %r8
	je	.L273
	movq	%rdx, 40(%rsp)
	movq	%rcx, 32(%rsp)
	movq	%r8, 48(%rsp)
	movq	%r9, 56(%rsp)
	call	shahin_array_index_is_valid
	testl	%eax, %eax
	je	.L273
	movq	32(%rsp), %rcx
	movq	56(%rsp), %r9
	movq	40(%rsp), %rdx
	movq	16(%rcx), %r8
	cmpq	%r9, %r8
	je	.L278
	movq	%r8, 32(%rsp)
	movl	$2, %ecx
	movq	%r9, 40(%rsp)
	call	*__imp___acrt_iob_func(%rip)
	movq	40(%rsp), %r9
	movq	32(%rsp), %r8
	leaq	.LC44(%rip), %rdx
	movq	%rax, %rcx
	addq	$72, %rsp
	jmp	__mingw_fprintf
	.p2align 4,,10
	.p2align 3
.L273:
	addq	$72, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L278:
	imulq	%r8, %rdx
	addq	24(%rcx), %rdx
	movq	48(%rsp), %rcx
	addq	$72, %rsp
	jmp	memmove
	.seh_endproc
	.p2align 4
	.globl	shahin_array_copy_in
	.def	shahin_array_copy_in;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_array_copy_in
shahin_array_copy_in:
	subq	$72, %rsp
	.seh_stackalloc	72
	.seh_endprologue
	testq	%rcx, %rcx
	je	.L282
	testq	%r8, %r8
	je	.L282
	movq	%rdx, 40(%rsp)
	movq	%rcx, 32(%rsp)
	movq	%r8, 48(%rsp)
	movq	%r9, 56(%rsp)
	call	shahin_array_index_is_valid
	testl	%eax, %eax
	je	.L282
	movq	32(%rsp), %rcx
	movq	56(%rsp), %r9
	movq	40(%rsp), %rdx
	movq	16(%rcx), %r8
	cmpq	%r9, %r8
	je	.L287
	movq	%r8, 32(%rsp)
	movl	$2, %ecx
	movq	%r9, 40(%rsp)
	call	*__imp___acrt_iob_func(%rip)
	movq	40(%rsp), %r9
	movq	32(%rsp), %r8
	leaq	.LC44(%rip), %rdx
	movq	%rax, %rcx
	addq	$72, %rsp
	jmp	__mingw_fprintf
	.p2align 4,,10
	.p2align 3
.L282:
	addq	$72, %rsp
	ret
	.p2align 4,,10
	.p2align 3
.L287:
	imulq	%r8, %rdx
	addq	24(%rcx), %rdx
	movq	%rdx, %rcx
	movq	48(%rsp), %rdx
	addq	$72, %rsp
	jmp	memmove
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC45:
	.ascii "Error: invalid array descriptor\12\0"
.LC46:
	.ascii "Error: array length overflow\12\0"
	.align 8
.LC47:
	.ascii "Error: array capacity overflow\12\0"
	.align 8
.LC48:
	.ascii "Error: array push address range overflow\12\0"
	.align 8
.LC49:
	.ascii "Error: array push source overlaps an incomplete element\12\0"
	.align 8
.LC50:
	.ascii "Error: unable to preserve aliased array push source\12\0"
	.text
	.p2align 4
	.globl	shahin_array_push_copy
	.def	shahin_array_push_copy;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_array_push_copy
shahin_array_push_copy:
	pushq	%r14
	.seh_pushreg	%r14
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$72, %rsp
	.seh_stackalloc	72
	.seh_endprologue
	movq	%rcx, %rbx
	movq	%rdx, %r10
	testq	%rcx, %rcx
	je	.L292
	testq	%rdx, %rdx
	je	.L292
	movq	24(%rcx), %r9
	testq	%r9, %r9
	je	.L294
	movq	(%rcx), %rcx
	testq	%rcx, %rcx
	js	.L294
	movq	8(%rbx), %r11
	testq	%r11, %r11
	jle	.L294
	cmpq	%r11, %rcx
	jg	.L294
	movq	16(%rbx), %rsi
	movq	%rsi, %rdi
	testq	%rsi, %rsi
	jle	.L294
	movabsq	$9223372036854775807, %rax
	xorl	%edx, %edx
	movq	%rsi, %r14
	divq	%rsi
	cmpq	%r11, %rax
	jb	.L294
	cmpq	%rsi, %r8
	jne	.L338
	movabsq	$9223372036854775807, %rsi
	cmpq	%rsi, %rcx
	je	.L339
	cmpq	%r11, %rcx
	jne	.L314
	movabsq	$4611686018427387903, %rdx
	cmpq	%rdx, %r11
	jg	.L315
	leaq	(%r11,%r11), %rsi
	movq	%rsi, %r14
	cmpq	%rsi, %r11
	jge	.L299
.L298:
	cmpq	%rsi, %rax
	jb	.L299
	imulq	%rdi, %r11
	movq	%rdi, %rax
	addq	%r9, %r11
	jc	.L302
	addq	%r10, %rax
	jc	.L302
	cmpq	%r11, %r10
	jnb	.L316
	cmpq	%rax, %r9
	jnb	.L316
	cmpq	%r9, %r10
	jb	.L317
	cmpq	%rax, %r11
	jb	.L317
	movq	%rdi, %rcx
	movq	%r10, 120(%rsp)
	movq	%r9, 32(%rsp)
	call	malloc
	testq	%rax, %rax
	je	.L340
	movq	120(%rsp), %rdx
	movq	%rdi, %r8
	movq	%rax, %rcx
	call	memcpy
	movq	32(%rsp), %r9
	movq	%rax, %r11
	movq	%rax, %r10
.L307:
	movq	%rdi, %rax
	movq	%r9, %rcx
	movq	%r11, 40(%rsp)
	imulq	%rsi, %rax
	movq	%r9, 32(%rsp)
	movq	%r10, 120(%rsp)
	movq	%rax, %rsi
	call	untrack_allocation
	movq	32(%rsp), %rcx
	movq	%rsi, %rdx
	call	realloc
	movq	32(%rsp), %r9
	movq	40(%rsp), %r11
	testq	%rax, %rax
	je	.L341
	movq	%r14, 8(%rbx)
	movl	$32, %ecx
	movq	%rax, 24(%rbx)
	movq	%r11, 40(%rsp)
	movq	%rax, 32(%rsp)
	call	malloc
	movq	16(%rbx), %r14
	movq	(%rbx), %rcx
	testq	%rax, %rax
	movq	32(%rsp), %rdx
	movq	40(%rsp), %r11
	movq	120(%rsp), %r10
	je	.L313
	movq	next_allocation_id(%rip), %r8
	addq	%rsi, total_allocated(%rip)
	movq	%rdx, (%rax)
	leaq	1(%r8), %r9
	movq	%r8, 16(%rax)
	movq	memory_head(%rip), %r8
	movq	%rsi, 8(%rax)
	movq	%r9, next_allocation_id(%rip)
	movq	%r8, 24(%rax)
	movq	%rax, memory_head(%rip)
.L313:
	movq	%rdx, %r9
	.p2align 4
	.p2align 3
.L297:
	imulq	%r14, %rcx
	movq	%r14, %r8
	movq	%r10, %rdx
	movq	%r11, 32(%rsp)
	addq	%r9, %rcx
	call	memmove
	movq	32(%rsp), %rcx
	call	free
	addq	$1, (%rbx)
	jmp	.L292
	.p2align 4,,10
	.p2align 3
.L294:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$32, %r8d
	movl	$1, %edx
	leaq	.LC45(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
.L292:
	movq	%rbx, %rax
	addq	$72, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%r14
	ret
	.p2align 4,,10
	.p2align 3
.L338:
	movq	%r8, 128(%rsp)
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movq	128(%rsp), %r9
	movq	%rsi, %r8
	leaq	.LC44(%rip), %rdx
	movq	%rax, %rcx
	call	__mingw_fprintf
	movq	%rbx, %rax
	addq	$72, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	popq	%r14
	ret
	.p2align 4,,10
	.p2align 3
.L314:
	xorl	%r11d, %r11d
	jmp	.L297
	.p2align 4,,10
	.p2align 3
.L339:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$29, %r8d
	movl	$1, %edx
	leaq	.LC46(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	jmp	.L292
	.p2align 4,,10
	.p2align 3
.L315:
	movabsq	$9223372036854775807, %rsi
	movq	%rsi, %r14
	jmp	.L298
	.p2align 4,,10
	.p2align 3
.L299:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$31, %r8d
	movl	$1, %edx
	leaq	.LC47(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	jmp	.L292
.L302:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$41, %r8d
	movl	$1, %edx
	leaq	.LC48(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	jmp	.L292
.L316:
	xorl	%r11d, %r11d
	jmp	.L307
.L317:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$56, %r8d
	movl	$1, %edx
	leaq	.LC49(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	jmp	.L292
.L341:
	movq	8(%rbx), %rdx
	movq	16(%rbx), %r8
	movl	$32, %ecx
	movq	%r11, 56(%rsp)
	movq	%r9, 48(%rsp)
	movq	%rdx, 40(%rsp)
	movq	%r8, 32(%rsp)
	call	malloc
	movq	56(%rsp), %r11
	testq	%rax, %rax
	je	.L312
	movq	next_allocation_id(%rip), %rcx
	movq	40(%rsp), %rdx
	imulq	32(%rsp), %rdx
	movq	48(%rsp), %r9
	leaq	1(%rcx), %r8
	movq	%rcx, 16(%rax)
	movq	memory_head(%rip), %rcx
	addq	%rdx, total_allocated(%rip)
	movq	%r9, (%rax)
	movq	%rdx, 8(%rax)
	movq	%r8, next_allocation_id(%rip)
	movq	%rcx, 24(%rax)
	movq	%rax, memory_head(%rip)
.L312:
	movq	%r11, %rcx
	call	free
	jmp	.L292
.L340:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$52, %r8d
	movl	$1, %edx
	leaq	.LC50(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
	jmp	.L292
	.seh_endproc
	.section .rdata,"dr"
	.align 8
.LC51:
	.ascii "Error: invalid array descriptor or element size mismatch\12\0"
	.align 8
.LC52:
	.ascii "Error: array move address range overflow\12\0"
	.align 8
.LC53:
	.ascii "Error: array move source aliases its descriptor\12\0"
	.align 8
.LC54:
	.ascii "Error: array move source overlaps a partial element\12\0"
	.align 8
.LC55:
	.ascii "Error: array move source is not a live element\12\0"
	.text
	.p2align 4
	.globl	shahin_array_push_move
	.def	shahin_array_push_move;	.scl	2;	.type	32;	.endef
	.seh_proc	shahin_array_push_move
shahin_array_push_move:
	pushq	%rdi
	.seh_pushreg	%rdi
	pushq	%rsi
	.seh_pushreg	%rsi
	pushq	%rbx
	.seh_pushreg	%rbx
	subq	$48, %rsp
	.seh_stackalloc	48
	.seh_endprologue
	movq	%rdx, %r9
	testq	%rcx, %rcx
	je	.L345
	testq	%rdx, %rdx
	je	.L345
	movq	24(%rcx), %r11
	testq	%r11, %r11
	je	.L346
	movq	(%rcx), %rax
	movq	%rax, %rsi
	testq	%rax, %rax
	js	.L346
	movq	8(%rcx), %r10
	testq	%r10, %r10
	jle	.L346
	cmpq	%r10, %rax
	jg	.L346
	movq	16(%rcx), %rbx
	testq	%rbx, %rbx
	jle	.L346
	movabsq	$9223372036854775807, %rax
	xorl	%edx, %edx
	divq	%rbx
	cmpq	%r10, %rax
	jb	.L346
	cmpq	%rbx, %r8
	jne	.L346
	imulq	%rbx, %r10
	addq	%r11, %r10
	jc	.L351
	movq	%r9, %rax
	xorl	%edi, %edi
	addq	%rbx, %rax
	setc	%dil
	jc	.L351
	cmpq	$-33, %rcx
	ja	.L355
	leaq	32(%rcx), %rdx
	cmpq	%rdx, %r9
	jnb	.L356
	cmpq	%rax, %rcx
	jb	.L355
.L356:
	cmpq	%r10, %r9
	jnb	.L363
	cmpq	%rax, %r11
	jnb	.L363
	cmpq	%r11, %r9
	jb	.L365
	cmpq	%rax, %r10
	jb	.L365
	movq	%r9, %rax
	xorl	%edx, %edx
	subq	%r11, %rax
	movq	%rax, %rdi
	divq	%rbx
	testq	%rdx, %rdx
	jne	.L360
	movl	$1, %r10d
	cmpq	%rsi, %rax
	jnb	.L360
.L357:
	movabsq	$9223372036854775807, %rax
	cmpq	%rax, %rsi
	je	.L345
	movq	%rbx, %r8
	movq	%r9, %rdx
	movq	%rcx, 80(%rsp)
	movq	%r9, 88(%rsp)
	movl	%r10d, 44(%rsp)
	call	shahin_array_push_copy
	movq	80(%rsp), %rcx
	cmpq	%rcx, %rax
	jne	.L345
	leaq	1(%rsi), %rax
	cmpq	%rax, (%rcx)
	jne	.L345
	movl	44(%rsp), %eax
	movq	88(%rsp), %r9
	testl	%eax, %eax
	je	.L362
	movq	24(%rcx), %r9
	addq	%rdi, %r9
.L362:
	movq	%rbx, %r8
	xorl	%edx, %edx
	movq	%r9, %rcx
	call	memset
	movl	$1, %eax
	jmp	.L342
	.p2align 4,,10
	.p2align 3
.L346:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$57, %r8d
	movl	$1, %edx
	leaq	.LC51(%rip), %rcx
	movq	%rax, %r9
	call	fwrite
.L345:
	xorl	%eax, %eax
.L342:
	addq	$48, %rsp
	popq	%rbx
	popq	%rsi
	popq	%rdi
	ret
	.p2align 4,,10
	.p2align 3
.L351:
	movl	$2, %ecx
	call	*__imp___acrt_iob_func(%rip)
	movl	$41, %r8d
	movl	$1, %edx
	leaq	.LC52(%rip), %rcx
	movq	%rax, %r9
	call