// 0xAAECE0 RequestClient::post_kind10
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void RequestClient::post_kind10(const char* name, const OpRef& r, int)
{
    QueuedRequest request;
    request.set_kind10(name, r);
    ScopedLock guard(&lock);
    queue.push_back(request);
    tasks->dispatch(this);
}
