// 0x00B31070: destructor of a four-float track: the name, then the key array frees its storage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

void destroy_quat_track(QuatTrack* t)
{
    t->~QuatTrack();
}
