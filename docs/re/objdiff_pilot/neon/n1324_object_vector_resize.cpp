// 0x00AC81A0: resizes an array of object pointers, cutting the tail or appending copies of a fill pointer.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int NeonVector<EngineObject*>::resize(unsigned, EngineObject* const&);
