// 0x00A776A0: queues an operation that forwards six arguments to the device of a previous
// operation (device slot 9). The name "read" is an interpretation; the last argument is unused.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

OpRef FileSystem::read(OpRef file, int a, int b, int c, int d, int e, int f, int)
{
    ScopedLock guard(&lock);
    DeviceDriver* driver = 0;
    if (file != OpRef())
        driver = file->driver;
    OpRef op = new (&op_heap) FileOperation(driver, &op_heap, -1, OpRef());
    if (op != OpRef()) {
        if (driver)
            driver->read(file, a, b, c, d, e, f, op, -1);
        else
            op->finish(neon_error(0x16, "The previous operation is not valid"), 0, 0);
    } else {
        neon_error(0xC, "Failed to allocate op");
    }
    return op;
}
