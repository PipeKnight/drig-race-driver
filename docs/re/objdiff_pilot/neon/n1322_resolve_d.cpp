// 0x00AC80C0: resolves one reference of the fourth kind through the copy context.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int CopyContext::resolve<RefKindD>(int, int, RefKindD**);
