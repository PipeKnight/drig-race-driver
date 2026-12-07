// 0x00A75660: builds a Joint0 from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template Joint0* construct_at<Joint0>(const Joint0Desc* const& desc, void*& cursor);
