// 0x00B35540: factory registered for the second keyframe animation type: allocates the 0x38-byte
// object and runs its constructor with the two arguments.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

Animation* create_key_animation(int type, int owner)
{
    return new KeyAnimation(type, owner);
}
