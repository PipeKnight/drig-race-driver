// 0x00AC9D70: appends a copy of an animation name, growing the array by one when it is full.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int NeonVector<AnimName>::push_back(const AnimName&);
