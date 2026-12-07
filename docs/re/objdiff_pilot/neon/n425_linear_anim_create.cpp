// 0x00B34C80: factory registered for the L4 linear animation type: allocates the 0x38-byte
// object and runs its constructor with the two arguments.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

Animation* create_linear_animation(int type, int owner)
{
    return new LinearAnimation(type, owner);
}
