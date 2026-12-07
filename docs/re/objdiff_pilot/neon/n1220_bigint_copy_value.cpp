// 0x00A965E0: returns a 2048-bit copy of a big integer, made by adding zero to it with the
// signed adder (the object itself is not read).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

FixedBigInt<0x800> BigInt::copy_value(const BigInt& value)
{
    FixedBigInt<0x800> zero;
    FixedBigInt<0x800> result;
    signed_add(value, zero, result);
    return result;
}
