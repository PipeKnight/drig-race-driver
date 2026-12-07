// 0x00A75840: builds the HeapShapeSet of a CapsuleShape at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template HeapShapeSet* construct_at<HeapShapeSet >(CapsuleShape* const& object, PhysScene* const& scene, void*& cursor);
