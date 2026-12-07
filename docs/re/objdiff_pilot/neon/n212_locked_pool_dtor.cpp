// 0x00AD92A0: destroys a thread-safe pool: frees its blocks, then its lock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

JointPool::~JointPool()
{
    void* blocks = memory;
    allocator->free(blocks);
}
