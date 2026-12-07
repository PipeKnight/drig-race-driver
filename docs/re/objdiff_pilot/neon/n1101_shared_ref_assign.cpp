// 0x00AA2AA0: assigns one counted reference to another under the global reference lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

SharedRef& SharedRef::operator=(const SharedRef& other)
{
    ScopedLock lock(&g_shared_lock);
    SharedObject* old = p;
    p = other.p;
    if (p != old) {
        if (old && InterlockedDecrement(&old->refs) == 0)
            old->destroy();
        if (p)
            InterlockedIncrement(&p->refs);
    }
    return *this;
}
