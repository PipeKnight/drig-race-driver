// 0x00A94E90: reads a private key from a memory block sized for its serialised form.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int PrivateKey::load(const void* data)
{
    unsigned size = modulus.serialized_size() + 13;
    size += modulus.serialized_size() + 1;
    MemoryStream stream(data, size);
    return read(&stream);
}
