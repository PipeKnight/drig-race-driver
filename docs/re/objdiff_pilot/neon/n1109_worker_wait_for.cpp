// 0xAA5740 ThreadedWorker::wait_for
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

bool ThreadedWorker::wait_for(int timeout)
{
    if (GetCurrentThreadId() == thread_id)
        return true;
    bool signalled = false;
    request.signal(1);
    if (done.wait(timeout) == 0) {
        signalled = true;
        on_signalled();
    } else {
        busy.release();
    }
    return signalled;
}
