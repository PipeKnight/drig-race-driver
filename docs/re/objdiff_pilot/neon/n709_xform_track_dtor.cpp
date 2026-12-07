// 0x00B2DE50: destructor of a transform track: the name, then the key array frees its storage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

void destroy_xform_track(XformTrack* t)
{
    t->~XformTrack();
}
