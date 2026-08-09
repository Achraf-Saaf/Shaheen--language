        .intel_syntax noprefix
        .text
        .globl  mainCRTStartup
        .globl  _tls_index
        .globl  _fltused
        .globl  "??_7type_info@@6B@"

        .data
        .align 4
_tls_index:
        .long   0

_fltused:
        .long   0

        .section .rdata,"r"
        .align 8
"??_7type_info@@6B@":
        .quad   0

        .text
        .align 4
mainCRTStartup:
        push    rbp
        mov     rbp, rsp
        xor     ecx, ecx
        inc     ecx
        xor     edx, edx
        xor     r8d, r8d
        call    main
        mov     ecx, eax
        call    exit
        pop     rbp
        ret
