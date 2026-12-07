// 0x00B35650: copy constructor of a named track (keys, name, flags).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

NamedTrack* copy_track(NamedTrack* to, const NamedTrack& from)
{
    return new (to) NamedTrack(from);
}
