// 0x00B2E400: constructs an empty transform track on the given heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

XformTrack::XformTrack(const HeapAlloc& a) : keys(a)
{
}
