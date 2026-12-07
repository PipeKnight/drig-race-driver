// 0x00A6A880: drop every queued message without handling it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

void MessageHub::discard_all()
{
    Message* message = 0;
    while (queue.pop(&message)) {
        free_message(message);
        --pending;
    }
}
