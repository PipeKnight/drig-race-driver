// 0x00B2F810: destructor of a six-word track: the name, then the key array frees its storage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

void destroy_vec_track(VecTrack* t)
{
    t->~VecTrack();
}
