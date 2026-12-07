// 0x00B30ED0: factory for the eight-byte-channel animation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

Animation* create_pose_animation(int type, int owner)
{
    return new PoseAnimation(type, owner);
}
