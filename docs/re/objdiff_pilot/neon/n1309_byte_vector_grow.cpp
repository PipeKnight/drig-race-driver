// 0x00AC6D40: grows an array of bytes by at least the given count (by half when that is more), never past the capacity limit, which reports error 12.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int PodVector<unsigned char>::grow(unsigned);
