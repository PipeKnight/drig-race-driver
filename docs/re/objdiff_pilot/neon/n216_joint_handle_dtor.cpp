// 0x00AD97B0: the destructor of the joint wrapper of kind 10: returns the joint to its owner's
// pool, destroys it, then runs the body-handle destructor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

template class JointHandle<10>;
