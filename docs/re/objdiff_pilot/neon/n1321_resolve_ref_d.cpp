// 0x00AC7FE0: resolves one reference of the fourth kind through the global dispatcher.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int resolve_ref<RefKindD>(int, int, RefKindD**);
