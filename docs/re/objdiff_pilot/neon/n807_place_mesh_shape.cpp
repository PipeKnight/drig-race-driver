// 0x00A75720: builds a MeshShape from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template MeshShape* construct_at<MeshShape>(const MeshShapeDesc* const& desc, void*& cursor);
