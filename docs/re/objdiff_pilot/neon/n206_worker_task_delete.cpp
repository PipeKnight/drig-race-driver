// 0x00AD8F40: the scalar deleting destructor of a worker task: closes its event and
// returns the memory to the CRT heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

// The constructor makes this unit emit the vtable and its deleting destructor.
WorkerTask::WorkerTask() {}
