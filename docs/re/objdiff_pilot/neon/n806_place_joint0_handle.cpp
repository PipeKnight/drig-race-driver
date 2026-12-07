// 0x00A756C0: builds the JointHandle<0> of a Joint0 at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template JointHandle<0>* construct_at<JointHandle<0> >(Joint0* const& object, PhysScene* const& scene, void*& cursor);
