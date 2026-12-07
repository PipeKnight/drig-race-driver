// 0x00A75F00: builds the ConstraintHandle of a Constraint at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template ConstraintHandle* construct_at<ConstraintHandle >(Constraint* const& object, PhysScene* const& scene, void*& cursor);
