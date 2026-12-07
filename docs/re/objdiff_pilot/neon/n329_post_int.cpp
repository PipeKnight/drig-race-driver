// 0x00B278C0: posts an integer through the global dispatcher in a stack callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only linker-folded (ICF) relocations differ: the shared exception
// handler and, for the node makers, the shared node vtable keep another function's name.
#include "b1C.h"

int post_int(int a, int b, int value)
{
    IntCallback callback(value);
    return neon_dispatch(a, b, &callback);
}
