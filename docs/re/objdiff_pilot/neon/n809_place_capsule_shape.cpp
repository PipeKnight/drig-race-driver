// 0x00A757E0: builds a CapsuleShape from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template CapsuleShape* construct_at<CapsuleShape>(const CapsuleShapeDesc* const& desc, void*& cursor);
