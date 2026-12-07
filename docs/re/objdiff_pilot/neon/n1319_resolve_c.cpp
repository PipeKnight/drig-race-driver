// 0x00AC7F00: resolves one reference of the third kind through the copy context.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int CopyContext::resolve<RefKindC>(int, int, RefKindC**);
