// 0xA6D7C0: the deleting destructor of a startup hook: unlinks it from the global hook list,
// then frees it when asked to.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

StartupHook::~StartupHook()
{
    StartupHook** link = &first;
    while (*link && *link != this)
        link = &(*link)->next;
    *link = next;
    next = 0;
}
