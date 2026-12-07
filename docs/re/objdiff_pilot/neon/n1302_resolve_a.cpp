// 0x00AC4570: resolves one reference of the first kind through the copy context.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int CopyContext::resolve<RefKindA>(int, int, RefKindA**);
