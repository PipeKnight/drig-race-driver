// 0x00A6B110: std::list _Incsize for the message hub's handler list: grows the element count,
// throwing length_error when it would pass max_size.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::list<std::pair<const char* const, MessageHandler*>,
                          HeapAllocator<std::pair<const char* const, MessageHandler*> > >;
