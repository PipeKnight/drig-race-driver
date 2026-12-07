// 0x00A6AD00: message hub constructor that splits one capacity between the two heaps.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (90.74%): one extra saved register (the original recomputes the heap-tag address
// instead of keeping it in ebp) shifts every stack offset by 4.
#define B2A_STL
#include "b2A.h"

MessageHub::MessageHub(const ArenaHandle& source, const char* name, unsigned capacity,
                       unsigned queue_length)
    : HubCore(name),
      capacity(capacity),
      active(false),
      arena(source),
      message_heap(arena, this->capacity * 6 / 10),
      handler_heap(arena, this->capacity * 3 / 10),
      queue(MessageQueue::storage_size(queue_length), ArenaHandle(&handler_heap)),
      handlers(HandlerMap::key_compare(), HandlerMap::allocator_type(&handler_heap)),
      pending(0)
{
    active = true;
}
