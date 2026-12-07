// 0x00B33070: destructor of the 0x14-byte-channel animation: releases every channel name,
// then the loaded data block, then the animation base.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

QuatAnimation::~QuatAnimation()
{
    if (ChannelBlock<QuatChannel>* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~QuatChannel();
    }
    free_data();
}
