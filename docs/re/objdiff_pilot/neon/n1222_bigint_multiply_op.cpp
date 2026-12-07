// 0x00A96940: multiplies a big integer by another one into a returned 2048-bit number.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

FixedBigInt<0x800> BigInt::operator*(const BigInt& other)
{
    FixedBigInt<0x800> result;
    multiply(other, result);
    return result;
}
