// 0x00B269A0: dispatches with a temporary posted-value callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only linker-folded (ICF) relocations differ: the shared exception
// handler and, for the node makers, the shared node vtable keep another function's name.
#include "b1C.h"

int PostDispatcher::dispatch_posted(int a, int b, int value)
{
    PostedValue callback(value);
    return dispatch(a, b, &callback);
}
