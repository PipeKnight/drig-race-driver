// 0x00A75CC0: builds the JointHandle<2> of a Joint2 at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template JointHandle<2>* construct_at<JointHandle<2> >(Joint2* const& object, PhysScene* const& scene, void*& cursor);
