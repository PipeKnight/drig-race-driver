// 0x00B25FF0: destroys a value table and returns its entries to the engine heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"


ValueTable::~ValueTable()
{
    if (entries) {
        neon_heap->free(entries);
        entries = 0;
    }
}
