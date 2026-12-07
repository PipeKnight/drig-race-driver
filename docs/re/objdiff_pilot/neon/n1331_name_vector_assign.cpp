// 0x00AC9EC0: assigns an array of animation names: destroys the current names and appends copies of the other array's (error 22 when assigned to itself).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template void NeonVector<AnimName>::operator=(const NeonVector<AnimName>&);
