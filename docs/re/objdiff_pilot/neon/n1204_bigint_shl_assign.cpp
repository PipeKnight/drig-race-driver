// 0x00A92550: shifts a big integer left in place, through a 2048-bit temporary.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

BigInt& BigInt::operator<<=(unsigned count)
{
    FixedBigInt<0x800> result;
    shift_left(count, result);
    assign(result);
    return *this;
}
