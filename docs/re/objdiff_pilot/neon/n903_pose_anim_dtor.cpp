// 0x00B30D40: destructor of the eight-byte-channel animation: releases every channel name,
// then the loaded data block, then the animation base.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

PoseAnimation::~PoseAnimation()
{
    if (NameChannelBlock* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~NameChannel();
    }
    free_data();
}
