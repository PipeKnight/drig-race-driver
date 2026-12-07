// 0x00A9FF10: finishes the current stream operation on the device and drops it from the pending set.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (91%): other (alias). The original stores the copied reference before the increment yet keeps the
// pointer in a callee-saved register after leave(); this build stores it after leave() (or reloads it).
#include "b3B.h"

bool StreamWorker::finish_current()
{
    bool ok = true;
    SharedRef item(current);
    StreamOp* op = static_cast<StreamOp*>(item.p);
    if (op->handle != -1) {
        int result = device->finish(op->handle, op->mode);
        op->status = result;
        ok = result == 0;
    }
    lock.enter();
    pending.erase(item);
    lock.leave();
    return ok;
}
