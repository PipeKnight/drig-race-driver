// 0x00A92CF0: writes this number shifted right by a bit count into another one, keeping the sign.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int BigInt::shift_right(unsigned count, BigInt& out) const
{
    unsigned word_shift = count >> 4;
    unsigned short bit_shift = count & 15;
    for (unsigned i = 0; i < capacity; ++i) {
        if (i < capacity - word_shift - 1)
            out.words[i] = words[i + word_shift + 1] << (16 - bit_shift) | words[i + word_shift] >> bit_shift;
        else if (i == capacity - word_shift - 1)
            out.words[i] = words[capacity - 1] >> bit_shift;
        else
            out.words[i] = 0;
    }
    out.trim();
    if (bits < 0)
        out.bits = -out.bits;
    return 0;
}
