// 0x00A758A0: builds a UniversalJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template UniversalJoint* construct_at<UniversalJoint>(const UniversalJointDesc* const& desc, void*& cursor);
