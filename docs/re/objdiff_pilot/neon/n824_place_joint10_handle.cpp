// 0x00A75D80: builds the JointHandle<10> of a Joint10 at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template JointHandle<10>* construct_at<JointHandle<10> >(Joint10* const& object, PhysScene* const& scene, void*& cursor);
