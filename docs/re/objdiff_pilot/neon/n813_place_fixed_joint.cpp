// 0x00A75960: builds a FixedJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template FixedJoint* construct_at<FixedJoint>(const FixedJointDesc* const& desc, void*& cursor);
