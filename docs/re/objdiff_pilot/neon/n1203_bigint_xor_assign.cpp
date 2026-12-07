// 0x00A924B0: exclusive-or of a big integer with another one, in place, through a 2048-bit
// temporary.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

BigInt& BigInt::operator^=(const BigInt& other)
{
    FixedBigInt<0x800> result;
    exclusive_or(other, result);
    assign(result);
    return *this;
}
