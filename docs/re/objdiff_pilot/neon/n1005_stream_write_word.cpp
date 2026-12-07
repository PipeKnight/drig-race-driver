// 0x00B82BC0: writes one word to the stream, byte-swapped unless the file is native order.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2G.h"

void StreamReader::write(int value)
{
    if (byte_order != 1)
        value = swap_bytes(value);
    stream->write(&value, 4);
}
