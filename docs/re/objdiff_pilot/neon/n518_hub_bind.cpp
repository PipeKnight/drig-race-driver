// 0x00A6AB30: bind a handler to a message type, destroying the handler it replaces.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

void MessageHub::bind(const char* type, MessageHandler* handler)
{
    HandlerMap::iterator it = handlers.find(type);
    if (it != handlers.end()) {
        if (MessageHandler* old = it->second) {
            old->~MessageHandler();
            handler_heap.free(old);
        }
        it->second = handler;
    } else {
        handlers.insert(HandlerMap::value_type(type, handler));
    }
}
