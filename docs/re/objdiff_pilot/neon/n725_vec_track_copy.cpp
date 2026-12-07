// 0x00B2F7B0: copy constructor of a six-word track (keys, name, flags).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

VecTrack* copy_vec_track(VecTrack* to, const VecTrack& from)
{
    return new (to) VecTrack(from);
}
