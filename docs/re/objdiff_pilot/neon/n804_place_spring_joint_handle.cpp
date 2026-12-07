// 0x00A75600: builds the SpringJointHandle of a joint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template SpringJointHandle* construct_at<SpringJointHandle>(SpringJoint* const& joint, PhysScene* const& scene, void*& cursor);
