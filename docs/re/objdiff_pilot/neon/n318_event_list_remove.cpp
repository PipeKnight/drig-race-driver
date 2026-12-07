// 0x00B255B0: removes an event from the list, closing the gap; unknown events fail with 0x57.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

int EventList::remove(Event* event)
{
    for (unsigned i = 0; i < count; ++i) {
        if (items[i] == event) {
            for (; i < count - 1; ++i)
                items[i] = items[i + 1];
            --count;
            items[count] = 0;
            return 0;
        }
    }
    return neon_fail(0x57);
}
