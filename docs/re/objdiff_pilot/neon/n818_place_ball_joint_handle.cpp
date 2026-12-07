// 0x00A75B40: builds the BallJointHandle of a BallJoint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template BallJointHandle* construct_at<BallJointHandle >(BallJoint* const& object, PhysScene* const& scene, void*& cursor);
