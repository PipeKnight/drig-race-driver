// 0x00B34B60: destructor of the L4 linear animation; it destroys the channel names of the
// loaded block in place, then lets the base release the block.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

LinearAnimation::~LinearAnimation()
{
    if (ChannelBlock<LinearChannel>* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~LinearChannel();
    }
    free_data();
}
