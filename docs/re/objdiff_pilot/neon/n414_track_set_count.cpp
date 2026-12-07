// 0x00B35D10: sets the number of tracks in a track set, filling new slots with empty tracks.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

int TrackSet::set_count(unsigned count)
{
    NamedTrack empty(alloc);
    tracks.resize(count, empty);
    return 0;
}
