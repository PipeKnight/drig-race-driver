// 0x00B2F520: factory for the six-word keyframe animation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

Animation* create_vec_animation(int type, int owner)
{
    return new VecAnimation(type, owner);
}
