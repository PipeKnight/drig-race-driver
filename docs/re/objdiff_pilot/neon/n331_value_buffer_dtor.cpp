// 0x00B26D30: destroys a value buffer and returns its data to the engine heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"


ValueBuffer::~ValueBuffer()
{
    if (data) {
        neon_heap->free(data);
        data = 0;
    }
}
