// 0x00AC6CD0: grows an array of integers by at least the given count (by half when that is more), never past the capacity limit, which reports error 12.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int PodVector<int>::grow(unsigned);
