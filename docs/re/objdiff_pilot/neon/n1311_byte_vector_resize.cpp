// 0x00AC6E20: resizes an array of bytes, cutting the tail or appending copies of a fill value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template int PodVector<unsigned char>::resize(unsigned, const unsigned char&);
