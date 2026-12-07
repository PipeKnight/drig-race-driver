// 0x00A6A830: drop the oldest queued message without handling it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

void MessageHub::discard_next()
{
    if (!active)
        return;
    Message* message;
    if (queue.pop(&message)) {
        free_message(message);
        --pending;
    }
}
