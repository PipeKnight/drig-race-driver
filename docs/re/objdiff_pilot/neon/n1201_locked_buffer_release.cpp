// 0x00A91150: frees a lock-guarded buffer back to its heap, checking again under the lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

void LockedBuffer::release()
{
    if (data) {
        ScopedLock guard(&lock);
        if (data)
            heap->free(data);
        data = 0;
    }
}
