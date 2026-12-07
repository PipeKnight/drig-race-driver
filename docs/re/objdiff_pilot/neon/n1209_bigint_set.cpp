// 0x00A93010: sets a big integer from a signed 32-bit value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"
#include <stdlib.h>

int BigInt::set(int value)
{
    if (!words)
        return neon_error(12, "Buffer is null");
    memset(words, 0, capacity * 2);
    bool positive = value >= 0;
    if (value != 0) {
        for (unsigned i = 0, shift = 0; shift < 32 && i < capacity; ++i, shift += 16)
            words[i] = (unsigned short)(((unsigned)abs(value) & 0xFFFFu << shift) >> shift);
    }
    trim();
    if (!positive)
        bits = -bits;
    return 0;
}
