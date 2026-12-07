// 0x00A96540: tells whether a big integer is greater than a machine integer.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

bool BigInt::operator>(int value) const
{
    FixedBigInt<0x800> other(value);
    return greater(other);
}
