// 0x00A75A80: builds the SliderJointHandle of a SliderJoint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template SliderJointHandle* construct_at<SliderJointHandle >(SliderJoint* const& object, PhysScene* const& scene, void*& cursor);
