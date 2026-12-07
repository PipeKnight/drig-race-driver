// 0x00B2E670: sets the number of transform tracks, filling new slots with empty tracks.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

int XformTrackSet::set_count(unsigned count)
{
    XformTrack empty(alloc);
    tracks.resize(count, empty);
    return 0;
}
