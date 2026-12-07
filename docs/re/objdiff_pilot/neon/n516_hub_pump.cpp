// 0x00A6A8F0: hand queued messages to the handler bound to their type until the queue is empty
// or a handler asks to stop.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

void MessageHub::pump()
{
    if (!active)
        return;
    Message* message = 0;
    bool more = true;
    do {
        if (!queue.pop(&message))
            return;
        HandlerMap::iterator it = handlers.find(message->type());
        if (it != handlers.end())
            more = it->second->handle(message);
        free_message(message);
        --pending;
    } while (more);
}
