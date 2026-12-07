// 0x00A9F2D0: opens the path of the current stream operation on the device.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (93%): other (alias). The original stores the copied reference before the increment yet keeps the
// pointer in a callee-saved register after leave(); this build stores it after leave() (or reloads it).
#include "b3B.h"

int StreamWorker::open_current()
{
    SharedRef item(current);
    StreamOp* op = static_cast<StreamOp*>(item.p);
    return device->open(op->path.text, op->mode);
}
