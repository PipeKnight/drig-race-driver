// 0x00B35F20: size of the data block of an animation with 0x18-byte channel records: a header,
// the channel records, then an eight-byte time/value pair per key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

unsigned KeyAnimation::data_size()
{
    unsigned size = channel_count() * sizeof(KeyChannel) + 16;
    for (unsigned i = 0; i < channel_count(); ++i)
        size += key_count(i) * 8;
    return size;
}
