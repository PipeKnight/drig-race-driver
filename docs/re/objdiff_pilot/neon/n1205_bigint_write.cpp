// 0x00A92620: writes a big integer (byte size, words, sign flag) and returns the number of
// errors recorded meanwhile.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int BigInt::write(ByteStream* stream) const
{
    CountScope scope;
    unsigned size = capacity * 2;
    bool positive = bits >= 0;
    stream->write(&size, 4);
    stream->write(words, size);
    stream->write(&positive, 1);
    return scope.count;
}
