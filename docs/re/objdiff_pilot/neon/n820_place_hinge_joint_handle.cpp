// 0x00A75C00: builds the HingeJointHandle of a HingeJoint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template HingeJointHandle* construct_at<HingeJointHandle >(HingeJoint* const& object, PhysScene* const& scene, void*& cursor);
