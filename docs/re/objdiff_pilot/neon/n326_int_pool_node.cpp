// 0x00B279A0: makes a pool node that carries a copy of this integer callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only linker-folded (ICF) relocations differ: the shared exception
// handler and, for the node makers, the shared node vtable keep another function's name.
#include "b1C.h"

PoolNode* IntCallbackEx::make_node(int a, int b)
{
    return new IntPoolNode(a, b, *this);
}
