// 0x00A6B380: std::list _Splice for the message hub's handler list: relinks the nodes when
// both lists share a heap, otherwise copies them across and erases the originals.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::list<std::pair<const char* const, MessageHandler*>,
                          HeapAllocator<std::pair<const char* const, MessageHandler*> > >;
