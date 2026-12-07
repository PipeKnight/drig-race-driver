// 0x00B356B0: destructor of a named track: the name, then the key array frees its storage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

void destroy_track(NamedTrack* t)
{
    t->~NamedTrack();
}
