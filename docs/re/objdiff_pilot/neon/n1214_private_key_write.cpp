// 0x00A94A10: writes a private key (tag, modulus, exponent) and returns the number of errors
// recorded meanwhile.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int PrivateKey::write(ByteStream* stream) const
{
    CountScope scope;
    stream->write(&tag, 4);
    modulus.write(stream);
    exponent.write(stream);
    return scope.count;
}
