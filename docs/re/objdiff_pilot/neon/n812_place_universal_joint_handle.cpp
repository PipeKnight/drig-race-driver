// 0x00A75900: builds the UniversalJointHandle of a UniversalJoint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template UniversalJointHandle* construct_at<UniversalJointHandle >(UniversalJoint* const& object, PhysScene* const& scene, void*& cursor);
