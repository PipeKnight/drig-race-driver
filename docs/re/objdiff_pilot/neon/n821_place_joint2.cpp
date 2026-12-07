// 0x00A75C60: builds a Joint2 from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template Joint2* construct_at<Joint2>(const Joint2Desc* const& desc, void*& cursor);
