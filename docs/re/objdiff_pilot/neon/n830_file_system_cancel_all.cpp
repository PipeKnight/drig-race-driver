// 0x00A76000: asks every mounted device to cancel its pending operations, reporting the
// devices that fail.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

int FileSystem::cancel_all(int request)
{
    ScopedLock guard(&lock);
    for (FileDevice* device = devices; device; device = device->next) {
        int err = device->driver->cancel_all(request);
        if (err != 0 && err != 0x24)
            neon_error(1, "A device failed to cancel all its operations.");
    }
    return 0;
}
