// 0x00A94E00: reads a private key, accepting the tag in either byte order and passing the
// order on to the two numbers.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int PrivateKey::read(ByteStream* stream)
{
    bool swap = false;
    stream->read(&tag, 4);
    if (tag != PRIVATE_KEY_TAG) {
        unsigned swapped = swap32(tag);
        if (swapped == PRIVATE_KEY_TAG) {
            tag = swapped;
            swap = true;
        } else {
            return neon_error(0x4F, "Key not recognised");
        }
    }
    modulus.read(stream, swap);
    exponent.read(stream, swap);
    return 0;
}
