// 0x00AA2B40: points a counted reference at an object under the global reference lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

SharedRef& SharedRef::operator=(SharedObject* q)
{
    ScopedLock lock(&g_shared_lock);
    SharedObject* old = p;
    p = q;
    if (q != old) {
        if (old && InterlockedDecrement(&old->refs) == 0)
            old->destroy();
        if (p)
            InterlockedIncrement(&p->refs);
    }
    return *this;
}
