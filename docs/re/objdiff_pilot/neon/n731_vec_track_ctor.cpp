// 0x00B2FE20: constructs an empty six-word track on the given heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

VecTrack::VecTrack(const HeapAlloc& a) : keys(a)
{
}
