// 0x00B82FC0: reads one word from the stream, byte-swapped unless the file is native order.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (96.6%): the byte swap after the call starts its scratch registers at eax, the original at
// ecx; named-local, reference and cast forms keep the same picks (register allocation).
#include "b2G.h"

void StreamReader::read(int* value)
{
    stream->read(value, 4);
    if (byte_order != 1)
        *value = swap_bytes(*value);
}
