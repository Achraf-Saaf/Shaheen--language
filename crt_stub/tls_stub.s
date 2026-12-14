# TLS stub for x64 - defines _tls_used and supporting symbols
# Enables Rust eager TLS initialization (needed by 1.96.0+)

        .intel_syntax noprefix

        # TLS section markers - define start and end of TLS template area
        .section .tls,"dw"
        .globl  _tls_start
_tls_start:
        .byte   0

        .section .tls$zzz,"dw"
        .globl  _tls_end
_tls_end:
        .byte   0

        # TLS index
        .data
        .globl  _tls_index
_tls_index:
        .long   0

        # TLS callback array sentinels
        .section .CRT$XLA,"dr"
        .globl  __xl_a
__xl_a:
        .quad   0

        .section .CRT$XLZ,"dr"
        .globl  __xl_z
__xl_z:
        .quad   0

        # TLS directory
        .section .rdata$T,"dr"
        .globl  _tls_used
_tls_used:
        .quad   _tls_start
        .quad   _tls_end
        .quad   _tls_index
        .quad   __xl_a
        .long   0
        .long   0

        # DLL entry point — required by lld-link for proc-macro DLLs
        .section .text,"xr"
        .globl  _DllMainCRTStartup
_DllMainCRTStartup:
        mov     eax, 1
        ret

        # main stub — weak alternative to allow override by real main in EXEs
        # Used by crt_stub_stripped.obj which calls main() from mainCRTStartup.
        # As a weak symbol, this is overridden when the real main exists.
        .weak   main
        .globl  main
main:
        xor     eax, eax
        ret
