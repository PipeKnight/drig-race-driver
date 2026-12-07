// 0x00B30090: sets the number of six-word tracks, filling new slots with empty tracks.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

int VecTrackSet::set_count(unsigned count)
{
    VecTrack empty(alloc);
    tracks.resize(count, empty);
    return 0;
}
