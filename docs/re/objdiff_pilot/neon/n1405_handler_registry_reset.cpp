// 0x00AB2AC0: HandlerRegistry::reset: under the lock, marks the registry inactive and destroys
// the handler table, returning its memory to the heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"

void HandlerRegistry::reset()
{
    ScopedLock guard(&lock);
    active = false;
    HandlerHash* table = handlers;
    if (table) {
        table->~HandlerHash();
        heap->free(table);
        handlers = 0;
    }
}
