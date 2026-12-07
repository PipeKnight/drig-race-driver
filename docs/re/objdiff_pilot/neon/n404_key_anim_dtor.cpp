// 0x00B353D0: destructor of the second keyframe animation kind; it destroys the channel names of the
// loaded block in place, then lets the base release the block.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

KeyAnimation::~KeyAnimation()
{
    if (ChannelBlock<KeyChannel>* b = block()) {
        for (unsigned i = 0; i < b->count; ++i)
            b->channels[i].~KeyChannel();
    }
    free_data();
}
