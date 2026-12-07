// 0x00B31560: constructs an empty four-float track on the given heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

QuatTrack::QuatTrack(const HeapAlloc& a) : keys(a)
{
}
