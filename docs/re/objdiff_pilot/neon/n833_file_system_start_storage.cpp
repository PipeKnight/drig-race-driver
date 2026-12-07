// 0x00A76190: starts a storage request on the device of its operation, under the file system lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

int FileSystem::start_storage(FileRequest* request, int arg)
{
    ScopedLock guard(&lock);
    int result;
    FileOperation* operation = request->operation;
    if (DeviceDriver* driver = operation->driver)
        result = driver->start_storage(request, arg);
    else
        result = neon_error(0x16, "The storage operation has no associated device");
    return result;
}
