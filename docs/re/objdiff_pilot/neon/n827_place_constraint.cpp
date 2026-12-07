// 0x00A75EA0: builds a Constraint from its descriptor at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template Constraint* construct_at<Constraint>(const ConstraintDesc* const& desc, void*& cursor);
