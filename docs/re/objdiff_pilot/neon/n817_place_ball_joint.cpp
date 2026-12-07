// 0x00A75AE0: builds a BallJoint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template BallJoint* construct_at<BallJoint>(const BallJointDesc* const& desc, void*& cursor);
