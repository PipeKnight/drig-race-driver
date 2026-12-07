// 0x00A6AFD0: std::list _Buynode for the message hub's handler list: allocates a node from the
// list's heap and constructs its links and value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::list<std::pair<const char* const, MessageHandler*>,
                          HeapAllocator<std::pair<const char* const, MessageHandler*> > >;
