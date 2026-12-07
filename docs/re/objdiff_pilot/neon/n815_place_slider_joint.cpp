// 0x00A75A20: builds a SliderJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template SliderJoint* construct_at<SliderJoint>(const SliderJointDesc* const& desc, void*& cursor);
