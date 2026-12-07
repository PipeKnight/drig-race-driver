// 0x00A971F0: waits on the content manager's event under its lock; on success hands back the
// manager's status.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int ContentManager::wait(int* status_out, int timeout)
{
    ScopedLock guard(&lock);
    int result = event.wait(timeout);
    if (result == 0)
        *status_out = status;
    return result;
}
