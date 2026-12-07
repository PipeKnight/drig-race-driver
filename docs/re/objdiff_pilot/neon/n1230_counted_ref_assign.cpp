// 0x00A9BC30: assigns a counted reference from another one under the family lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

CountedRef& CountedRef::operator=(const CountedRef& other)
{
    ScopedLock lock(&g_counted_lock);
    CountedObject* old = p;
    p = other.p;
    if (p != old) {
        if (old && InterlockedDecrement(&old->refs) == 0)
            old->destroy();
        if (p)
            InterlockedIncrement(&p->refs);
    }
    return *this;
}
