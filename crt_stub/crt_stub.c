#include <windows.h>
#include <stdlib.h>
#include <math.h>

int _fltused = 0;

double round(double x) {
    // Round to nearest integer, ties away from zero
    if (x < 0.0) return -floor(-x + 0.5);
    return floor(x + 0.5);
}

struct type_info {
    const void* vtable;
    const char* name;
};

extern "C" const type_info _ZTIi = { 0, "int" };

extern int main(int argc, char** argv, char** envp);

int mainCRTStartup() {
    LPSTR cmdLine = GetCommandLineA();
    int argc;
    LPWSTR* argvW = CommandLineToArgvW(GetCommandLineW(), &argc);
    return main(1, &cmdLine, 0);
}
