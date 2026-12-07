// 0x00A75DE0: builds a PackedShape from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template PackedShape* construct_at<PackedShape>(const PackedShapeDesc* const& desc, void*& cursor);
