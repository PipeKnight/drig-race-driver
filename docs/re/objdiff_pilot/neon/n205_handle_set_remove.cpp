// 0x00AD8ED0: removes a handle from a handle set, keeping the rest in order.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

int HandleSet::remove(void* handle)
{
    for (unsigned i = 0; i < count; ++i) {
        if (handles[i] == handle) {
            for (; i < count - 1; ++i)
                handles[i] = handles[i + 1];
            --count;
            handles[count] = 0;
            return 0;
        }
    }
    return neon_fail(0x57);
}
