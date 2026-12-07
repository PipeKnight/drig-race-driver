// 0x00A6ABC0: message hub constructor with explicit message and handler heap sizes.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (86%): the first reserve call loads the vtable before pushing its arguments, and the
// original keeps the copied heap pointer in ecx instead of reloading it.
#define B2A_STL
#include "b2A.h"

MessageHub::MessageHub(const ArenaHandle& source, const char* name, unsigned message_bytes,
                       unsigned handler_bytes, unsigned queue_length)
    : HubCore(name),
      capacity(message_bytes + handler_bytes),
      active(false),
      arena(source),
      message_heap(arena, message_bytes),
      handler_heap(arena, handler_bytes),
      queue(MessageQueue::storage_size(queue_length), arena),
      handlers(HandlerMap::key_compare(), HandlerMap::allocator_type(&handler_heap)),
      pending(0)
{
    active = true;
}
