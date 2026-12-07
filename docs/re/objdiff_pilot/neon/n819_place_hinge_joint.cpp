// 0x00A75BA0: builds a HingeJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template HingeJoint* construct_at<HingeJoint>(const HingeJointDesc* const& desc, void*& cursor);
