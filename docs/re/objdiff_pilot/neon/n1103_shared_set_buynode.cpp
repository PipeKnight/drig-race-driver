// 0x00AA3030: allocates a node of the counted-reference set from the engine heap and fills it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template class std::_Tree<std::_Tset_traits<SharedRef, std::less<SharedRef>, HeapAllocator<SharedRef>, false> >;
