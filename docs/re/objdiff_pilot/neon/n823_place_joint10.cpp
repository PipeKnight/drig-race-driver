// 0x00A75D20: builds a Joint10 from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template Joint10* construct_at<Joint10>(const Joint10Desc* const& desc, void*& cursor);
