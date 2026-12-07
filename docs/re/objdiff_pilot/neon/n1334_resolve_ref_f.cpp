// 0x00ACCC40: resolves one reference of the sixth kind through the global dispatcher.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int resolve_ref<RefKindF>(int, int, RefKindF**);
