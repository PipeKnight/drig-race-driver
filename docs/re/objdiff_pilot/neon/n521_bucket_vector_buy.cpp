// 0x00A6B1B0: std::vector _Buy for the message hub's bucket vector: allocates storage for the
// requested capacity.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::vector<MessageHub::HandlerList::iterator,
                            HeapAllocator<MessageHub::HandlerList::iterator> >;
