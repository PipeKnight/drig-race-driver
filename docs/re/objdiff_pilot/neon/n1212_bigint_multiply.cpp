// 0x00A93F50: multiplies this number by another into a third one when the product fits, with
// the sign of the product; otherwise clears the result and reports an error.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"
#include <stdlib.h>

int BigInt::multiply(const BigInt& other, BigInt& out)
{
    if (abs(other.bits) + abs(bits) > bit_capacity) {
        out.clear();
        return neon_error(0x54, "One or both operands too large");
    }
    int result = multiply_words(*this, other, out);
    if (result == 0) {
        out.trim();
        if ((bits >= 0 && other.bits < 0) || (bits < 0 && other.bits >= 0))
            out.bits = -out.bits;
    }
    return result;
}
