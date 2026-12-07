// 0x00B2E880: size of the transform animation's data block: header, channels, then one time
// word and one 80-byte transform per key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

unsigned XformAnimation::data_size()
{
    unsigned size = channel_count() * sizeof(AnimChannel) + 16;
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * sizeof(float);
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * sizeof(((XformKey*)0)->value);
    return size;
}
