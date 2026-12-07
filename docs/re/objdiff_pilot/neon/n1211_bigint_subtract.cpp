// 0x00A932E0: subtracts the magnitude of one big integer from another word by word into a third.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"
#include <stdlib.h>

void BigInt::subtract(const BigInt& a, const BigInt& b, BigInt& out)
{
    unsigned borrow = 0;
    if (!words) {
        neon_error(12, "Internal buffer in null");
        return;
    }
    int b_bits = abs(b.bits), a_bits = abs(a.bits);
    int longest = a_bits > b_bits ? a_bits : b_bits;
    unsigned needed = ((unsigned)longest >> 4) + 1;
    unsigned count = capacity < needed ? capacity : needed;
    for (unsigned i = 0; i < count; ++i) {
        out.words[i] = a.words[i] - b.words[i] - borrow;
        borrow = a.words[i] < b.words[i] ? 1 : 0;
    }
    out.trim();
}
