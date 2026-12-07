// 0x00A6A9A0: remove and destroy the handler bound to a message type.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

void MessageHub::unbind(const char* type)
{
    HandlerMap::iterator it = handlers.find(type);
    if (it != handlers.end()) {
        if (MessageHandler* handler = it->second)
            { handler->~MessageHandler(); handler_heap.free(handler); }
        handlers.erase(it);
    }
}
