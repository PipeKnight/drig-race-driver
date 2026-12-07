// 0x00AC4400: resolves one reference of the first kind through the global dispatcher.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int resolve_ref<RefKindA>(int, int, RefKindA**);
