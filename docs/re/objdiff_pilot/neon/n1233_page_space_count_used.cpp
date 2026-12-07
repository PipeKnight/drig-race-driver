// 0x00A9C540: counts the page groups in use that a byte range touches.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

unsigned PageSpace::count_used_groups(unsigned offset, unsigned size) const
{
    unsigned last = ((align_up(offset + size, page_size) - base) / page_size - 1) / pages_per_group;
    unsigned used = 0;
    unsigned first = (align_up(offset - page_size + 1, page_size) - base) / page_size / pages_per_group;
    for (unsigned i = first; i <= last; ++i)
        if (group_use[i] > 0)
            ++used;
    return used;
}
