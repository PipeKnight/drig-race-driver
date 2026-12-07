// 0x00A759C0: builds the FixedJointHandle of a FixedJoint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template FixedJointHandle* construct_at<FixedJointHandle >(FixedJoint* const& object, PhysScene* const& scene, void*& cursor);
