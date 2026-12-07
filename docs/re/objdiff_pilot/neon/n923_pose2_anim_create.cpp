// 0x00B33D80: factory for the second eight-byte-channel animation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

Animation* create_pose2_animation(int type, int owner)
{
    return new PoseAnimation2(type, owner);
}
