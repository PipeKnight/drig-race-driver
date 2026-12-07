// 0x00B2DB80: factory for the transform keyframe animation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

Animation* create_xform_animation(int type, int owner)
{
    return new XformAnimation(type, owner);
}
