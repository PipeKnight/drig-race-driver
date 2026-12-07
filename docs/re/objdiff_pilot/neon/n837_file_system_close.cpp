// 0x00A76CE0: queues an operation that closes a file on the device of a previous operation.
// The name is an interpretation: the device slot (16) takes no further arguments.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

OpRef FileSystem::close(OpRef file, int)
{
    ScopedLock guard(&lock);
    DeviceDriver* driver = 0;
    if (file != OpRef())
        driver = file->driver;
    OpRef op = new (&op_heap) FileOperation(driver, &op_heap, -1, OpRef());
    if (op != OpRef()) {
        if (driver)
            driver->close(file, op, -1);
        else
            op->finish(neon_error(0x16, "The previous operation is not valid"), 0, 0);
    } else {
        neon_error(0xC, "Failed to allocate op");
    }
    return op;
}
