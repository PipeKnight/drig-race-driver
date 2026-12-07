// 0x00A96400: shifts a big integer right in place, through a 2048-bit temporary.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

BigInt& BigInt::operator>>=(unsigned count)
{
    FixedBigInt<0x800> result;
    shift_right(count, result);
    assign(result);
    return *this;
}
