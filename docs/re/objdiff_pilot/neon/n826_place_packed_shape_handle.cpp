// 0x00A75E40: builds the JointHandle<11> of a PackedShape at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template JointHandle<11>* construct_at<JointHandle<11> >(PackedShape* const& object, PhysScene* const& scene, void*& cursor);
