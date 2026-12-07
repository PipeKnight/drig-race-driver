// 0xAB57E0: bytes left in the arena after aligning the cursor.
#include "neon.h"

unsigned LinearArena::free_space(unsigned align)
{
    unsigned start = (cursor + align - 1) & ~(align - 1);
    unsigned end = base + size;
    if (start < end)
        return end - start;
    return 0;
}
