// 0x00B25F80: copies a loaded value table into another one.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"


int ValueTable::copy_to(ValueTable* other, int)
{
    int err = 0;
    if (loaded) {
        other->count = count;
        int n = count;
        if (n > 0)
            other->entries = static_cast<ValueEntry*>(neon_heap->alloc(n * 8, 1));
        memcpy(other->entries, entries, count * 8);
        other->loaded = true;
    } else {
        err = 0x15;
    }
    return err;
}
