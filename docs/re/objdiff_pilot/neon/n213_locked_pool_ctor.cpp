// 0x00AD9300: builds a thread-safe pool: one zeroed allocation cut into aligned blocks,
// each with a small header, all linked into the free list.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

JointPool::JointPool(Context* ctx, unsigned count, unsigned size, unsigned align)
    : memory(0), free_list(0), block_size(size), capacity(count), used(0), header(0),
      allocator(ctx->heap)
{
    header = align_up(4, align);
    block_size += header;
    block_size = align_up(block_size, align);
    if (capacity > 0 && block_size > 0) {
        unsigned bytes = capacity * block_size;
        memory = allocator->alloc(bytes, align);
        memset(memory, 0, block_size * capacity);
        Block* prev = 0;
        char* block = (char*)memory;
        for (unsigned i = 0; i < capacity; ++i) {
            if (prev)
                prev->link = block;
            else
                free_list = (Block*)block;
            prev = (Block*)block;
            block += block_size;
        }
    }
}
