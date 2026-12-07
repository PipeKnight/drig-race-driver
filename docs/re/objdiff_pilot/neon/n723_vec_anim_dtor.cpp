// 0x00B2F400: destructor of the six-word keyframe animation: releases every channel name,
// then the loaded data block, then the animation base.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

VecAnimation::~VecAnimation()
{
    if (ChannelBlock<VecChannel>* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~VecChannel();
    }
    free_data();
}
