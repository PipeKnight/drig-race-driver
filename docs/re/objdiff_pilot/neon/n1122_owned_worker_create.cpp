// 0xAAC310 OwnedWorkerFactory::create
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

OwnedWorker* OwnedWorkerFactory::create(HeapOwner* owner)
{
    return new (owner->get_heap()) OwnedWorker(owner);
}
