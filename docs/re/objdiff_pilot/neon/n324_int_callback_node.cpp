// 0x00B27930: makes a named pool node that carries a copy of this integer callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only linker-folded (ICF) relocations differ: the shared exception
// handler and, for the node makers, the shared node vtable keep another function's name.
#include "b1C.h"

NamedNode* IntCallbackEx::clone(int owner, const char* name)
{
    return new IntCallbackNode(owner, name, *this);
}
