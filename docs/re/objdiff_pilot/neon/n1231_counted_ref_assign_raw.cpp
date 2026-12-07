// 0x00A9BCD0: points a counted reference at an object under the family lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

CountedRef& CountedRef::operator=(CountedObject* q)
{
    ScopedLock lock(&g_counted_lock);
    CountedObject* old = p;
    p = q;
    if (p != old) {
        if (old && InterlockedDecrement(&old->refs) == 0)
            old->destroy();
        if (p)
            InterlockedIncrement(&p->refs);
    }
    return *this;
}
