// 0x00AD9220: takes a block from a thread-safe pool, tagging it with its owner.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

void* JointPool::allocate()
{
    char* result = 0;
    lock.enter();
    if (used < capacity) {
        Block* block = free_list;
        if (block) {
            free_list = (Block*)block->link;
            block->link = this;
            ++used;
            result = (char*)block + header;
        }
    }
    lock.leave();
    return result;
}
