// 0x00AC5390: posts one reference slot of the second kind to a target.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int post_ref<RefKindB>(int, RefKindB**);
