// 0x00B33190: factory for the 0x14-byte-channel animation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

Animation* create_quat_animation(int type, int owner)
{
    return new QuatAnimation(type, owner);
}
