// 0x00A6B210: std::vector _Construct_n for the message hub's bucket vector: allocates the
// requested count and fills it with one iterator value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (86%): the original's catch block lies outside the function's range, so it is not compared.
#define B2A_STL
#include "b2A.h"

template class std::vector<MessageHub::HandlerList::iterator,
                            HeapAllocator<MessageHub::HandlerList::iterator> >;
