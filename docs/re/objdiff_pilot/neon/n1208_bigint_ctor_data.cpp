// 0x00A92DF0: builds a big integer over caller storage from raw little-endian words and a sign.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

BigInt::BigInt(void* storage, unsigned bit_count, bool positive, const void* data, unsigned size)
{
    words = (unsigned short*)storage;
    bit_capacity = bit_count;
    capacity = (bit_count + 15) >> 4;
    bits = 0;
    memset(storage, 0, capacity * 2);
    memcpy(words, data, size < capacity ? size : capacity);
    trim();
    if (positive) {
        if (bits < 0)
            bits = -bits;
    } else {
        if (bits > 0)
            bits = -bits;
    }
}
