// __chkstk wrapper for x86_64 Windows
// Delegates to MinGW's ___chkstk by extracting the actual object from libgcc.a
// This wrapper provides the MSVC-ABI name that LLVM expects.
void ___chkstk(void);

__asm__(
    ".globl __chkstk\n"
    ".def __chkstk; .scl 2; .type 32; .endef\n"
    "__chkstk:\n"
    "    jmp ___chkstk\n"
);
