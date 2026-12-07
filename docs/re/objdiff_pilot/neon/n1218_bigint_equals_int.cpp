// 0x00A964A0: compares a big integer with a machine integer for equality.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

bool BigInt::operator==(int value) const
{
    FixedBigInt<0x800> other(value);
    return equals(other);
}
