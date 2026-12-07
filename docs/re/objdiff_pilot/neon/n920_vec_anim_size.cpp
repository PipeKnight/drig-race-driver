// 0x00B302A0: size of the six-word animation's data block: header, channels, then one time
// word and five floats per key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

unsigned VecAnimation::data_size()
{
    unsigned size = channel_count() * sizeof(VecChannel) + 16;
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * sizeof(float);
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * sizeof(((VecKey*)0)->value);
    return size;
}
