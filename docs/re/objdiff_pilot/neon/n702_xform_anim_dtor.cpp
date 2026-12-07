// 0x00B2D880: destructor of the transform keyframe animation: releases every channel name,
// then the loaded data block, then the animation base.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

XformAnimation::~XformAnimation()
{
    if (ChannelBlock<AnimChannel>* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~AnimChannel();
    }
    free_data();
}
