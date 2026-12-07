// 0x00B268C0: posts a value to one target through a stack callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only the linker-folded (ICF) exception handler differs; it keeps
// the name of dispatch_value's handler.
#include "b1C.h"

int neon_post(int target, Callback* callback); // 0xB97000

int post_value(int target, int value)
{
    PostedValue callback(value);
    return neon_post(target, &callback);
}
