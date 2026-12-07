// 0x00A6AA10: destroys the message hub, first destroying and freeing every bound handler.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

MessageHub::~MessageHub()
{
    active = false;
    HandlerList::iterator end = handlers.end();
    for (HandlerList::iterator it = handlers.begin(); it != end; ++it)
        handler_heap.destroy(it->second);
}
