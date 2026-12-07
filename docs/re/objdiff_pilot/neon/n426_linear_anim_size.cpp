// 0x00B34D00: size of the data block an L4 linear animation needs: a header and one record
// per channel, a key-time word per key (padded to 16 bytes), then a four-float value per key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

unsigned LinearAnimation::data_size()
{
    unsigned size = channel_count() * sizeof(LinearChannel) + 16;
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * 4;
    size = (size + 15) & ~15u;
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * 16;
    return size;
}
