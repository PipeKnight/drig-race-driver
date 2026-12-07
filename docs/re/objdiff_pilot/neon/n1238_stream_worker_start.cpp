// 0x00A9F230: starts the current stream operation on the device at the worker's position and length.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (89%): other (alias). The original stores the copied reference before the increment yet keeps the
// pointer in a callee-saved register after leave(); this build stores it after leave() (or reloads it).
#include "b3B.h"

int StreamWorker::start_current()
{
    SharedRef item(current);
    StreamOp* op = static_cast<StreamOp*>(item.p);
    return device->start(op->handle, position, length, op->mode);
}
