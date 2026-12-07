// 0x00A9BBB0: drops a counted reference under the family lock, destroying the object with
// its last reference.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

CountedRef::~CountedRef()
{
    ScopedLock lock(&g_counted_lock);
    CountedObject* object = p;
    if (object && InterlockedDecrement(&object->refs) == 0)
        object->destroy();
}
