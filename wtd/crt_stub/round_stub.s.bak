        .intel_syntax noprefix
        .text
        .globl  round
        .globl  roundf

# round(double x) — round to nearest integer, ties away from zero
round:
        push    rbp
        mov     rbp, rsp
        sub     rsp, 16
        movsd   qword ptr [rbp-8], xmm0
        # Load constants
        movsd   xmm1, qword ptr [rip + .Lhalf]
        movsd   xmm2, qword ptr [rip + .Lsign]
        # Check sign bit
        movq    rax, xmm0
        test    rax, rax
        js      .Lneg
        # x >= 0: result = (long long)(x + 0.5)
        movsd   xmm0, qword ptr [rbp-8]
        addsd   xmm0, xmm1
        cvtsd2si rax, xmm0
        cvtsi2sd xmm0, rax
        leave
        ret
.Lneg:
        # x < 0: result = -(long long)(-x + 0.5)
        movsd   xmm0, qword ptr [rbp-8]
        pxor    xmm0, xmm2              # flip sign
        addsd   xmm0, xmm1
        cvtsd2si rax, xmm0
        cvtsi2sd xmm0, rax
        pxor    xmm0, xmm2              # flip sign back
        leave
        ret

# roundf(float x) — float version
roundf:
        push    rbp
        mov     rbp, rsp
        sub     rsp, 16
        cvtss2sd xmm0, xmm0
        movsd   qword ptr [rbp-8], xmm0
        movsd   xmm1, qword ptr [rip + .Lhalf]
        movsd   xmm2, qword ptr [rip + .Lsign]
        movq    rax, xmm0
        test    rax, rax
        js      .Lfneg
        movsd   xmm0, qword ptr [rbp-8]
        addsd   xmm0, xmm1
        cvtsd2si rax, xmm0
        cvtsi2sd xmm0, rax
        cvtsd2ss xmm0, xmm0
        leave
        ret
.Lfneg:
        movsd   xmm0, qword ptr [rbp-8]
        pxor    xmm0, xmm2
        addsd   xmm0, xmm1
        cvtsd2si rax, xmm0
        cvtsi2sd xmm0, rax
        pxor    xmm0, xmm2
        cvtsd2ss xmm0, xmm0
        leave
        ret

        .section .rdata,"r"
        .align 8
.Lhalf:
        .quad 0x3FE0000000000000
.Lsign:
        .quad 0x8000000000000000
