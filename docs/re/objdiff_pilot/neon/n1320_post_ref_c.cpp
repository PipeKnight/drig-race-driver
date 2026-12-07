// 0x00AC7F70: posts one reference slot of the third kind to a target.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int post_ref<RefKindC>(int, RefKindC**);
