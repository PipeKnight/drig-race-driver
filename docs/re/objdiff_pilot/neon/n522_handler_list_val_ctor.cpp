// 0x00A6B0C0: std::_List_val constructor for the message hub's handler list: copies the
// allocator into the node, pointer and value allocator slots.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::_List_val<std::pair<const char* const, MessageHandler*>,
                              HeapAllocator<std::pair<const char* const, MessageHandler*> > >;
