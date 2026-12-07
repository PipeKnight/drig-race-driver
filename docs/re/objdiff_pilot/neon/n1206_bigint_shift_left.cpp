// 0x00A92C40: writes this number shifted left by a bit count into another one, keeping the sign.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int BigInt::shift_left(unsigned count, BigInt& out) const
{
    int word_shift = count >> 4;
    int bit_shift = count & 15;
    for (int i = capacity - 1; i >= 0; --i) {
        if (i > word_shift)
            out.words[i] = words[i - word_shift] << bit_shift | words[i - word_shift - 1] >> (16 - bit_shift);
        else if (i == word_shift)
            out.words[i] = words[0] << bit_shift;
        else
            out.words[i] = 0;
    }
    out.trim();
    if (bits < 0)
        out.bits = -out.bits;
    return 0;
}
