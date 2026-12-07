// 0x00AC5400: resolves one reference of the second kind through the copy context.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int CopyContext::resolve<RefKindB>(int, int, RefKindB**);
