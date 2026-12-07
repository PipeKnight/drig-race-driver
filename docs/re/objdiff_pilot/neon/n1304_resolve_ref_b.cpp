// 0x00AC52B0: resolves one reference of the second kind through the global dispatcher.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int resolve_ref<RefKindB>(int, int, RefKindB**);
