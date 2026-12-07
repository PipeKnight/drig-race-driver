// 0x00A9E9C0: stops a stream worker: waits for its start, flags the stop, wakes the thread and the device, waits for the end.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

void StreamWorker::shutdown()
{
    started.wait(-1);
    stop();
    lock.enter();
    stopping = true;
    requests.release(1);
    wake.set();
    lock.leave();
    device->wake();
    finished.wait(-1);
}
