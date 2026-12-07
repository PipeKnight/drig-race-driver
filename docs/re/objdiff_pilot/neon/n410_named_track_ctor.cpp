// 0x00B35AA0: builds an empty named track on a heap handle (no keys, default name).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

NamedTrack::NamedTrack(const HeapAlloc& a) : keys(a)
{
}
