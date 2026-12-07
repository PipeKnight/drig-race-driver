// 0x00A755A0: builds a SpringJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template SpringJoint* construct_at<SpringJoint>(const SpringJointDesc* const& desc, void*& cursor);
