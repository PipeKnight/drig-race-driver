// 0x00A6B2A0: std::list range insert (forward iterators) for the message hub's handler list;
// on an exception it erases what it already inserted and rethrows.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::list<std::pair<const char* const, MessageHandler*>,
                          HeapAllocator<std::pair<const char* const, MessageHandler*> > >;
