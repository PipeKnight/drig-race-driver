// 0x00A6AD00: message hub constructor that splits one capacity between the two heaps.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (71%): the original passes the queue a temporary allocator over the handler heap
// and addresses the arena through this; the type that allows both is not known yet.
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
      queue(MessageQueue::storage_size(queue_length), arena),
      handlers(HandlerMap::key_compare(), HandlerMap::allocator_type(&handler_heap)),
      pending(0)
{
    active = true;
}
