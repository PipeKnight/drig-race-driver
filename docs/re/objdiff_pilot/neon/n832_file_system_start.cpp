// 0x00A76100: starts a request on the device of its operation, under the file system lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

int FileSystem::start(FileRequest* request, int arg)
{
    ScopedLock guard(&lock);
    int result;
    FileOperation* operation = request->operation;
    if (DeviceDriver* driver = operation->driver)
        result = driver->start(request, arg);
    else
        result = neon_error(0x58, "The operation has no associated device");
    return result;
}
