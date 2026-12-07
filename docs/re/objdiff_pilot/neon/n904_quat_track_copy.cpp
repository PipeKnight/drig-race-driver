// 0x00B31010: copy constructor of a four-float track (keys, name, flags).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

QuatTrack* copy_quat_track(QuatTrack* to, const QuatTrack& from)
{
    return new (to) QuatTrack(from);
}
