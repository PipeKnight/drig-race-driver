// 0x00B2DDF0: copy constructor of a transform track (keys, name, flags).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

XformTrack* copy_xform_track(XformTrack* to, const XformTrack& from)
{
    return new (to) XformTrack(from);
}
