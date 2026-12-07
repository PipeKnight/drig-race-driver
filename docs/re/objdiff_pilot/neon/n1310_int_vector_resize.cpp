// 0x00AC6DB0: resizes an array of integers, cutting the tail or appending copies of a fill value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int PodVector<int>::resize(unsigned, const int&);
