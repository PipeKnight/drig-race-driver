// 0x00A93240: adds the magnitudes of two big integers word by word into a third one.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"
#include <stdlib.h>

void BigInt::add(const BigInt& a, const BigInt& b, BigInt& out)
{
    unsigned carry = 0;
    if (!words) {
        neon_error(12, "Buffer is null");
        return;
    }
    int b_bits = abs(b.bits), a_bits = abs(a.bits);
    int longest = a_bits > b_bits ? a_bits : b_bits;
    unsigned needed = ((unsigned)longest >> 4) + 1;
    unsigned count = capacity < needed ? capacity : needed;
    for (unsigned i = 0; i < count; ++i) {
        unsigned sum = a.words[i] + carry + b.words[i];
        out.words[i] = (unsigned short)sum;
        carry = sum >= 0x10000 ? 1 : 0;
    }
    out.trim();
}
