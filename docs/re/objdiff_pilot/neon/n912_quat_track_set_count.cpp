// 0x00B317D0: sets the number of four-float tracks, filling new slots with empty tracks.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

int QuatTrackSet::set_count(unsigned count)
{
    QuatTrack empty(alloc);
    tracks.resize(count, empty);
    return 0;
}
