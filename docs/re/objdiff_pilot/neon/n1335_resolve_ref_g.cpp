// 0x00ACCE20: resolves one reference of the seventh kind through the global dispatcher.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int resolve_ref<RefKindG>(int, int, RefKindG**);
